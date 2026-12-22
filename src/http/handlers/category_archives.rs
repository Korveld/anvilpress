use laravel::head::{self, Head};
use laravel::prelude::*;
use laravel::view::View;

use crate::models::{Category, Post};
use crate::support::themes::{self, Template};
use crate::support::{hooks, listings, seo};

/// A category's published posts, at `/category/{slug}`...
pub async fn show(Params(slug): Params<String>) -> laravel::Result<View> {
    let category = Category::query()
        .filter(Category::slug.eq(slug))
        .first_or_fail()
        .await?;
    let feed = listings::latest_where(Post::categories.exists_where(Category::id.eq(category.id))).await?;

    head::merge(
        Head::new()
            .title(seo::list_title(&category.name, &feed.pagination))
            .description(format!("Posts in the category “{}”.", category.name)),
    );

    hooks::head("category", Some(category.id)).await?;

    let theme = themes::current().await?;

    Ok(theme.view(
        Template::Category(&category.slug),
        data! { term => category, taxonomy => "category", posts => feed.posts, pagination => feed.pagination },
    ))
}
