//! What search engines and link previews read about the public site: the `<head>` of its pages (titles,
//! descriptions, canonical addresses, Open Graph and Twitter tags, JSON-LD), and the sitemap, feed and robots.txt.

use laravel::head::schema::WebSite;
use laravel::head::{Feed, Head, OgType, Robots, TwitterCard};
use serde_json::json;

use crate::models::SiteSettings;
use crate::support::listings::Pagination;

/// What every public page's head starts from; handlers merge their own title, description and tags over it...
pub fn defaults(site: &SiteSettings) -> Head {
    let mut head = Head::new()
        .title_template(format!("%s – {}", site.name))
        .canonical()
        .og_type(OgType::Website)
        .og_site_name(&site.name)
        .twitter_card(TwitterCard::Summary)
        .feed(Feed::rss(laravel::url::to("/feed")).title(&site.name));

    if !site.description.is_empty() {
        head = head.description(&site.description);
    }
    if site.discourage_search_engines {
        head = head.robots([Robots::NoIndex, Robots::NoFollow]);
    }

    head
}

/// The home page's title: the site's name with its description, as WordPress titles it...
pub fn home_title(site: &SiteSettings) -> String {
    if site.description.is_empty() {
        site.name.clone()
    } else {
        format!("{} – {}", site.name, site.description)
    }
}

/// A list's title, numbered after its first page...
pub fn list_title(title: &str, pagination: &Pagination) -> String {
    if pagination.current > 1 {
        format!("{title} – Page {}", pagination.current)
    } else {
        title.to_owned()
    }
}

/// A page of a list keeps `?page=N` in its canonical address and links its neighbours...
pub fn paged(pagination: &Pagination) -> Head {
    let mut head = Head::new().canonical_with_query(["page"]);
    if let Some(previous) = &pagination.previous {
        head = head.prev_page(previous);
    }
    if let Some(next) = &pagination.next {
        head = head.next_page(next);
    }

    head
}

/// The site for search results, with its search box (`SearchAction`)...
pub fn website(site: &SiteSettings) -> WebSite {
    let search = laravel::url::to("/search");

    WebSite::new().name(&site.name).url(laravel::url::to("/")).set(
        "potentialAction",
        json!({
            "@type": "SearchAction",
            "target": format!("{search}?q={{search_term_string}}"),
            "query-input": "required name=search_term_string",
        }),
    )
}
