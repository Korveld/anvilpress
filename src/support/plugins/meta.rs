//! Metadata: what plugins' panels in the editor (`[[panel]]`) hold for a post or a page, kept in `post_meta` by
//! plugin and field. A plugin gets its own values and no others': in hooks' contexts and payloads, in its blocks,
//! shortcodes and list columns, and from `content_get`. Values of a plugin that's off, or of fields its manifest no
//! longer declares, stay in the table and are shown to nobody.

use std::collections::HashMap;

use anvilpress_plugin_api::admin::Role;
use anvilpress_plugin_api::{Kind, Meta, Rendering};
use laravel::validation::InvalidInput;
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::fields::{self, Field};
use super::manifest::Panel;
use super::runtime::Identity;
use super::{InstalledPlugin, Plugins};
use crate::models::{PostMeta, User};

/// A panel as the editor shows it...
#[derive(Debug, Serialize)]
pub struct EditorPanel {
    plugin: String,
    plugin_name: String,
    name: String,
    title: String,
    description: String,
    fields: Vec<Field>,
    values: Meta,
}

/// What the editor sent for the panels, checked...
#[derive(Debug, Default)]
pub struct Checked {
    pub changes: Vec<Change>,
    /// What each plugin's panels will hold once it's saved, by plugin...
    pub saved: Meta,
}

#[derive(Debug)]
pub struct Change {
    pub plugin: String,
    pub key: String,
    /// None to forget the value...
    pub value: Option<Value>,
}

impl Identity {
    fn meta_fields(&self, kind: Kind) -> Vec<Field> {
        self.panels
            .iter()
            .filter(|panel| panel.on.contains(&kind))
            .flat_map(|panel| panel.fields.iter().cloned())
            .collect()
    }

    /// The plugin's metadata of the posts or pages with `ids`, defaults filled in...
    pub async fn metas(&self, kind: Kind, ids: &[u64]) -> laravel::Result<HashMap<u64, Meta>> {
        let fields = self.meta_fields(kind);
        if fields.is_empty() || ids.is_empty() {
            return Ok(HashMap::new());
        }
        let mut stored = stored(&self.slug, kind, ids).await?;

        Ok(ids
            .iter()
            .map(|id| {
                let values = stored.remove(id).unwrap_or_default();
                (*id, fields::effective(&fields, &values))
            })
            .collect())
    }

    pub async fn meta(&self, kind: Kind, id: u64) -> laravel::Result<Meta> {
        Ok(self.metas(kind, &[id]).await?.remove(&id).unwrap_or_default())
    }
}

async fn stored(plugin: &str, kind: Kind, ids: &[u64]) -> laravel::Result<HashMap<u64, Meta>> {
    let rows = PostMeta::query()
        .filter(PostMeta::plugin.eq(plugin))
        .filter(match kind {
            Kind::Post => PostMeta::post_id.is_in(ids),
            Kind::Page => PostMeta::page_id.is_in(ids),
        })
        .get()
        .await?;

    let mut stored: HashMap<u64, Meta> = HashMap::new();
    for row in rows {
        if let Some(id) = row.post_id.or(row.page_id) {
            stored.entry(id).or_default().insert(row.key, row.value);
        }
    }

    Ok(stored)
}

impl InstalledPlugin {
    pub async fn metas(&self, kind: Kind, ids: &[u64]) -> laravel::Result<HashMap<u64, Meta>> {
        self.identity.metas(kind, ids).await
    }

    /// Where content is going, with the plugin's metadata of the post or page it belongs to...
    pub(super) async fn rendering(&self, rendering: &Rendering) -> laravel::Result<Rendering> {
        Ok(Rendering {
            meta: match (rendering.kind, rendering.id) {
                (Some(kind), Some(id)) => self.identity.meta(kind, id).await?,
                _ => Meta::new(),
            },
            ..rendering.clone()
        })
    }

    /// Puts the plugin's metadata into a hook's input: the context of a filter, the payload of an action...
    pub(super) async fn give_meta(&self, hook: &str, input: &mut Value) -> laravel::Result<()> {
        let part = if input.get("payload").is_some() {
            "payload"
        } else {
            "context"
        };
        let Some(about) = input.get_mut(part).and_then(Value::as_object_mut) else {
            return Ok(());
        };

        let meta = match hook {
            // `Checked::saved`: every plugin's values, of which this one gets its own...
            "post.saving" | "page.saving" => about
                .get_mut("meta")
                .and_then(|meta| meta.get_mut(&self.slug))
                .map(Value::take),
            _ => {
                let kind = match hook {
                    "post.excerpt" => Some(Kind::Post),
                    "head" => match about.get("template").and_then(Value::as_str) {
                        Some("single") => Some(Kind::Post),
                        Some("page" | "front-page") => Some(Kind::Page),
                        _ => None,
                    },
                    _ => about
                        .get("kind")
                        .and_then(|kind| serde_json::from_value(kind.clone()).ok()),
                };
                match (kind, about.get("id").and_then(Value::as_u64)) {
                    (Some(kind), Some(id)) => Some(Value::Object(self.identity.meta(kind, id).await?)),
                    _ => None,
                }
            }
        };
        if about.contains_key("meta") {
            about.insert("meta".to_owned(), meta.unwrap_or_else(|| json!({})));
        }

        Ok(())
    }
}

