use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::http::File;
use laravel::prelude::*;

use crate::models::{AppearancePolicy, User};
use crate::support::themes::Themes;

/// A theme's `screenshot.png` for its card; it lives beside the templates, not in the public `assets/`...
pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params(slug): Params<String>,
    themes: Inject<Themes>,
) -> laravel::Result<File> {
    user.authorize(AppearancePolicy::manage, ()).await?;

    let theme = themes.get(&slug).filter(|theme| theme.has_screenshot).or_abort(404)?;

    Ok(File::new(theme.screenshot()))
}
