use laravel::prelude::*;

use crate::models::SiteSettings;

/// `/robots.txt`: keeps crawlers out of the admin and points them at the sitemap; when the site discourages search
/// engines, keeps them out of everything...
pub async fn show() -> laravel::Result<Response> {
    let site = SiteSettings::current().await?;

    let rules = if site.discourage_search_engines {
        "User-agent: *\nDisallow: /\n".to_owned()
    } else {
        format!(
            "User-agent: *\nDisallow: /admin/\n\nSitemap: {}\n",
            laravel::url::to("/sitemap.xml")
        )
    };

    Ok(rules.with_header("content-type", "text/plain; charset=utf-8"))
}
