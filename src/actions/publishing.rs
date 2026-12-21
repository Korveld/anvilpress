use laravel::model::update;

use crate::models::{Page, Post, Status};

/// Publishes every scheduled post and page whose date has come; returns how many changed. One by one rather than in
/// bulk, so model events log each one and retire the cached pages...
pub async fn publish_due() -> laravel::Result<u64> {
    let now = laravel::now();

    let posts = Post::query()
        .filter(Post::status.eq(Status::Scheduled) & Post::published_at.le(now.clone()) & Post::not_trashed())
        .get()
        .await?;
    let pages = Page::query()
        .filter(Page::status.eq(Status::Scheduled) & Page::published_at.le(now) & Page::not_trashed())
        .get()
        .await?;
    let count = (posts.len() + pages.len()) as u64;

    for mut post in posts {
        update!(post {
            status: Status::Published
        })
        .await?;
    }
    for mut page in pages {
        update!(page {
            status: Status::Published
        })
        .await?;
    }

    Ok(count)
}
