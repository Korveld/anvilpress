mod admin_context;
mod handle_inertia_requests;
mod pagination;
mod site_settings;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use admin_context::share_admin_context;
pub use handle_inertia_requests::HandleInertiaRequests;
pub use pagination::canonical_page;
pub use site_settings::share_site_settings;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}
