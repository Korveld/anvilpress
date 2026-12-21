use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};

use crate::models::{Post, Status, Tag};
use crate::support::activity::{self, Subject};
use crate::support::page_cache;

/// How long a post stays in the trash before it's deleted for good, as WordPress's EMPTY_TRASH_DAYS...
pub const TRASH_DAYS: i64 = 30;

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
