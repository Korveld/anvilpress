use laravel::db;
use laravel::model::{create, update};
use serde::Deserialize;

use crate::models::{Category, MAX_MENU_DEPTH, Menu, MenuItem, MenuItemKind, Page, Post, Tag};
use crate::support::activity::{self, Subject};
use crate::support::page_cache;

/// The most items a menu holds, so one form can't fill the table...
pub const MAX_MENU_ITEMS: usize = 200;

pub const MAX_LABEL_LENGTH: usize = 100;

pub const MAX_URL_LENGTH: usize = 2000;

/// An item as the menu editor sends it: the items in order, each with its depth, as WordPress sends them...
#[derive(Debug, Clone, Deserialize)]
pub struct ItemInput {
    pub kind: MenuItemKind,
    pub target_id: Option<u64>,
    pub url: Option<String>,
    #[serde(default)]
    pub label: String,
    pub depth: usize,
}

/// Why a menu's items can't be saved, as the editor shows it...
#[derive(Debug, thiserror::Error)]
pub enum InvalidItems {
    #[error("The menu's items couldn't be read. Reload the page and try again.")]
    Unreadable,
    #[error("A menu holds up to {MAX_MENU_ITEMS} items.")]
    TooMany,
    #[error("Items nest up to {MAX_MENU_DEPTH} levels, each under the item before it.")]
    Nesting,
    #[error("Labels are up to {MAX_LABEL_LENGTH} characters long.")]
    LongLabel,
    #[error("A custom link needs a label.")]
    MissingLabel,
    #[error(
        "“{0}” isn't a link a menu can hold: use http://, https://, mailto: or an address on this site that starts with /."
    )]
    UnsafeUrl(String),
    #[error("An item points at something that no longer exists. Remove it and save again.")]
    MissingTarget,
}

/// Reads the editor's JSON and checks the items' nesting, labels and links; targets are checked when saving...
pub fn parse(json: &str) -> Result<Vec<ItemInput>, InvalidItems> {
    let mut items: Vec<ItemInput> = serde_json::from_str(json).map_err(|_| InvalidItems::Unreadable)?;

    if items.len() > MAX_MENU_ITEMS {
        return Err(InvalidItems::TooMany);
    }

    let mut previous_depth: Option<usize> = None;
    for item in &mut items {
        let allowed = previous_depth.map_or(0, |depth| depth + 1);
        if item.depth > allowed || item.depth >= MAX_MENU_DEPTH {
            return Err(InvalidItems::Nesting);
        }
        previous_depth = Some(item.depth);

        item.label = item.label.trim().to_owned();
        if item.label.chars().count() > MAX_LABEL_LENGTH {
            return Err(InvalidItems::LongLabel);
        }

        if item.kind == MenuItemKind::Custom {
            let url = item.url.as_deref().unwrap_or_default().trim().to_owned();
            if !is_safe_url(&url) {
                return Err(InvalidItems::UnsafeUrl(url));
            }
            if item.label.is_empty() {
                return Err(InvalidItems::MissingLabel);
            }
            item.url = Some(url);
            item.target_id = None;
        } else {
            item.url = None;
        }
    }

    Ok(items)
}

/// Whether a custom link may go in a menu: web and mail addresses, and addresses on this site. Anything else, such as
/// `javascript:`, could run code when clicked...
pub fn is_safe_url(url: &str) -> bool {
    if url.is_empty() || url.len() > MAX_URL_LENGTH || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }

    let lower = url.to_ascii_lowercase();
    match ["https://", "http://", "mailto:"]
        .iter()
        .find_map(|scheme| lower.strip_prefix(scheme))
    {
        Some(rest) => !rest.is_empty(),
        None => (url.starts_with('/') && !url.starts_with("//")) || url.starts_with('#'),
    }
}

/// Replaces the menu's items with `items`, all or nothing...
pub async fn replace_items(menu: &Menu, items: &[ItemInput]) -> laravel::Result<Result<(), InvalidItems>> {
    for item in items {
        if !target_exists(item).await? {
            return Ok(Err(InvalidItems::MissingTarget));
        }
    }

    db::transaction(async |_| {
        MenuItem::query().filter(MenuItem::menu_id.eq(menu.id)).delete().await?;

        // The last item saved at each depth is the parent of the next deeper item...
        let mut parents: Vec<u64> = Vec::with_capacity(MAX_MENU_DEPTH);
        let mut positions: Vec<i32> = vec![0; MAX_MENU_DEPTH];
        for item in items {
            parents.truncate(item.depth);
            positions.truncate(item.depth + 1);
            positions.resize(item.depth + 1, 0);
            let position = positions[item.depth];
            positions[item.depth] += 1;

            let saved = create!(MenuItem {
                menu_id: menu.id,
                parent_id: parents.last().copied(),
                position: position,
                kind: item.kind,
                target_id: item.target_id,
                url: item.url.as_deref(),
                label: &item.label,
            })
            .await?;
            parents.push(saved.id);
        }

        laravel::Result::Ok(())
    })
    .await?;

    // Deleting the old items is a bulk delete, which dispatches no model events...
    activity::record_changes("menu.updated", Subject::from(menu), &["items"]).await?;
    page_cache::flush().await?;

    Ok(Ok(()))
}

/// Shows the menu in `location`, taking the location from the menu that had it...
pub async fn assign_location(menu: &mut Menu, location: Option<String>) -> laravel::Result<()> {
    db::transaction(async |_| {
        if let Some(location) = &location {
            let holders = Menu::query()
                .filter(Menu::location.eq(location.as_str()) & Menu::id.ne(menu.id))
                .get()
                .await?;
            for mut holder in holders {
                update!(holder {
                    location: None::<String>
                })
                .await?;
            }
        }

        update!(menu {
            location: location.clone()
        })
        .await?;

        laravel::Result::Ok(())
    })
    .await
}

async fn target_exists(item: &ItemInput) -> laravel::Result<bool> {
    let Some(id) = item.target_id else {
        return Ok(item.kind == MenuItemKind::Custom);
    };

    match item.kind {
        MenuItemKind::Page => Page::query().filter(Page::id.eq(id)).exists().await,
        MenuItemKind::Post => Post::query().filter(Post::id.eq(id)).exists().await,
        MenuItemKind::Category => Category::query().filter(Category::id.eq(id)).exists().await,
        MenuItemKind::Tag => Tag::query().filter(Tag::id.eq(id)).exists().await,
        MenuItemKind::Custom => Ok(true),
    }
}
