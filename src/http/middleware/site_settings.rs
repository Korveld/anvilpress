use laravel::head;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::SiteSettings;
use crate::support::{menus, seo, themes};

/// Shares what every page's templates may need: the site's settings as `site` (name, description, language, time
/// zone...), the active theme's manifest as `theme`, the request's path as `current_path` and, on the public site,
/// the theme's menus for `menu(..)`...
#[middleware]
pub async fn share_site_settings(request: Request, next: Next) -> laravel::Result<Response> {
    let theme = themes::active().await?;
    let path = request.path().to_owned();

    let site = SiteSettings::current().await?;

    // The admin shows neither the theme's menus nor the public head, so it skips them...
    if !is_admin(&path) {
        head::merge(seo::defaults(&site));
        if let Some(theme) = &theme {
            laravel::view::share("menus", menus::for_theme(theme, &path).await?);
        }
    }

    laravel::view::share("site", site);
    laravel::view::share("theme", theme.as_deref());
    laravel::view::share("current_path", path);

    Ok(next.run(request).await)
}

fn is_admin(path: &str) -> bool {
    path == "/admin" || path.starts_with("/admin/")
}
