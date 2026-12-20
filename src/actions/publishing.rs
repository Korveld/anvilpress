use laravel::model::update;

use crate::models::{Page, Post, Status};
use crate::support::page_cache;

/// Publishes every scheduled post and page whose date has come; returns how many changed...
pub async fn publish_due() -> laravel::Result<u64> {
    let now = laravel::now();

    // Bulk updates skip model events; switch to per-row updates once publishing fires hooks (stage 6)...
    let posts = update!(
        Post::query().filter(
            Post::status.eq(Status::Scheduled) & Post::published_at.le(now.clone()) & Post::not_trashed()
        ) {
            status: Status::Published,
        }
    )
    .await?;

    let pages = update!(
        Page::query().filter(
            Page::status.eq(Status::Scheduled) & Page::published_at.le(now) & Page::not_trashed()
        ) {
            status: Status::Published,
        }
    )
    .await?;

    if posts + pages > 0 {
        page_cache::flush().await?;
    }

    Ok(posts + pages)
}
