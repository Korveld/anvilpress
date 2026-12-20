use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::SiteSettings;
use crate::support::{menus, themes};

/// Shares what every page's templates may need: the site's settings as `site` (name, description, language, time
/// zone...), the active theme's manifest as `theme`, the request's path as `current_path` and, on the public site,
/// the theme's menus for `menu(..)`...
#[middleware]
pub async fn share_site_settings(request: Request, next: Next) -> laravel::Result<Response> {
    let theme = themes::active().await?;
    let path = request.path().to_owned();

    // The admin never shows the theme's menus, so it skips loading them...
    if let Some(theme) = &theme
        && !is_admin(&path)
    {
        laravel::view::share("menus", menus::for_theme(theme, &path).await?);
    }

    laravel::view::share("site", SiteSettings::current().await?);
    laravel::view::share("theme", theme.as_deref());
    laravel::view::share("current_path", path);

    Ok(next.run(request).await)
}

fn is_admin(path: &str) -> bool {
    path == "/admin" || path.starts_with("/admin/")
}
