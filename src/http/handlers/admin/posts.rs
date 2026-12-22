use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::actions;
use crate::http::handlers::admin::editor::{self, EditorUrls};
use crate::http::handlers::admin::media_library::{self, FileEntry};
use crate::http::handlers::admin::{block_conversions, previews, published_posts, restored_posts, trashed_posts};
use crate::http::handlers::blog;
use crate::models::{Category, Media, Post, PostPolicy, SiteSettings, Status, Tag, User};
use crate::support::blocks::Document;
use crate::support::hooks::{
    self,
    catalog::{self, Kind, Meta, PostDraft, PostSaving, Saving},
};
use crate::support::plugins::{meta, widgets};

#[laravel::query]
#[derive(Serialize)]
pub struct PostFilters {
    status: Option<Status>,
    author: Option<u64>,
    #[validate(max_length(100))]
    search: Option<String>,
    #[default]
    trashed: bool,
}

#[laravel::input]
#[validate(authorize(PostPolicy::create))]
pub struct StorePost {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    slug: Option<String>,
    content: Option<serde_json::Value>,
    /// What plugins' panels hold, by plugin and field (`plugins::meta`)...
    meta: Option<serde_json::Value>,
    #[validate(max_length(1000))]
    excerpt: Option<String>,
    #[serde(default)]
    #[validate(bail, max_items(20), each(exists(Category::id)))]
    category_ids: Vec<u64>,
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(Tag::id)))]
    tag_ids: Vec<u64>,
    #[validate(max_length(500))]
    new_tags: Option<String>,
    #[validate(exists(Media::id))]
    featured_media_id: Option<u64>,
}

#[laravel::input]
#[validate(authorize(PostPolicy::update, route))]
pub struct UpdatePost {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    slug: Option<String>,
    content: Option<serde_json::Value>,
    /// What plugins' panels hold, by plugin and field (`plugins::meta`)...
    meta: Option<serde_json::Value>,
    #[validate(max_length(1000))]
    excerpt: Option<String>,
    #[serde(default)]
    #[validate(bail, max_items(20), each(exists(Category::id)))]
    category_ids: Vec<u64>,
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(Tag::id)))]
    tag_ids: Vec<u64>,
    #[validate(max_length(500))]
    new_tags: Option<String>,
    #[validate(exists(Media::id))]
    featured_media_id: Option<u64>,
}

/// Lists posts, or the trash with `?trashed=true`; htmx filter requests get only the results block...
pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    user.authorize(PostPolicy::view_any, ()).await?;

    let filters: PostFilters = request.query().await?;

    let author = if user.manages_content() {
        filters.author
    } else {
        Some(user.id)
    };

    let posts = Post::query()
        .filter(if filters.trashed {
            Post::trashed()
        } else {
            Post::not_trashed()
        })
        .filter(filters.status.map(|status| Post::status.eq(status)))
        .filter(author.map(|id| Post::author_id.eq(id)))
        .filter(filters.search.as_deref().map(|search| Post::title.contains(search)))
        .with(Post::author)
        .order_by(Post::updated_at.desc())
        .order_by(Post::id.desc())
        .paginate(20)
        .await?
        .appends(&filters);

    let authors: Vec<(u64, String)> = if user.manages_content() {
        User::query()
            .order_by(User::name)
            .get()
            .await?
            .into_iter()
            .map(|author| (author.id, author.name))
            .collect()
    } else {
        Vec::new()
    };

    let trash_count = Post::query()
        .filter(Post::trashed())
        .filter(author.map(|id| Post::author_id.eq(id)))
        .count()
        .await?;

    let partial = request.header("hx-target") == Some("results");

    let ids: Vec<u64> = posts.items().iter().map(|post| post.id).collect();
    let columns = widgets::columns(&user, Kind::Post, &ids).await?;
    let trash_days = actions::posts::TRASH_DAYS;

    Ok(view(
        "admin.posts.index",
        data! { posts, authors, filters, trash_count, trash_days, columns },
    )
    .fragment_if(partial, "results"))
}

pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    user.authorize(PostPolicy::create, ()).await?;

    editor(&user, None).await
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StorePost>,
) -> laravel::Result<Redirect> {
    let featured_media_id = featured_image(form.featured_media_id).await?;
    let meta = meta::check(&user, Kind::Post, None, form.meta).await?;
    let (draft, content) = drafted(
        &form.title,
        form.slug,
        form.excerpt,
        form.content,
        None,
        user.id,
        meta.saved,
    )
    .await?;
    let slug = slug_for(draft.slug.as_deref(), &draft.title, None).await?;

    let post = db::transaction(async |_| {
        let post = create!(Post {
            author: &user,
            title: &draft.title,
            slug: &slug,
            content: &content,
            excerpt: &draft.excerpt,
            featured_media_id: featured_media_id,
        })
        .await?;

        actions::posts::sync_terms(
            &post,
            &form.category_ids,
            &form.tag_ids,
            form.new_tags.as_deref().unwrap_or_default(),
        )
        .await?;
        actions::post_meta::store(Kind::Post, post.id, &meta.changes).await?;

        Ok(post)
    })
    .await?;

    Ok(redirect!(edit, &post).with("status", "Draft saved."))
}

pub async fn edit(Authenticated(user): Authenticated<User>, post: Post) -> laravel::Result<Page> {
    user.authorize(PostPolicy::update, &post).await?;

    editor(&user, Some(post)).await
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut post: Post,
    Valid(form): Valid<UpdatePost>,
) -> laravel::Result<Redirect> {
    if post.is_trashed() {
        return Ok(redirect!(edit, &post).with("error", "Restore the post before editing it."));
    }

    let featured_media_id = featured_image(form.featured_media_id).await?;
    let meta = meta::check(&user, Kind::Post, Some(post.id), form.meta).await?;
    let (draft, content) = drafted(
        &form.title,
        form.slug,
        form.excerpt,
        form.content,
        Some(post.id),
        post.author_id,
        meta.saved,
    )
    .await?;
    let slug = slug_for(draft.slug.as_deref(), &draft.title, Some(post.id)).await?;

    let before = post.updated_at;
    db::transaction(async |_| {
        update!(post {
            title: &draft.title,
            slug: &slug,
            content: &content,
            excerpt: &draft.excerpt,
            featured_media_id: featured_media_id,
        })
        .await?;

        actions::posts::sync_terms(
            &post,
            &form.category_ids,
            &form.tag_ids,
            form.new_tags.as_deref().unwrap_or_default(),
        )
        .await?;
        actions::post_meta::save_for_post(&mut post, before, &meta.changes).await
    })
    .await?;

    Ok(redirect!(edit, &post).with("status", "Post saved."))
}

/// What the editor sent, checked, then passed through the `post.saving` filter, which may change it or refuse it...
async fn drafted(
    title: &str,
    slug: Option<String>,
    excerpt: Option<String>,
    content: Option<serde_json::Value>,
    id: Option<u64>,
    author_id: u64,
    meta: Meta,
) -> laravel::Result<(PostDraft, Document)> {
    let draft = PostDraft {
        title: title.to_owned(),
        slug,
        excerpt: excerpt.unwrap_or_default(),
        content: catalog::document(&editor::document(content).await?)?,
    };
    let saving = Saving {
        id,
        author_id,
        parent_id: None,
        meta,
    };

    let draft = hooks::apply::<PostSaving>(draft, &saving).await?;
    // Handlers' documents were checked as they came; this is the one to store...
    match catalog::checked_document(&draft.content) {
        Ok(content) => Ok((draft, content)),
        Err(error) => invalid!(content => error),
    }
}

/// Moves the post to the trash; `trashed_posts::destroy` deletes it for good...
pub async fn destroy(Authenticated(user): Authenticated<User>, post: Post) -> laravel::Result<Redirect> {
    user.authorize(PostPolicy::delete, &post).await?;

    actions::posts::trash(post).await?;

    Ok(redirect!(index).with("status", "Post moved to the trash."))
}

/// What the editor shows of a post; the author's account details stay on the server...
#[derive(Serialize)]
struct EditorPost {
    id: u64,
    title: String,
    slug: String,
    content: Document,
    excerpt: String,
    status: Status,
    published_at: Option<Timestamp>,
    deleted_at: Option<Timestamp>,
    /// `published_at` and `deleted_at` as the settings' date and time formats show them...
    published_label: Option<String>,
    deleted_label: Option<String>,
    updated_at: Timestamp,
    author: String,
    category_ids: Vec<u64>,
    tag_ids: Vec<u64>,
    featured_media: Option<FileEntry>,
}

