use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::view::View;
use serde::Serialize;

use crate::http::handlers::blog;
use crate::models::{Post, SiteSettings};
use crate::support::hooks::{
    self,
    catalog::{Destination, Kind, Meta, Rendering},
};

/// A post in the feed; `content` is its whole text as HTML when the Reading settings ask for it...
#[derive(Serialize)]
struct Item {
    title: String,
    url: String,
    published: String,
    author: String,
    categories: Vec<String>,
    summary: String,
    content: Option<String>,
}

/// `/feed`: the latest posts as RSS 2.0, newest first, as many as a page of the blog holds...
pub async fn show() -> laravel::Result<View> {
    let site = SiteSettings::current().await?;
    let posts = Post::query()
        .filter(Post::published())
        .with((Post::author, Post::categories))
        .order_by(Post::published_at.desc())
        .order_by(Post::id.desc())
        .limit(site.posts_per_page)
        .get()
        .await?;

    let built = posts
        .iter()
        .map(|post| post.updated_at)
        .max()
        .unwrap_or_else(|| laravel::now().timestamp());
    let mut items = Vec::with_capacity(posts.len());
    for post in &posts {
        items.push(Item {
            title: post.title.clone(),
            url: route!(blog::show, &post.slug)?,
            published: rfc822(post.published_at.unwrap_or(post.created_at))?,
            author: post.author.name.clone(),
            categories: post.categories.iter().map(|category| category.name.clone()).collect(),
            summary: hooks::excerpt(post).await?,
            content: match site.feed_full_text {
                true => Some(hooks::render_content(&post.content, &feed_rendering(post.id)).await?),
                false => None,
            },
        });
    }

    let home = laravel::url::to("/");
    let feed_url = laravel::url::to("/feed");
    let built = rfc822(built)?;

    Ok(view("seo.feed", data! { site, items, home, feed_url, built })
        .with_header("content-type", "application/rss+xml; charset=utf-8"))
}

fn feed_rendering(id: u64) -> Rendering {
    Rendering {
        destination: Destination::Feed,
        kind: Some(Kind::Post),
        id: Some(id),
        meta: Meta::new(),
    }
}

/// RSS dates are RFC 822 dates, such as `Sun, 20 Dec 2026 13:45:00 +0000`...
fn rfc822(at: Timestamp) -> laravel::Result<String> {
    SiteSettings::format(at, "%a, %d %b %Y %H:%M:%S +0000", "UTC")
}
