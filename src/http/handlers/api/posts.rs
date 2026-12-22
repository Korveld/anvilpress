use laravel::auth::Authenticated;
use laravel::db::{self, Condition};
use laravel::http::{Created, NoContent};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::actions;
use crate::actions::posts::PostFields;
use crate::http::handlers::api::{self, Author, Content, File, List, Publication, StatusFilter, Step};
use crate::http::handlers::blog;
use crate::models::{Category, Media, Post, PostPolicy, Status, Tag, User};
use crate::support::hooks::{
    self,
    catalog::{Kind, Meta},
};
use crate::support::plugins::meta;

#[laravel::query]
pub struct PostFilters {
    #[default]
    status: StatusFilter,
    author: Option<u64>,
    category: Option<u64>,
    tag: Option<u64>,
    #[validate(max_length(100))]
    search: Option<String>,
    #[default]
    order: Order,
    per_page: Option<u64>,
    /// Whether each comes with its content...
    #[default]
    content: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
enum Order {
    #[default]
    Newest,
    Oldest,
}

#[laravel::input]
#[validate(authorize(PostPolicy::create))]
pub struct StorePost {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    slug: Option<String>,
    content: Option<Value>,
    /// What plugins' panels hold, by plugin and field...
    meta: Option<Value>,
    #[validate(max_length(1000))]
    excerpt: Option<String>,
    #[serde(default)]
    #[validate(bail, max_items(20), each(exists(Category::id)))]
    category_ids: Vec<u64>,
    #[serde(default)]
    #[validate(bail, max_items(50), each(exists(Tag::id)))]
    tag_ids: Vec<u64>,
    #[validate(exists(Media::id))]
    featured_media_id: Option<u64>,
    status: Option<Publication>,
    published_at: Option<Timestamp>,
}

/// Fields left out stay as they are...
#[laravel::input]
#[validate(authorize(PostPolicy::update, route))]
pub struct UpdatePost {
    #[validate(required, max_length(255))]
    title: Sometimes<String>,
    #[validate(max_length(255))]
    slug: Sometimes<Option<String>>,
    content: Sometimes<Option<Value>>,
    meta: Option<Value>,
    #[validate(max_length(1000))]
    excerpt: Sometimes<Option<String>>,
    #[validate(bail, max_items(20), each(exists(Category::id)))]
    category_ids: Sometimes<Vec<u64>>,
    #[validate(bail, max_items(50), each(exists(Tag::id)))]
    tag_ids: Sometimes<Vec<u64>>,
    #[validate(exists(Media::id))]
    featured_media_id: Sometimes<Option<u64>>,
    status: Option<Publication>,
    published_at: Option<Timestamp>,
}

#[derive(Debug, Serialize)]
pub struct TermLink {
    id: u64,
    name: String,
    slug: String,
}

#[derive(Debug, Serialize)]
pub struct PostEntry {
    id: u64,
    status: Status,
    title: String,
    slug: String,
    /// Its address while the site shows it...
    url: Option<String>,
    /// As written; `summary` is what lists show, the start of the content when there's no excerpt...
    excerpt: String,
    summary: String,
    author: Option<Author>,
    categories: Vec<TermLink>,
    tags: Vec<TermLink>,
    featured_media: Option<File>,
    published_at: Option<Timestamp>,
    created_at: Timestamp,
    updated_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Content>,
    /// What plugins' panels hold, for those who may edit the post...
    #[serde(skip_serializing_if = "Option::is_none")]
    meta: Option<Meta>,
}

/// Lists posts, the published ones unless the filters say otherwise...
pub async fn index(
    user: Option<Authenticated<User>>,
    Query(filters): Query<PostFilters>,
) -> laravel::Result<Json<List<PostEntry>>> {
    let user = user.map(|Authenticated(user)| user);
    let posts = Post::query()
        .filter(visible_to(user.as_ref()))
        .filter(filters.status.status().map(|status| Post::status.eq(status)))
        .filter(filters.author.map(|id| Post::author_id.eq(id)))
        .filter(
            filters
                .category
                .map(|id| Post::categories.exists_where(Category::id.eq(id))),
        )
        .filter(filters.tag.map(|id| Post::tags.exists_where(Tag::id.eq(id))))
        .filter(
            filters
                .search
                .as_deref()
                .map(|search| Post::title.contains(search) | Post::search_text.contains(search)),
        )
        .with((Post::featured_media, Post::categories, Post::tags));
    let posts = match filters.order {
        Order::Newest => posts.order_by(Post::published_at.desc()).order_by(Post::id.desc()),
        Order::Oldest => posts.order_by(Post::published_at).order_by(Post::id),
    }
    .paginate(api::per_page(filters.per_page, filters.content))
    .await?;

    let entries = entries(posts.items(), user.as_ref(), filters.content).await?;

    Ok(Json(List::of(&posts, entries)))
}

pub async fn show(Params(id): Params<u64>, user: Option<Authenticated<User>>) -> laravel::Result<Json<PostEntry>> {
    found(Post::id.eq(id), user).await
}

pub mod by_slug {
    use super::*;

