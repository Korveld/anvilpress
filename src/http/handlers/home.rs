use laravel::head::{self, Head};
use laravel::pagination;
use laravel::prelude::*;
use laravel::view::View;

use crate::http::handlers::site_pages;
use crate::models::SiteSettings;
use crate::support::themes::{self, Template};
use crate::support::{hooks, listings, seo};

/// The home page: the page chosen in the Reading settings, or the latest posts...
pub async fn show() -> laravel::Result<View> {
    let site = SiteSettings::current().await?;
    head::merge(Head::new().schema(seo::website(&site)));

    if let Some(page) = site.front_page().await? {
        if pagination::current_page() > 1 {
            laravel::abort!(404);
        }
        let slug = page.slug.clone();
        let path = page.path().await?;

        let view = site_pages::render(page, &path, Vec::new(), Template::FrontPage(Some(&slug))).await?;
        head::merge(Head::new().exact_title(seo::home_title(&site)));

        return Ok(view);
    }

    let feed = listings::latest().await?;
    head::merge(Head::new().exact_title(seo::list_title(&seo::home_title(&site), &feed.pagination)));
    hooks::head(Template::FrontPage(None).kind(), None).await?;

    Ok(themes::current().await?.view(
        Template::FrontPage(None),
        data! { posts => feed.posts, pagination => feed.pagination },
    ))
}
