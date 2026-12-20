use laravel::axum::body::{Body, to_bytes};
use laravel::axum::http::Method;
use laravel::cache;
use laravel::config::Section;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::config::page_cache::PageCache;
use crate::support::page_cache::{self, CachedPage};

/// The largest page kept, so an unusual response can't fill the store...
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;

/// What the cache answers with, besides the page itself...
const CACHED_TYPES: [&str; 4] = ["text/html", "application/xml", "application/rss+xml", "text/plain"];

/// Serves guests' `GET` requests for public pages from the page cache, and keeps successful pages there. Visitors
/// with a session (someone signed in to the admin) always get a fresh page, and so does everything when the cache
/// store fails...
#[middleware]
pub async fn serve_cached_pages(config: Section<PageCache>, request: Request, next: Next) -> laravel::Result<Response> {
    if !config.enabled || !is_guest_read(&request) {
        return Ok(next.run(request).await);
    }

    let key = match page_cache::generation().await {
        Ok(generation) => page_cache::key(generation, request.path(), request.uri().query()),
        Err(error) => {
            tracing::warn!(%error, "the page cache can't be read");
            None
        }
    };
    let Some(key) = key else {
        return Ok(next.run(request).await);
    };

    if let Ok(Some(page)) = cache::get::<CachedPage>(&key).await {
        return Ok(page
            .body
            .with_header("content-type", page.content_type)
            .with_header("x-page-cache", "hit"));
    }

    let is_get = request.method() == Method::GET;
    let response = next.run(request).await;
    let Some(content_type) = storable_type(&response).filter(|_| is_get) else {
        return Ok(response);
    };

    let (parts, body) = response.into_http().into_parts();
    let bytes = to_bytes(body, MAX_PAGE_BYTES).await?;
    if let Ok(text) = std::str::from_utf8(&bytes) {
        let page = CachedPage {
            content_type,
            body: text.to_owned(),
        };
        if let Err(error) = cache::put(&key, &page, config.ttl).await {
            tracing::warn!(%error, "a page couldn't be cached");
        }
    }

    let mut response = Response::new(laravel::axum::http::Response::from_parts(parts, Body::from(bytes)));
    response
        .headers_mut()
        .insert("x-page-cache", laravel::axum::http::HeaderValue::from_static("miss"));

    Ok(response)
}

/// A `GET` or `HEAD` from someone without a session: the public site never starts one, so only the admin's visitors
/// carry the cookie...
fn is_guest_read(request: &Request) -> bool {
    let method = request.method();

    (method == Method::GET || method == Method::HEAD) && request.cookie(&laravel::config().session.cookie).is_none()
}

/// The response's type when it may be kept: a `200` of one of the cached types that sets no cookies...
fn storable_type(response: &Response) -> Option<String> {
    if response.status() != StatusCode::OK || response.headers().contains_key("set-cookie") {
        return None;
    }

    let content_type = response.headers().get("content-type")?.to_str().ok()?;
    CACHED_TYPES
        .iter()
        .any(|cached| content_type.starts_with(cached))
        .then(|| content_type.to_owned())
}
