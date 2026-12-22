use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::view::View;
use serde::Serialize;

use crate::models::{Plugin, PluginPolicy, User};
use crate::support::plugins::{Plugins, Status};

/// A plugin as the plugins page shows it...
#[derive(Serialize)]
struct PluginCard {
    slug: String,
    name: String,
    version: String,
    description: String,
    author: String,
    license: String,
    homepage: Option<String>,
    api: u32,
    status: Status,
    /// What it may reach, in words, with the permission as the manifest names it...
    permissions: Vec<(String, String)>,
    /// Permissions it asks for that an admin hasn't confirmed...
    new_permissions: Vec<String>,
    /// It's given posts and pages before they're published, without a permission for it...
    hears_of_drafts: bool,
    hooks: Vec<String>,
    /// The titles of the blocks it adds to the editor...
    blocks: Vec<String>,
    shortcodes: Vec<String>,
    /// The titles of its pages in the admin...
    pages: Vec<String>,
    /// The titles of its panels in the editor, its dashboard cards and its list columns...
    panels: Vec<String>,
    cards: Vec<String>,
    columns: Vec<String>,
    has_settings: bool,
    last_error: Option<String>,
    failed_at: Option<Timestamp>,
}

/// The installed plugins, on first, and the folders that aren't usable plugins with the reason...
pub async fn index(Authenticated(user): Authenticated<User>, installed: Inject<Plugins>) -> laravel::Result<View> {
    user.authorize(PluginPolicy::manage, ()).await?;

    let rows: HashMap<String, Plugin> = Plugin::all()
        .await?
        .into_iter()
        .map(|row| (row.slug.clone(), row))
        .collect();

    let mut plugins: Vec<PluginCard> = installed
        .installed()
        .iter()
        .map(|plugin| {
            let row = rows.get(&plugin.slug);
            let manifest = &plugin.manifest;
            let asked = manifest.permissions.list();
            PluginCard {
                slug: plugin.slug.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
                description: manifest.description.clone(),
                author: manifest.author.clone(),
                license: manifest.license.clone(),
                homepage: manifest.homepage.clone(),
                api: manifest.api,
                status: plugin.status(row),
                new_permissions: match row {
                    Some(row) => asked
                        .iter()
                        .filter(|permission| !row.permissions.contains(permission))
                        .cloned()
                        .collect(),
                    None => Vec::new(),
                },
                permissions: asked
                    .iter()
                    .map(|permission| (permission.clone(), describe(permission)))
                    .collect(),
                hears_of_drafts: manifest.hears_of_drafts(),
                hooks: manifest.hooks.iter().map(|hook| hook.name.clone()).collect(),
                blocks: manifest.blocks.iter().map(|block| block.title.clone()).collect(),
                shortcodes: manifest
                    .shortcodes
                    .iter()
                    .map(|shortcode| shortcode.name.clone())
                    .collect(),
                pages: manifest.pages.iter().map(|page| page.title.clone()).collect(),
                panels: manifest.panels.iter().map(|panel| panel.title.clone()).collect(),
                cards: manifest.cards.iter().map(|card| card.title.clone()).collect(),
                columns: manifest.columns.iter().map(|column| column.title.clone()).collect(),
                has_settings: !manifest.settings.is_empty(),
                last_error: plugin
                    .last_error()
                    .or_else(|| row.and_then(|row| row.last_error.clone())),
                failed_at: row.and_then(|row| row.failed_at),
            }
        })
        .collect();
    plugins.sort_by_key(|plugin| (plugin.status != Status::On, plugin.name.to_lowercase()));
    let broken = installed.broken();

    Ok(view("admin.plugins.index", data! { plugins, broken }))
}

/// A permission as an admin reads it before confirming it...
fn describe(permission: &str) -> String {
    match permission.split_once(':') {
        Some(("content", "read")) => "Read published posts and pages".to_owned(),
        Some(("content", "drafts")) => {
            "Read the posts and pages in the lists its columns are in, drafts and the trash included".to_owned()
        }
        Some(("http", host)) => format!("Send requests to {host}"),
        Some(("admin", "ui")) => "Show pages with its own scripts in the admin, apart from the admin itself".to_owned(),
        Some(("site", "scripts")) => {
            "Run its scripts on the site's pages, with what whoever is looking may do there and in the admin".to_owned()
        }
        None if permission == "storage" => "Keep data of its own".to_owned(),
        _ => permission.to_owned(),
    }
}
