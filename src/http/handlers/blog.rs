use laravel::prelude::*;
use laravel::view::{Html, View};

use crate::models::Post;
use crate::support::blocks;
use crate::support::listings::Featured;
use crate::support::themes::{self, Template};

pub async fn show(Params(slug): Params<String>) -> laravel::Result<View> {
    let post = Post::query()
        .filter(Post::slug.eq(slug) & Post::published())
        .with((Post::author, Post::featured_media, Post::categories, Post::tags))
        .first_or_fail()
        .await?;

    let featured = match &*post.featured_media {
        Some(media) => Featured::full(media).await?,
        None => None,
    };

    let body = Html::raw(blocks::render(&post.content));
    let description = post.summary();
    let canonical_url = route!(show, &post.slug)?;

    let theme = themes::current().await?;

    Ok(theme
        .view(
            Template::Single(&post.slug),
            data! { post, description, featured, canonical_url },
        )
        .with_html("body", body))
}
