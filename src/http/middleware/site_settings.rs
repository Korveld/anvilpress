use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::SiteSettings;
use crate::support::themes;

/// Shares what every page's templates may need: the site's settings as `site` (name, description, language, time
/// zone...), the active theme's manifest as `theme` and the request's path as `current_path`...
#[middleware]
pub async fn share_site_settings(request: Request, next: Next) -> laravel::Result<Response> {
    laravel::view::share("site", SiteSettings::current().await?);
    laravel::view::share("theme", themes::active().await?.as_deref());
    laravel::view::share("current_path", request.path().to_owned());

    Ok(next.run(request).await)
}
