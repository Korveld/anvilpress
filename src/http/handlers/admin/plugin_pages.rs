use std::collections::BTreeMap;

use laravel::auth::Authenticated;
use laravel::axum::extract::Query as AnyQuery;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::view::View;

use crate::models::{PluginPolicy, User};
use crate::support::plugins::Plugins;

/// More of the address's query than this isn't handed to a plugin...
const MAX_QUERY: usize = 50;

/// A page of a plugin that's on: the admin's frame around what the plugin describes. When the plugin fails, the frame
/// says so instead; why is for those who manage plugins...
pub async fn show(
    Authenticated(user): Authenticated<User>,
    Params((slug, page)): Params<(String, String)>,
    installed: Inject<Plugins>,
    request: Request,
) -> laravel::Result<View> {
    let plugin = installed
        .get(&slug)
        .filter(|plugin| plugin.is_enabled())
        .or_abort(404)?;
    let page = plugin.page(&page).or_abort(404)?;
    user.authorize(PluginPolicy::open_page, page).await?;

    if let Some(frame) = plugin.frame(page) {
        let (name, title) = (&plugin.manifest.name, &page.title);
        return Ok(view("admin.plugins.page", data! { name, title, frame }));
    }

    let query = AnyQuery::<BTreeMap<String, String>>::try_from_uri(request.uri())
        .map(|AnyQuery(query)| query.into_iter().take(MAX_QUERY).collect())
        .unwrap_or_default();
    let (name, title) = (&plugin.manifest.name, &page.title);

    match plugin.describe_page(page, &user, query).await {
        Ok(content) => Ok(view("admin.plugins.page", data! { name, title, content })),
        Err(error) => {
            let reason = user.can(PluginPolicy::manage, ()).await?.then_some(error);
            Ok(
                view("admin.plugins.page", data! { name, title, reason, failed => true })
                    .with_status(StatusCode::BAD_GATEWAY),
            )
        }
    }
}
