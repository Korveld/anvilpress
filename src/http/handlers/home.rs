use laravel::pagination;
use laravel::prelude::*;
use laravel::view::View;

use crate::http::handlers::site_pages;
use crate::models::SiteSettings;
use crate::support::listings;
use crate::support::themes::{self, Template};

/// The home page: the page chosen in the Reading settings, or the latest posts...
pub async fn show() -> laravel::Result<View> {
    if let Some(page) = SiteSettings::current().await?.front_page().await? {
        if pagination::current_page() > 1 {
            laravel::abort!(404);
        }
        let slug = page.slug.clone();
        let path = page.path().await?;

        return site_pages::render(page, &path, Vec::new(), Template::FrontPage(Some(&slug))).await;
    }

    let feed = listings::latest().await?;

    Ok(themes::current().await?.view(
        Template::FrontPage(None),
        data! { posts => feed.posts, pagination => feed.pagination },
    ))
}
