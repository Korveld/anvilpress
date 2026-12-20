//! What the public site's lists of posts show: one card per post with its cover, date, excerpt and categories.

use laravel::db::Condition;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{Category, Media, MediaSize, Post};

/// How many posts a list shows until the Reading settings bring pagination...
const LATEST: u64 = 10;

/// A cover image: the post's featured image when it is an image...
#[derive(Debug, Serialize)]
pub struct Featured {
    pub url: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct PostCard {
    pub title: String,
    pub slug: String,
    pub published_at: Option<Timestamp>,
    pub summary: String,
    pub featured: Option<Featured>,
    pub categories: Vec<Category>,
}

impl Featured {
    /// The cover a list shows: the medium copy, which is plenty for a card...
    pub async fn card(media: &Media) -> laravel::Result<Option<Self>> {
        Self::of(media, media.size_url(MediaSize::Medium).await?)
    }

    /// The cover above a post and in its link previews...
    pub async fn full(media: &Media) -> laravel::Result<Option<Self>> {
        Self::of(media, media.insert_url().await?)
    }

    fn of(media: &Media, url: String) -> laravel::Result<Option<Self>> {
        Ok(media.is_image().then_some(Self {
            url,
            width: media.width,
            height: media.height,
        }))
    }
}

/// The latest published posts, newest first...
pub async fn latest() -> laravel::Result<Vec<PostCard>> {
    cards(Post::published()).await
}

/// The latest published posts that also match `condition`, such as being in a category...
pub async fn latest_where(condition: Condition) -> laravel::Result<Vec<PostCard>> {
    cards(Post::published() & condition).await
}

async fn cards(filter: Condition) -> laravel::Result<Vec<PostCard>> {
    let posts = Post::query()
        .filter(filter)
        .with((Post::featured_media, Post::categories))
        .order_by(Post::published_at.desc())
        .order_by(Post::id.desc())
        .limit(LATEST)
        .get()
        .await?;

    let mut cards = Vec::with_capacity(posts.len());
    for post in posts {
        let featured = match &*post.featured_media {
            Some(media) => Featured::card(media).await?,
            None => None,
        };
        cards.push(PostCard {
            summary: post.summary(),
            featured,
            categories: post.categories.to_vec(),
            title: post.title,
            slug: post.slug,
            published_at: post.published_at,
        });
    }

    Ok(cards)
}
