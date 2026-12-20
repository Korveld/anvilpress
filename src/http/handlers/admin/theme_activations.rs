use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;

use crate::http::handlers::admin::themes;
use crate::models::{AppearancePolicy, SiteSettings, User};
use crate::support::themes::Themes;

/// Makes a theme the one the public site renders with, from the next request on...
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(slug): Params<String>,
    installed: Inject<Themes>,
) -> laravel::Result<Redirect> {
    user.authorize(AppearancePolicy::manage, ()).await?;

    let theme = installed.get(&slug).or_abort(404)?;

    let mut settings = SiteSettings::load().await?;
    settings.theme = theme.slug.clone();
    settings.save().await?;

    Ok(redirect!(themes::index).with("status", format!("{} is now the active theme.", theme.manifest.name)))
}
