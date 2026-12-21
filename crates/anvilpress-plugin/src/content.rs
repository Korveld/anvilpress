//! Published posts and pages, as the site shows them. Needs `content = ["read"]` in the manifest.

use anvilpress_plugin_api::host::ContentRequest;
use anvilpress_plugin_api::{Entry, Kind};

use crate::{Result, host};

/// A published post by id; `None` when the site doesn't show it...
pub fn post(id: u64) -> Result<Option<Entry>> {
    get(ContentRequest {
        kind: Kind::Post,
        id: Some(id),
        slug: None,
    })
}

/// A published post by slug...
pub fn post_by_slug(slug: &str) -> Result<Option<Entry>> {
    get(ContentRequest {
        kind: Kind::Post,
        id: None,
        slug: Some(slug.to_owned()),
    })
}

/// A published page by id...
pub fn page(id: u64) -> Result<Option<Entry>> {
    get(ContentRequest {
        kind: Kind::Page,
        id: Some(id),
        slug: None,
    })
}

fn get(request: ContentRequest) -> Result<Option<Entry>> {
    host::call(host::content_get, &request)
}
