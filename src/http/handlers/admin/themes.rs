use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::view::View;

use crate::models::{AppearancePolicy, User};
use crate::support::themes::{self, Theme, Themes};

/// The installed themes as cards, the active one first, and the folders that aren't usable themes with the reason...
pub async fn index(Authenticated(user): Authenticated<User>, themes: Inject<Themes>) -> laravel::Result<View> {
    user.authorize(AppearancePolicy::manage, ()).await?;

    let active = themes::active().await?.map(|theme| theme.slug.clone());
    let mut installed: Vec<&Theme> = themes.installed().iter().map(|theme| &**theme).collect();
    installed.sort_by_key(|theme| (Some(&theme.slug) != active.as_ref(), theme.manifest.name.to_lowercase()));
    let broken = themes.broken();

    Ok(view("admin.themes.index", data! { installed, broken, active }))
}
