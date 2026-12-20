use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::http::handlers::admin::settings;
use crate::models::{SettingsPolicy, User};
use crate::support::{activity, page_cache};

/// Retires every cached page at once; any change on the site does this by itself, so it's for changes the site can't
/// see, such as edits to a theme's files or to the database by hand...
pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(SettingsPolicy::manage, ()).await?;

    page_cache::flush().await?;
    activity::record("page_cache.cleared", None, serde_json::json!({})).await?;

    Ok(redirect!(settings::edit).with("status", "Cached pages cleared. Visitors get fresh pages now."))
}