#[derive(Serialize)]
struct Term {
    id: u64,
    name: String,
}

async fn editor(user: &User, post: Option<Post>) -> laravel::Result<Page> {
    let categories: Vec<Term> = Category::query()
        .order_by(Category::name)
        .get()
        .await?
        .into_iter()
        .map(|category| Term {
            id: category.id,
            name: category.name,
        })
        .collect();
    let tags: Vec<Term> = Tag::query()
        .order_by(Tag::name)
        .get()
        .await?
        .into_iter()
        .map(|tag| Term {
            id: tag.id,
            name: tag.name,
        })
        .collect();

    let urls = match &post {
        Some(post) => EditorUrls {
            index: route!(index)?,
            save: route!(update, post)?,
            preview: route!(previews::store)?,
            block_conversions: route!(block_conversions::store)?,
            media_library: route!(media_library::index)?,
            publication: Some(route!(published_posts::store, post)?),
            restoration: Some(route!(restored_posts::store, post)?),
            trash: Some(route!(destroy, post)?),
            delete_forever: Some(route!(trashed_posts::destroy, post)?),
            public: Some(route!(blog::show, &post.slug)?),
        },
        None => EditorUrls {
            index: route!(index)?,
            save: route!(store)?,
            preview: route!(previews::store)?,
            block_conversions: route!(block_conversions::store)?,
            media_library: route!(media_library::index)?,
            publication: None,
            restoration: None,
            trash: None,
            delete_forever: None,
            public: None,
        },
    };

    let plugin_panels = meta::panels(user, Kind::Post, post.as_ref().map(|post| post.id)).await?;
    let post = match post {
        Some(post) => Some(editor_post(post).await?),
        None => None,
    };

    Ok(inertia::render(
        "Editor",
        props! {
            kind => "post",
            entry => post,
            author => user.name.clone(),
            categories => categories,
            tags => tags,
            urls => urls,
            plugin_blocks => editor::plugin_blocks().await?,
            plugin_panels => plugin_panels,
            trash_days => actions::posts::TRASH_DAYS,
        },
    ))
}

async fn editor_post(post: Post) -> laravel::Result<EditorPost> {
    let author = User::find_or_fail(post.author_id).await?.name;
    let category_ids = post
        .categories()
        .get()
        .await?
        .into_iter()
        .map(|category| category.id)
        .collect();
    let tag_ids = post.tags().get().await?.into_iter().map(|tag| tag.id).collect();
    let settings = SiteSettings::load().await?;
    let published_label = post.published_at.map(|at| settings.format_moment(at)).transpose()?;
    let deleted_label = post.deleted_at.map(|at| settings.format_moment(at)).transpose()?;
    let featured_media = match post.featured_media_id {
        Some(id) => match Media::find(id).await? {
            Some(media) => Some(media_library::file_entry(media).await?),
            None => None,
        },
        None => None,
    };

    Ok(EditorPost {
        id: post.id,
        title: post.title,
        slug: post.slug,
        content: post.content,
        excerpt: post.excerpt,
        status: post.status,
        published_at: post.published_at,
        deleted_at: post.deleted_at,
        published_label,
        deleted_label,
        updated_at: post.updated_at,
        author,
        category_ids,
        tag_ids,
        featured_media,
    })
}

/// The chosen featured image, which has to be an image rather than, say, a PDF...
async fn featured_image(media_id: Option<u64>) -> laravel::Result<Option<u64>> {
    let Some(id) = media_id else {
        return Ok(None);
    };

    if !Media::find_or_fail(id).await?.is_image() {
        invalid!(featured_media_id => "Choose an image for the featured image.");
    }

    Ok(Some(id))
}

/// A slug the author typed must be free; without one, the title's slug gets a numeric suffix when taken...
async fn slug_for(typed: Option<&str>, title: &str, except: Option<u64>) -> laravel::Result<String> {
    let Some(typed) = typed.filter(|slug| !slug.trim().is_empty()) else {
        return actions::posts::unique_slug(title, except).await;
    };

    let slug = typed.slug();

    if slug.is_empty() {
        invalid!(slug => "The slug needs at least one letter or number.");
    }

    if actions::posts::slug_taken(&slug, except).await? {
        invalid!(slug => "Another post already uses this slug.");
    }

    Ok(slug)
}
