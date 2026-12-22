//! HTTP requests to the hosts the manifest allows (`http = ["api.example.com"]`). Redirects aren't followed: a
//! `3xx` comes back with its `Location`. Bodies are text of up to 1 MB.

pub use anvilpress_plugin_api::host::{FetchRequest as Request, FetchResponse as Response};

use crate::{Result, host};

pub fn fetch(request: &Request) -> Result<Response> {
    host::call(host::http_fetch, request)
}

pub fn get(url: impl Into<String>) -> Result<Response> {
    fetch(&Request::get(url))
}