    pub async fn show(
        Params(slug): Params<String>,
        user: Option<Authenticated<User>>,
    ) -> laravel::Result<Json<PostEntry>> {
        found(Post::slug.eq(slug), user).await
    }
}

/// A post the user may not see isn't found, so its number tells them nothing...
async fn found(condition: Condition, user: Option<Authenticated<User>>) -> laravel::Result<Json<PostEntry>> {
    let user = user.map(|Authenticated(user)| user);
    let post = Post::query()
        .filter(condition & visible_to(user.as_ref()))
        .first_or_fail()
        .await?;

    Ok(Json(entry(post.id, user.as_ref()).await?))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StorePost>,
) -> laravel::Result<Created<PostEntry>> {
    let step = api::step(Status::Draft, form.status, form.published_at)?;
    let fields = PostFields {
        title: form.title,
        slug: form.slug,
        content: form.content,
        meta: form.meta,
        excerpt: form.excerpt,
        category_ids: form.category_ids,
        tag_ids: form.tag_ids,
        new_tags: None,
        featured_media_id: form.featured_media_id,
    };

    let post = db::transaction(async |_| {
        let post = actions::posts::create(&user, fields).await?;
        take(step, post).await
    })
    .await?;

    Ok(Created(entry(post.id, Some(&user)).await?))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    post: Post,
    Valid(form): Valid<UpdatePost>,
) -> laravel::Result<Json<PostEntry>> {
    not_trashed(&post)?;

    let step = api::step(post.status, form.status, form.published_at)?;
    let fields = PostFields {
        title: form.title.present().cloned().unwrap_or_else(|| post.title.clone()),
        slug: form.slug.present().cloned().unwrap_or_else(|| Some(post.slug.clone())),
        content: match form.content.present().cloned() {
            Some(content) => content,
            None => Some(serde_json::to_value(&post.content)?),
        },
        meta: form.meta,
        excerpt: form
            .excerpt
            .present()
            .cloned()
            .unwrap_or_else(|| Some(post.excerpt.clone())),
        category_ids: match form.category_ids.present().cloned() {
            Some(ids) => ids,
            None => post.categories().get().await?.iter().map(|term| term.id).collect(),
        },
        tag_ids: match form.tag_ids.present().cloned() {
            Some(ids) => ids,
            None => post.tags().get().await?.iter().map(|term| term.id).collect(),
        },
        new_tags: None,
        featured_media_id: form
            .featured_media_id
            .present()
            .cloned()
            .unwrap_or(post.featured_media_id),
    };

    let post = db::transaction(async |_| {
        let post = actions::posts::save(&user, post, fields).await?;
        take(step, post).await
    })
    .await?;

    Ok(Json(entry(post.id, Some(&user)).await?))
}

/// Moves the post to the trash, where the admin restores it or deletes it for good...
pub async fn destroy(Authenticated(user): Authenticated<User>, post: Post) -> laravel::Result<NoContent> {
    user.authorize(PostPolicy::delete, &post).await?;
    not_trashed(&post)?;

    actions::posts::trash(post).await?;

    Ok(NoContent)
}

/// The API knows no trash: what's in it isn't there...
fn not_trashed(post: &Post) -> laravel::Result<()> {
    if post.is_trashed() {
        laravel::abort!(404);
    }

    Ok(())
}

async fn take(step: Step, post: Post) -> laravel::Result<Post> {
    match step {
        Step::Stay => Ok(post),
        Step::Unpublish => actions::posts::unpublish(post).await,
        Step::Publish(at) => actions::posts::publish(post, at).await,
    }
}

/// What the site shows, and besides it everything for those who manage content and their own for authors...
fn visible_to(user: Option<&User>) -> Condition {
    match user {
        Some(user) if user.manages_content() => Post::not_trashed(),
        Some(user) => Post::published() | (Post::not_trashed() & Post::author_id.eq(user.id)),
        None => Post::published(),
    }
}

async fn entry(id: u64, user: Option<&User>) -> laravel::Result<PostEntry> {
    let post = Post::query()
        .filter(Post::id.eq(id))
        .with((Post::featured_media, Post::categories, Post::tags))
        .get()
        .await?;

    match entries(&post, user, true).await?.pop() {
        Some(entry) => Ok(entry),
        None => laravel::abort!(404),
    }
}

/// The posts, loaded with their featured media, categories and tags, as `user` may see them...
async fn entries(posts: &[Post], user: Option<&User>, content: bool) -> laravel::Result<Vec<PostEntry>> {
    let author_ids: Vec<u64> = posts.iter().map(|post| post.author_id).collect();
    let authors = api::authors(&author_ids).await?;
    let mut metas = match user {
        Some(user) => {
            let editable: Vec<u64> = posts
                .iter()
                .filter(|post| user.manages_content() || post.author_id == user.id)
                .map(|post| post.id)
                .collect();
            meta::shown_to(user, Kind::Post, &editable).await?
        }
        None => Default::default(),
    };
    let now = laravel::now().timestamp();

    let mut entries = Vec::with_capacity(posts.len());
    for post in posts {
        let shown =
            post.status == Status::Published && !post.is_trashed() && post.published_at.is_some_and(|at| at <= now);
        entries.push(PostEntry {
            id: post.id,
            status: post.status,
            title: post.title.clone(),
            slug: post.slug.clone(),
            url: if shown {
                Some(route!(blog::show, &post.slug)?)
            } else {
                None
            },
            excerpt: post.excerpt.clone(),
            // Plugins that change summaries aren't told of drafts, and turning one on promises so...
            summary: if shown {
                hooks::excerpt(post).await?
            } else {
                post.summary()
            },
            author: authors.get(&post.author_id).cloned(),
            categories: post
                .categories
                .iter()
                .map(|term| TermLink {
                    id: term.id,
                    name: term.name.clone(),
                    slug: term.slug.clone(),
                })
                .collect(),
            tags: post
                .tags
                .iter()
                .map(|term| TermLink {
                    id: term.id,
                    name: term.name.clone(),
                    slug: term.slug.clone(),
                })
                .collect(),
            featured_media: match &*post.featured_media {
                Some(media) => Some(File::of(media).await?),
                None => None,
            },
            published_at: post.published_at,
            created_at: post.created_at,
            updated_at: post.updated_at,
            content: if content {
                Some(Content::of(&post.content, Kind::Post, post.id).await?)
            } else {
                None
            },
            meta: metas.remove(&post.id),
        });
    }

    Ok(entries)
}
