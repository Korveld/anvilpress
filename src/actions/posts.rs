use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::invalid;
use serde_json::Value;

use crate::actions::{documents, post_meta};
use crate::models::{Media, Post, Status, Tag, User};
use crate::support::activity::{self, Subject};
use crate::support::blocks::Document;
use crate::support::hooks::{
    self,
    catalog::{self, Kind, Meta, PostDraft, PostSaving, Saving},
};
use crate::support::page_cache;
use crate::support::plugins::meta;

/// How long a post stays in the trash before it's deleted for good, as WordPress's EMPTY_TRASH_DAYS...
pub const TRASH_DAYS: i64 = 30;

/// What a post is saved with, from the editor or the API; a part that's none is empty or, for the slug, made from the
/// title...
#[derive(Debug, Default)]
pub struct PostFields {
    pub title: String,
    pub slug: Option<String>,
    pub content: Option<Value>,
    /// What plugins' panels hold, by plugin and field (`plugins::meta`); fields left out stay as they are...
    pub meta: Option<Value>,
    pub excerpt: Option<String>,
    pub category_ids: Vec<u64>,
    pub tag_ids: Vec<u64>,
    /// Names separated by commas...
    pub new_tags: Option<String>,
    pub featured_media_id: Option<u64>,
}

/// Creates a draft by `user`...
pub async fn create(user: &User, fields: PostFields) -> laravel::Result<Post> {
    let featured_media_id = featured_image(fields.featured_media_id).await?;
    let meta = meta::check(user, Kind::Post, None, fields.meta).await?;
    let (draft, content) = drafted(
        &fields.title,
        fields.slug,
        fields.excerpt,
        fields.content,
        None,
        user.id,
        meta.saved,
    )
    .await?;
    let slug = slug_for(draft.slug.as_deref(), &draft.title, None).await?;

    db::transaction(async |_| {
        let post = create!(Post {
            author: user,
            title: &draft.title,
            slug: &slug,
            content: &content,
            excerpt: &draft.excerpt,
            featured_media_id: featured_media_id,
        })
        .await?;

        sync_terms(
            &post,
            &fields.category_ids,
            &fields.tag_ids,
            fields.new_tags.as_deref().unwrap_or_default(),
        )
        .await?;
        post_meta::store(Kind::Post, post.id, &meta.changes).await?;

        Ok(post)
    })
    .await
}

/// Saves the post as `user` left it...
pub async fn save(user: &User, mut post: Post, fields: PostFields) -> laravel::Result<Post> {
    let featured_media_id = featured_image(fields.featured_media_id).await?;
    let meta = meta::check(user, Kind::Post, Some(post.id), fields.meta).await?;
    let (draft, content) = drafted(
        &fields.title,
        fields.slug,
        fields.excerpt,
        fields.content,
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

        sync_terms(
            &post,
            &fields.category_ids,
            &fields.tag_ids,
            fields.new_tags.as_deref().unwrap_or_default(),
        )
        .await?;
        post_meta::save_for_post(&mut post, before, &meta.changes).await
    })
    .await?;

    Ok(post)
}

/// What was sent, checked, then passed through the `post.saving` filter, which may change it or refuse it...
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
        content: catalog::document(&documents::checked(content).await?)?,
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
        return unique_slug(title, except).await;
    };

    let slug = typed.slug();

    if slug.is_empty() {
        invalid!(slug => "The slug needs at least one letter or number.");
    }

    if slug_taken(&slug, except).await? {
        invalid!(slug => "Another post already uses this slug.");
    }

    Ok(slug)
}

/// Turns `source` into a slug no other post uses, adding `-2`, `-3`, … when it's taken...
pub async fn unique_slug(source: &str, except: Option<u64>) -> laravel::Result<String> {
    let base = match source.slug() {
        slug if slug.is_empty() => "post".to_owned(),
        slug => slug,
    };

    let mut candidate = base.clone();
    let mut suffix = 2;

    while slug_taken(&candidate, except).await? {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }

    Ok(candidate)
}

pub async fn slug_taken(slug: &str, except: Option<u64>) -> laravel::Result<bool> {
    Post::query()
        .filter(Post::slug.eq(slug))
        .filter(except.map(|id| Post::id.ne(id)))
        .exists()
        .await
}

/// Replaces the post's categories and tags; `new_tags` is a comma-separated list of tag names, created when missing...
pub async fn sync_terms(post: &Post, category_ids: &[u64], tag_ids: &[u64], new_tags: &str) -> laravel::Result<()> {
    let mut tag_ids = tag_ids.to_vec();

    for name in new_tags.split(',').map(str::trim).filter(|name| !name.is_empty()) {
        let tag = find_or_create_tag(name).await?;

        if !tag_ids.contains(&tag.id) {
            tag_ids.push(tag.id);
        }
    }

    let categories = post.categories().sync(category_ids).await?;
    let tags = post.tags().sync(&tag_ids).await?;

    // Syncing the join tables saves no model, so no model event logs the change or retires the pages that list the
    // post...
    let mut fields = Vec::new();
    if !categories.attached.is_empty() || !categories.detached.is_empty() {
        fields.push("categories");
    }
    if !tags.attached.is_empty() || !tags.detached.is_empty() {
        fields.push("tags");
    }
    activity::record_changes("post.updated", Subject::from(post), &fields).await?;

    page_cache::flush().await
}

/// Publishes now, or schedules the post when `at` is in the future...
pub async fn publish(mut post: Post, at: Option<Timestamp>) -> laravel::Result<Post> {
    let now = laravel::now().timestamp();
    let at = at.unwrap_or(now);
    let status = if at > now { Status::Scheduled } else { Status::Published };

    update!(post {
        status: status,
        published_at: at
    })
    .await?;

    Ok(post)
}

pub async fn unpublish(mut post: Post) -> laravel::Result<Post> {
    update!(post { status: Status::Draft }).await?;

    Ok(post)
}

async fn find_or_create_tag(name: &str) -> laravel::Result<Tag> {
    let slug = name.slug();

    if let Some(tag) = Tag::query().filter(Tag::slug.eq(&slug)).first().await? {
        return Ok(tag);
    }

    create!(Tag {
        name: name,
        slug: &slug
    })
    .await
}

pub async fn trash(mut post: Post) -> laravel::Result<Post> {
    update!(post {
        deleted_at: laravel::now()
    })
    .await?;

    Ok(post)
}

/// Restored posts come back as drafts, as in WordPress, so nothing reappears on the site by surprise...
pub async fn restore(mut post: Post) -> laravel::Result<Post> {
    update!(post {
        deleted_at: None::<Timestamp>,
        status: Status::Draft
    })
    .await?;

    Ok(post)
}

/// Deletes posts that have been in the trash for longer than `days`; returns how many went...
pub async fn empty_trash(days: i64) -> laravel::Result<u64> {
    let cutoff = laravel::now() - days.days();

    // One by one rather than in bulk, so each deletion is logged...
    let due = Post::query()
        .filter(Post::trashed() & Post::deleted_at.lt(cutoff))
        .get()
        .await?;
    let count = due.len() as u64;

    for post in due {
        post.delete().await?;
    }

    Ok(count)
}
