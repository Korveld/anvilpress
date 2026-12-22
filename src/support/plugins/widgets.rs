//! What plugins add to the admin's own screens: cards on the dashboard and columns in the lists of posts and pages.
//! Plugins answer with the components of their pages (`pages`), and one that fails costs its own card or column only.

use std::collections::HashMap;

use anvilpress_plugin_api::admin::{self, Role};
use anvilpress_plugin_api::{Entry, Kind};
use laravel::task;
use serde::Serialize;

use super::meta;
use super::pages::{self, CellPart, Part, person};
use crate::models::User;
use crate::support::hooks::catalog;

/// Plugins asked at once: a slow one keeps the screen waiting for itself, not for all of them in turn...
const AT_ONCE: usize = 8;

/// Rows in one call when they come with their posts or pages, which may be long; the list of pages has no pages...
const ENTRIES_AT_ONCE: usize = 20;

/// A plugin's card on the dashboard; without components, the plugin failed...
#[derive(Debug, Serialize)]
pub struct Card {
    plugin: String,
    title: String,
    components: Option<Vec<Part<'static>>>,
    /// Why it failed, for those who manage plugins...
    reason: Option<String>,
}

/// A plugin's column in a list...
#[derive(Debug, Serialize)]
pub struct Column {
    plugin: String,
    title: String,
    /// A cell for each row, in the list's order...
    cells: Vec<Option<CellPart>>,
    failed: bool,
}

/// The cards for someone with `user`'s role, each filled by its plugin...
pub async fn cards(user: &User) -> laravel::Result<Vec<Card>> {
    let role = Role::from(user.role);
    let mut declared = Vec::new();
    for plugin in meta::enabled().await? {
        for card in plugin.manifest.cards.iter().filter(|card| role >= card.role) {
            declared.push((plugin.clone(), card.clone()));
        }
    }

    task::map(declared, AT_ONCE, async |(plugin, card)| {
        let request = admin::CardRequest {
            card: card.name,
            user: person(user),
        };
        let filled = plugin
            .ask(admin::DASHBOARD_CARD, &request, |answer: admin::Card| {
                pages::card(&plugin, answer)
            })
            .await;
        let (components, reason) = match filled {
            Ok(components) => (Some(components), None),
            Err(error) => (None, user.is_admin().then_some(error)),
        };

        Ok::<_, laravel::Error>(Card {
            plugin: plugin.manifest.name.clone(),
            title: card.title,
            components,
            reason,
        })
    })
    .await
}

/// The columns for a list of the posts or pages with `ids`: one call for each column, however long the list, or one
/// for every [`ENTRIES_AT_ONCE`] rows of a column that gets the posts or pages themselves...
pub async fn columns(user: &User, kind: Kind, ids: &[u64]) -> laravel::Result<Vec<Column>> {
    let role = Role::from(user.role);
    let mut declared = Vec::new();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    for plugin in meta::enabled().await? {
        for column in &plugin.manifest.columns {
            if column.on.contains(&kind) && role >= column.role {
                declared.push((plugin.clone(), column.clone()));
            }
        }
    }

    task::map(declared, AT_ONCE, async |(plugin, column)| {
        let mut metas = plugin.metas(kind, ids).await?;
        let rows_at_once = if column.entries { ENTRIES_AT_ONCE } else { ids.len() };
        let mut filled = HashMap::new();
        let mut failed = false;

        for ids in ids.chunks(rows_at_once) {
            let mut entries = if column.entries {
                catalog::entries(kind, ids).await?
            } else {
                HashMap::new()
            };
            let request = admin::ColumnRequest {
                column: column.name.clone(),
                kind,
                user: person(user),
                rows: ids
                    .iter()
                    .map(|id| {
                        let meta = metas.remove(id).unwrap_or_default();
                        admin::ColumnRow {
                            id: *id,
                            entry: entries.remove(id).map(|entry| Entry {
                                meta: meta.clone(),
                                ..entry
                            }),
                            meta,
                        }
                    })
                    .collect(),
            };
            let answer = plugin
                .ask(admin::LIST_COLUMN, &request, |answer: admin::Column| {
                    pages::cells(&plugin, answer)
                })
                .await;
            match answer {
                Ok(cells) => filled.extend(cells),
                Err(_) => {
                    failed = true;
                    filled.clear();
                    break;
                }
            }
        }

        Ok::<_, laravel::Error>(Column {
            plugin: plugin.manifest.name.clone(),
            title: column.title,
            cells: ids.iter().map(|id| filled.remove(id)).collect(),
            failed,
        })
    })
    .await
}
