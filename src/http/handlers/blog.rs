use laravel::prelude::*;
use laravel::view::{Html, View};

use crate::http::handlers::home;
use crate::models::{Post, SiteSettings};
use crate::support::blocks;
use crate::support::listings::{self, Featured};
use crate::support::themes::{self, Template};

/// The latest posts when the home page shows a page; otherwise they're on the home page, so `/blog` goes there...
pub async fn index(request: Request) -> laravel::Result<Response> {
    if SiteSettings::current().await?.front_page().await?.is_none() {
        let home = route!(home::show)?;
        let target = match request.uri().query() {
            Some(query) => format!("{home}?{query}"),
            None => home,
        };
        return Ok(Redirect::to(target).permanent().into_response());
    }

    let feed = listings::latest().await?;
    let theme = themes::current().await?;

    Ok(theme
        .view(
            Template::Home,
            data! { posts => feed.posts, pagination => feed.pagination },
        )
        .into_response())
}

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
