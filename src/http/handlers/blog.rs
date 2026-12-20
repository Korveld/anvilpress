use laravel::prelude::*;
use laravel::view::{Html, View};
use serde::Serialize;

use crate::models::{Media, Post};
use crate::support::blocks;
use crate::support::themes::{self, Template};

/// The post's featured image: `url` is absolute, as link previews need...
#[derive(Serialize)]
struct Featured {
    url: String,
    width: Option<i32>,
    height: Option<i32>,
}

pub async fn show(Params(slug): Params<String>) -> laravel::Result<View> {
    let post = Post::query()
        .filter(Post::slug.eq(slug) & Post::published())
        .with((Post::author, Post::categories, Post::tags))
        .first_or_fail()
        .await?;

    let featured = match post.featured_media_id {
        Some(id) => match Media::find(id).await? {
            Some(media) => Some(Featured {
                url: media.insert_url().await?,
                width: media.width,
                height: media.height,
            }),
            None => None,
        },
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