/// The plugins that are on, by name, as the editor, the dashboard and the lists show what they add...
pub(super) async fn enabled() -> laravel::Result<Vec<std::sync::Arc<InstalledPlugin>>> {
    let mut enabled: Vec<_> = laravel::resolve::<Plugins>()
        .await?
        .installed()
        .into_iter()
        .filter(|plugin| plugin.is_enabled())
        .collect();
    enabled.sort_by_key(|plugin| plugin.manifest.name.to_lowercase());

    Ok(enabled)
}

/// The panels `user` gets beside a post or a page, with what they hold (their defaults, for a new one)...
pub async fn panels(user: &User, kind: Kind, id: Option<u64>) -> laravel::Result<Vec<EditorPanel>> {
    let role = Role::from(user.role);
    let mut panels = Vec::new();

    for plugin in enabled().await? {
        let shown: Vec<&Panel> = plugin
            .manifest
            .panels
            .iter()
            .filter(|panel| panel.on.contains(&kind) && role >= panel.role)
            .collect();
        if shown.is_empty() {
            continue;
        }
        let stored = match id {
            Some(id) => stored(&plugin.slug, kind, &[id]).await?.remove(&id).unwrap_or_default(),
            None => Meta::new(),
        };
        panels.extend(shown.into_iter().map(|panel| EditorPanel {
            plugin: plugin.slug.clone(),
            plugin_name: plugin.manifest.name.clone(),
            name: panel.name.clone(),
            title: panel.title.clone(),
            description: panel.description.clone(),
            values: fields::effective(&panel.fields, &stored),
            fields: panel.fields.clone(),
        }));
    }

    Ok(panels)
}

/// What the panels `user` gets hold for the posts or pages with `ids`, by plugin and field, for the API...
pub async fn shown_to(user: &User, kind: Kind, ids: &[u64]) -> laravel::Result<HashMap<u64, Meta>> {
    let role = Role::from(user.role);
    let mut shown: HashMap<u64, Meta> = ids.iter().map(|id| (*id, Meta::new())).collect();

    for plugin in enabled().await? {
        let fields: Vec<Field> = plugin
            .manifest
            .panels
            .iter()
            .filter(|panel| panel.on.contains(&kind) && role >= panel.role)
            .flat_map(|panel| panel.fields.iter().cloned())
            .collect();
        if fields.is_empty() || ids.is_empty() {
            continue;
        }
        let mut stored = stored(&plugin.slug, kind, ids).await?;
        for (id, meta) in &mut shown {
            let values = fields::effective(&fields, &stored.remove(id).unwrap_or_default());
            meta.insert(plugin.slug.clone(), Value::Object(values));
        }
    }

    Ok(shown)
}

/// Checks what the editor sent for the panels, `{plugin: {key: value}}`, against the fields they declare; a wrong
/// value fails `meta.{plugin}.{key}`. What isn't in a panel `user` gets is left as it is, and so is a field that
/// wasn't sent, as when its plugin was turned on after the editor was opened.
pub async fn check(user: &User, kind: Kind, id: Option<u64>, input: Option<Value>) -> laravel::Result<Checked> {
    let role = Role::from(user.role);
    let mut checked = Checked::default();
    let mut invalid = InvalidInput::new();
    let mut refused = false;

    for plugin in enabled().await? {
        let fields = plugin.identity.meta_fields(kind);
        if fields.is_empty() {
            continue;
        }
        let mut values = match id {
            Some(id) => stored(&plugin.slug, kind, &[id]).await?.remove(&id).unwrap_or_default(),
            None => Map::new(),
        };

        if let Some(sent) = input.as_ref().and_then(|input| input.get(&plugin.slug)?.as_object()) {
            let shown = plugin
                .manifest
                .panels
                .iter()
                .filter(|panel| panel.on.contains(&kind) && role >= panel.role)
                .flat_map(|panel| &panel.fields);
            for field in shown {
                if !sent.contains_key(&field.key) && values.contains_key(&field.key) {
                    continue;
                }
                match field.accept(sent.get(&field.key)) {
                    Ok(value) if value.as_ref() == values.get(&field.key) => {}
                    Ok(value) => {
                        match &value {
                            Some(value) => values.insert(field.key.clone(), value.clone()),
                            None => values.remove(&field.key),
                        };
                        checked.changes.push(Change {
                            plugin: plugin.slug.clone(),
                            key: field.key.clone(),
                            value,
                        });
                    }
                    Err(message) => {
                        refused = true;
                        invalid.add(format!("meta.{}.{}", plugin.slug, field.key), message);
                    }
                }
            }
        }

        checked
            .saved
            .insert(plugin.slug.clone(), Value::Object(fields::effective(&fields, &values)));
    }

    if refused { Err(invalid.into()) } else { Ok(checked) }
}
