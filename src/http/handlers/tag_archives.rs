use laravel::head::{self, Head};
use laravel::prelude::*;
use laravel::view::View;

use crate::models::{Post, Tag};
use crate::support::themes::{self, Template};
use crate::support::{hooks, listings, seo};

/// A tag's published posts, at `/tag/{slug}`...
pub async fn show(Params(slug): Params<String>) -> laravel::Result<View> {
    let tag = Tag::query().filter(Tag::slug.eq(slug)).first_or_fail().await?;
    let feed = listings::latest_where(Post::tags.exists_where(Tag::id.eq(tag.id))).await?;

    head::merge(
        Head::new()
            .title(seo::list_title(&tag.name, &feed.pagination))
            .description(format!("Posts tagged “{}”.", tag.name)),
    );

    hooks::head("tag", Some(tag.id)).await?;

    let theme = themes::current().await?;

    Ok(theme.view(
        Template::Tag(&tag.slug),
        data! { term => tag, taxonomy => "tag", posts => feed.posts, pagination => feed.pagination },
    ))
}
