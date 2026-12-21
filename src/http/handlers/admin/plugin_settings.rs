use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;
use serde_json::Value;

use crate::actions;
use crate::models::{Plugin, PluginPolicy, User};
use crate::support::plugins::Plugins;
use crate::support::plugins::fields::{Field, FieldType};

/// A field of the settings form, with what it shows now...
#[derive(Serialize)]
struct FormField<'a> {
    #[serde(flatten)]
    field: &'a Field,
    /// The saved value, or the default; never a secret's...
    value: Option<Value>,
    /// Whether a secret has a value saved...
    saved: bool,
    options: Vec<(String, String)>,
}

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
        .map(|field| FormField {
            field,
            value: match field.secret {
                true => None,
                false => saved.get(&field.key).or(field.default.as_ref()).cloned(),
            },
            saved: field.secret && saved.contains_key(&field.key),
            options: match field.kind {
                FieldType::Select => field
                    .options
                    .iter()
                    .map(|choice| (choice.value.clone(), choice.label.clone()))
                    .collect(),
                _ => Vec::new(),
            },
        })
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
