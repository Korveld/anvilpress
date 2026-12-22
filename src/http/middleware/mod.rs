mod activity_source;
mod admin_context;
mod api;
mod cached_pages;
mod handle_inertia_requests;
mod pagination;
mod security;
mod site_settings;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use activity_source::remember_activity_source;
pub use admin_context::share_admin_context;
pub use api::{remember_api_source, require_token, require_write, throttle_api};
pub use cached_pages::serve_cached_pages;
pub use handle_inertia_requests::HandleInertiaRequests;
pub use pagination::canonical_page;
pub use security::security_headers;
pub use site_settings::share_site_settings;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}

/// The admin's paths: `/admin` and everything under it.
fn is_admin_path(path: &str) -> bool {
    path == "/admin" || path.starts_with("/admin/")
}
