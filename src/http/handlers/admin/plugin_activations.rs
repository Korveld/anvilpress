use laravel::container::Inject;
use laravel::prelude::*;

use crate::actions;
use crate::http::handlers::admin::plugins;
use crate::models::PluginPolicy;
use crate::support::plugins::Plugins;

#[laravel::input]
#[validate(authorize(PluginPolicy::manage))]
pub struct EnablePlugin {
    /// The permissions the admin saw and confirmed, as the plugin's manifest names them...
    #[serde(default)]
    #[validate(max_items(100))]
    permissions: Vec<String>,
}

/// Turns a plugin on, once the admin confirmed the permissions it asks for...
pub async fn store(
    Params(slug): Params<String>,
    installed: Inject<Plugins>,
    Valid(form): Valid<EnablePlugin>,
) -> laravel::Result<Redirect> {
    let plugin = installed.get(&slug).or_abort(404)?;

    match actions::plugins::enable(plugin, &form.permissions).await? {
        Some(_) => Ok(redirect!(plugins::index).with("status", format!("{} is on.", plugin.manifest.name))),
        None => Ok(redirect!(plugins::index).with(
            "error",
            format!(
                "{} asks for other permissions now. Look at them again.",
                plugin.manifest.name
            ),
        )),
    }
}

#[laravel::input]
#[validate(authorize(PluginPolicy::manage))]
pub struct DisablePlugin {}

pub async fn destroy(
    Params(slug): Params<String>,
    installed: Inject<Plugins>,
    Valid(_): Valid<DisablePlugin>,
) -> laravel::Result<Redirect> {
    let plugin = installed.get(&slug).or_abort(404)?;

    actions::plugins::disable(plugin).await?;

    Ok(redirect!(plugins::index).with("status", format!("{} is off.", plugin.manifest.name)))
}
