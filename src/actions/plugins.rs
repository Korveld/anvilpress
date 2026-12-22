use std::collections::HashMap;
use std::sync::Arc;

use laravel::db::Json;
use laravel::model::update;
use laravel::validation::InvalidInput;
use serde_json::{Map, Value, json};

use crate::models::{Plugin, User};
use crate::support::activity;
use crate::support::page_cache;
use crate::support::plugins::manifest::{AdminPage, PageAction};
use crate::support::plugins::pages::Outcome;
use crate::support::plugins::{InstalledPlugin, Plugins, fields};

/// Turns a plugin on once an admin confirmed exactly the permissions it asks for now; otherwise says why not: the list
/// they saw is no longer the plugin's (it was updated in between), or a plugin that's on has one of its shortcodes...
pub async fn enable(
    plugin: &Arc<InstalledPlugin>,
    confirmed: &[String],
    installed: &Plugins,
) -> laravel::Result<Result<Plugin, String>> {
    let asked = plugin.manifest.permissions.list();
    let mut expected = asked.clone();
    let mut confirmed = confirmed.to_vec();
    expected.sort();
    confirmed.sort();
    confirmed.dedup();
    if expected != confirmed {
        return Ok(Err(format!(
            "{} asks for other permissions now. Look at them again.",
            plugin.manifest.name
        )));
    }
    if let Some((shortcode, owner)) = installed.shortcode_taken(plugin) {
        return Ok(Err(format!(
            "{} can't be turned on while {} handles the shortcode [{shortcode}].",
            plugin.manifest.name, owner.manifest.name
        )));
    }

    let mut row = Plugin::for_slug(&plugin.slug).await?;
    update!(row {
        enabled: true,
        permissions: Json(asked.clone()),
        failed_at: None::<laravel::time::Timestamp>,
        last_error: None::<String>,
    })
    .await?;
    plugin.enable(plugin.settings_from(&row)).await?;

    activity::record(
        "plugin.enabled",
        Some(plugin.subject(&row)),
        json!({ "plugin": plugin.slug, "permissions": asked }),
    )
    .await?;

    Ok(Ok(row))
}

pub async fn disable(plugin: &Arc<InstalledPlugin>) -> laravel::Result<()> {
    let mut row = Plugin::for_slug(&plugin.slug).await?;
    update!(row { enabled: false }).await?;
    plugin.disable().await?;

    activity::record(
        "plugin.disabled",
        Some(plugin.subject(&row)),
        json!({ "plugin": plugin.slug }),
    )
    .await
}

/// Checks what the settings form sent against the plugin's fields and saves it. A secret left empty keeps the value
/// saved before. Errors are by field, as `settings.{key}`.
pub async fn save_settings(
    plugin: &Arc<InstalledPlugin>,
    form: &HashMap<String, Option<String>>,
) -> laravel::Result<Result<(), InvalidInput>> {
    let mut row = Plugin::for_slug(&plugin.slug).await?;
    let saved = row.saved_settings();
    let mut errors = InvalidInput::new();
    let mut settings = Map::new();
    let mut secrets = Map::new();

    for field in &plugin.manifest.settings {
        let input = form.get(&field.key).map(|value| value.as_deref().unwrap_or_default());
        if field.secret
            && input.is_none_or(str::is_empty)
            && let Some(kept) = saved.get(&field.key)
        {
            secrets.insert(field.key.clone(), kept.clone());
            continue;
        }
        match field.read(input) {
            Ok(Some(value)) if field.secret => {
                secrets.insert(field.key.clone(), value);
            }
            Ok(Some(value)) => {
                settings.insert(field.key.clone(), value);
            }
            Ok(None) => {}
            Err(message) => {
                errors.add(format!("settings.{}", field.key), message);
            }
        }
    }
    if !errors.is_empty() {
        return Ok(Err(errors));
    }

    let changed: Vec<&str> = plugin
        .manifest
        .settings
        .iter()
        .filter(|field| saved.get(&field.key) != settings.get(&field.key).or(secrets.get(&field.key)))
        .map(|field| field.key.as_str())
        .collect();
    // Written as plain text, the column encrypts it...
    let secrets = (!secrets.is_empty()).then(|| Value::Object(secrets).to_string());
    update!(row {
        settings: Value::Object(settings),
        secrets: secrets,
    })
    .await?;

    if plugin.is_enabled() {
        plugin.update_settings(plugin.settings_from(&row));
        page_cache::flush().await?;
    }
    activity::record_changes("plugin.settings_updated", plugin.subject(&row), &changed).await?;

    Ok(Ok(()))
}

/// Checks what a plugin's page sent against the action's fields and has the plugin carry it out. The plugin may have
/// changed what it shows on the site, so the cached pages go; the log names the action, never its data. An action the
/// manifest calls `read_only` does neither. The inner error is the plugin's failure.
pub async fn run_page_action(
    plugin: &Arc<InstalledPlugin>,
    page: &AdminPage,
    action: &PageAction,
    user: &User,
    input: &Map<String, Value>,
) -> laravel::Result<Result<Outcome, String>> {
    let data = match fields::read_all(&action.fields, input) {
        Ok(data) => data,
        Err(errors) => return Ok(Ok(Outcome::Refused(errors.into_iter().collect()))),
    };

    let outcome = plugin.carry_out(page, action, user, data).await;
    if let Ok(Outcome::Done { .. }) = &outcome
        && !action.read_only
    {
        page_cache::flush().await?;
        let row = Plugin::for_slug(&plugin.slug).await?;
        activity::record(
            "plugin.action",
            Some(plugin.subject(&row)),
            json!({ "plugin": plugin.slug, "page": page.slug, "action": action.name }),
        )
        .await?;
    }

    Ok(outcome)
}
