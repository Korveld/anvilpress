use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::view::View;

use crate::actions;
use crate::models::{Plugin, PluginPolicy, User};
use crate::support::plugins::Plugins;
use crate::support::plugins::fields::FormField;

pub async fn edit(
    Authenticated(user): Authenticated<User>,
    Params(slug): Params<String>,
    installed: Inject<Plugins>,
) -> laravel::Result<View> {
    user.authorize(PluginPolicy::manage, ()).await?;
    let plugin = installed.get(&slug).or_abort(404)?;
    let manifest = &plugin.manifest;
    if manifest.settings.is_empty() {
        laravel::abort!(404);
    }

    let row = Plugin::query().filter(Plugin::slug.eq(&slug)).first().await?;
    let saved = row.as_ref().map(Plugin::saved_settings).unwrap_or_default();
    let fields: Vec<FormField> = manifest
        .settings
        .iter()
        .map(|field| FormField::new(field, saved.get(&field.key)))
        .collect();
    let name = &manifest.name;

    Ok(view("admin.plugins.settings", data! { slug, name, fields }))
}

#[laravel::input]
#[validate(authorize(PluginPolicy::manage))]
pub struct UpdatePluginSettings {
    #[serde(default)]
    /// Empty fields come as `None`...
    #[validate(max_items(50))]
    settings: HashMap<String, Option<String>>,
}

pub async fn update(
    Params(slug): Params<String>,
    installed: Inject<Plugins>,
    Valid(form): Valid<UpdatePluginSettings>,
) -> laravel::Result<Redirect> {
    let plugin = installed.get(&slug).or_abort(404)?;
    if plugin.manifest.settings.is_empty() {
        laravel::abort!(404);
    }

    match actions::plugins::save_settings(&plugin, &form.settings).await? {
        Ok(()) => Ok(redirect!(edit, &slug).with("status", "Settings saved.")),
        Err(errors) => Err(errors.into()),
    }
}
