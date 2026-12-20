//! Finished pages of the public site, kept in the framework's cache store (database locally, Redis in production)
//! so a guest's request skips the database and the templates. Every key holds the cache's generation, a counter that
//! grows whenever anything the site shows changes, so one increment retires every page at once.

use laravel::cache;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

const GENERATION: &str = "page-cache:generation";

/// Keys hold the address, so very long addresses (usually junk query strings) aren't cached...
const MAX_ADDRESS_LENGTH: usize = 500;

/// A page as it was sent: its type and its text...
#[derive(Debug, Serialize, Deserialize)]
pub struct CachedPage {
    pub content_type: String,
    pub body: String,
}

/// The current generation. A store that lost it starts from the current time, so its numbers never meet an older
/// generation's pages...
pub async fn generation() -> laravel::Result<i64> {
    if let Some(generation) = cache::get::<i64>(GENERATION).await? {
        return Ok(generation);
    }

    let start = laravel::now().timestamp().as_millisecond();
    cache::add(GENERATION, start, 3650.days()).await?;

    Ok(cache::get::<i64>(GENERATION).await?.unwrap_or(start))
}

/// Retires every cached page: the next request for each renders it afresh...
pub async fn flush() -> laravel::Result<()> {
    if cache::increment(GENERATION, 1).await?.is_none() {
        generation().await?;
    }

    Ok(())
}

/// The key of a page in a generation; none for an address the cache leaves alone: one with a query other than a page
/// number (searches, tracking parameters), whose every spelling would take its own place in the store, or one too
/// long to be a real page...
pub fn key(generation: i64, path: &str, query: Option<&str>) -> Option<String> {
    let address = match query {
        None => path.to_owned(),
        Some(query) if is_page_number(query) => format!("{path}?{query}"),
        Some(_) => return None,
    };

    (address.len() <= MAX_ADDRESS_LENGTH).then(|| format!("page-cache:{generation}:{address}"))
}

fn is_page_number(query: &str) -> bool {
    query
        .strip_prefix("page=")
        .is_some_and(|page| !page.is_empty() && page.bytes().all(|byte| byte.is_ascii_digit()))
}
