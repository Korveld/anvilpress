use laravel::head::{self, Head, Robots};
use laravel::pagination;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use crate::models::{Post, SiteSettings};
use crate::support::listings::Feed;
use crate::support::themes::{self, Template};
use crate::support::{hooks, search, seo};

/// Longer terms are refused rather than searched, so a search stays cheap...
pub const MAX_TERMS: usize = 100;

#[laravel::query]
pub struct SearchQuery {
    #[default]
    q: String,
}

/// What the search page shows besides the results: the terms as typed and why there are no results, if so...
#[derive(Serialize)]
struct Search {
    terms: String,
    too_long: bool,
}

/// Published posts matching `?q=` in the title or the text in the site's language, best matches first, a page at a
/// time. Blank terms show only the form...
pub async fn index(Query(query): Query<SearchQuery>) -> laravel::Result<View> {
    let terms = query.q.trim().to_owned();
    let too_long = terms.chars().count() > MAX_TERMS;

    let feed = if terms.is_empty() || too_long {
        if pagination::current_page() > 1 {
            laravel::abort!(404);
        }
        None
    } else {
        let settings = SiteSettings::current().await?;
        let posts = search::posts(&terms, &settings.language)
            .with((Post::featured_media, Post::categories))
            .paginate(settings.posts_per_page)
            .await?;
        Some(Feed::of(posts).await?)
    };

    let title = match &feed {
        Some(feed) => seo::list_title(&format!("Search results for “{terms}”"), &feed.pagination),
        None => "Search".to_owned(),
    };
    head::merge(Head::new().title(title).robots([Robots::NoIndex, Robots::Follow]));
    hooks::head(Template::Search.kind(), None).await?;

    let total = feed.as_ref().map(|feed| feed.total).unwrap_or_default();
    let (posts, pagination) = match feed {
        Some(feed) => (Some(feed.posts), Some(feed.pagination)),
        None => (None, None),
    };
    let search = Search { terms, too_long };
    let max_terms = MAX_TERMS;

    Ok(themes::current()
        .await?
        .view(Template::Search, data! { search, posts, pagination, total, max_terms }))
}
