use std::collections::HashMap;

use laravel::auth::Authenticated;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::actions::menus;
use crate::actions::pages::Tree;
use crate::models::{AppearancePolicy, Category, Menu, MenuItem, MenuItemKind, Page, Post, Status, Tag, User};
use crate::support::themes;

/// How many recent posts the editor offers to add; older ones are a search away in later versions...
const OFFERED_POSTS: u64 = 100;

#[laravel::input]
#[validate(authorize(AppearancePolicy::manage))]
pub struct StoreMenu {
    #[validate(required, max_length(100))]
    name: String,
}

#[laravel::input]
#[validate(authorize(AppearancePolicy::manage))]
pub struct UpdateMenu {
    #[validate(required, max_length(100))]
    name: String,
    location: Option<String>,
    /// The editor's items as JSON, in order with their depths...
    #[validate(required)]
    items: String,
}

/// A menu in the list, with the theme's name for its location...
#[derive(Serialize)]
struct Row {
    menu: Menu,
    location: Option<String>,
    items: u64,
}

/// An item as the editor holds it: flat, in order, with its depth...
#[derive(Serialize)]
struct EditorItem {
    kind: MenuItemKind,
    target_id: Option<u64>,
    url: Option<String>,
    label: String,
    depth: usize,
    /// The target's own title, shown when the label is empty...
    title: String,
    /// Why the site doesn't show the item, if it doesn't...
    note: Option<&'static str>,
}

/// Something the editor offers to add: a page, a post, a category or a tag...
#[derive(Serialize)]
struct Choice {
    id: u64,
    title: String,
    note: Option<&'static str>,
}

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    user.authorize(AppearancePolicy::manage, ()).await?;

    let names = location_names().await?;
    let menus: Vec<Row> = Menu::query()
        .with_count(Menu::items)
        .order_by(Menu::name)
        .order_by(Menu::id)
        .get()
        .await?
        .into_iter()
        .map(|menu| Row {
            location: menu.location.as_ref().and_then(|location| names.get(location).cloned()),
            items: menu.items.count(),
            menu,
        })
        .collect();

    Ok(view("admin.menus.index", data! { menus }))
}

pub async fn store(Valid(form): Valid<StoreMenu>) -> laravel::Result<Redirect> {
    let menu = create!(Menu { name: form.name.trim() }).await?;

    Ok(redirect!(edit, &menu).with("status", "Menu created. Add its items."))
}

pub async fn edit(Authenticated(user): Authenticated<User>, menu: Menu) -> laravel::Result<View> {
    user.authorize(AppearancePolicy::manage, ()).await?;

    let locations: Vec<(String, String)> = location_names().await?.into_iter().collect();
    let items = editor_items(&menu).await?;
    // The editor reads its items from a `data-` attribute, which holds text, so they go there as JSON...
    let items_json = serde_json::to_string(&items)?;
    let pages = page_choices().await?;
    let posts: Vec<Choice> = Post::query()
        .filter(Post::not_trashed())
        .order_by(Post::updated_at.desc())
        .limit(OFFERED_POSTS)
        .get()
        .await?
        .into_iter()
        .map(|post| Choice {
            note: status_note(post.status),
            id: post.id,
            title: post.title,
        })
        .collect();
    let categories: Vec<Choice> = Category::query()
        .order_by(Category::name)
        .get()
        .await?
        .into_iter()
        .map(|category| Choice {
            id: category.id,
            title: category.name,
            note: None,
        })
        .collect();
    let tags: Vec<Choice> = Tag::query()
        .order_by(Tag::name)
        .get()
        .await?
        .into_iter()
        .map(|tag| Choice {
            id: tag.id,
            title: tag.name,
            note: None,
        })
        .collect();
    let stray_location = menu
        .location
        .clone()
        .filter(|location| !locations.iter().any(|(slug, _)| slug == location));

    Ok(view(
        "admin.menus.edit",
        data! { menu, locations, stray_location, items, items_json, pages, posts, categories, tags },
    ))
}

pub async fn update(mut menu: Menu, Valid(form): Valid<UpdateMenu>) -> laravel::Result<Redirect> {
    let location = form.location.filter(|location| !location.is_empty());
    if let Some(location) = &location
        && !location_names().await?.contains_key(location)
        && menu.location.as_ref() != Some(location)
    {
        invalid!(location => "Choose one of the active theme's menu locations.");
    }

    let items = match menus::parse(&form.items) {
        Ok(items) => items,
        Err(error) => invalid!(items => error.to_string()),
    };
    if let Err(error) = menus::replace_items(&menu, &items).await? {
        invalid!(items => error.to_string());
    }

    update!(menu { name: form.name.trim() }).await?;
    menus::assign_location(&mut menu, location).await?;

    Ok(redirect!(edit, &menu).with("status", "Menu saved."))
}

pub async fn destroy(Authenticated(user): Authenticated<User>, menu: Menu) -> laravel::Result<Redirect> {
    user.authorize(AppearancePolicy::manage, ()).await?;

    menu.delete().await?;

    Ok(redirect!(index).with("status", "Menu deleted."))
}

/// The active theme's menu locations, by slug, with the names its `theme.toml` gives them...
async fn location_names() -> laravel::Result<HashMap<String, String>> {
    Ok(themes::active()
        .await?
        .map(|theme| {
            theme
                .manifest
                .menus
                .iter()
                .map(|menu| (menu.location.clone(), menu.name.clone()))
                .collect()
        })
        .unwrap_or_default())
}

/// The menu's items in order, depth first, with their targets' titles...
async fn editor_items(menu: &Menu) -> laravel::Result<Vec<EditorItem>> {
    let items = MenuItem::query().filter(MenuItem::menu_id.eq(menu.id)).get().await?;

    let ids = |kind: MenuItemKind| -> Vec<u64> {
        items
            .iter()
            .filter(|item| item.kind == kind)
            .filter_map(|item| item.target_id)
            .collect()
    };
    let mut titles: HashMap<(MenuItemKind, u64), (String, Option<&'static str>)> = HashMap::new();
    for page in Page::query()
        .filter(Page::id.is_in(ids(MenuItemKind::Page)))
        .get()
        .await?
    {
        let note = if page.is_trashed() {
            Some("In the trash")
        } else {
            status_note(page.status)
        };
        titles.insert((MenuItemKind::Page, page.id), (page.title, note));
    }
    for post in Post::query()
        .filter(Post::id.is_in(ids(MenuItemKind::Post)))
        .get()
        .await?
    {
        let note = if post.is_trashed() {
            Some("In the trash")
        } else {
            status_note(post.status)
        };
        titles.insert((MenuItemKind::Post, post.id), (post.title, note));
    }
    for category in Category::query()
        .filter(Category::id.is_in(ids(MenuItemKind::Category)))
        .get()
        .await?
    {
        titles.insert((MenuItemKind::Category, category.id), (category.name, None));
    }
    for tag in Tag::query().filter(Tag::id.is_in(ids(MenuItemKind::Tag))).get().await? {
        titles.insert((MenuItemKind::Tag, tag.id), (tag.name, None));
    }

    let mut ordered = Vec::with_capacity(items.len());
    let mut stack: Vec<(usize, &MenuItem)> = children(&items, None).into_iter().rev().map(|item| (0, item)).collect();
    while let Some((depth, item)) = stack.pop() {
        let (title, note) = match (item.kind, item.target_id) {
            (MenuItemKind::Custom, _) => (item.url.clone().unwrap_or_default(), None),
            (kind, Some(id)) => titles
                .get(&(kind, id))
                .cloned()
                .unwrap_or_else(|| ("Deleted".to_owned(), Some("Deleted"))),
            (_, None) => ("Deleted".to_owned(), Some("Deleted")),
        };
        ordered.push(EditorItem {
            kind: item.kind,
            target_id: item.target_id,
            url: item.url.clone(),
            label: item.label.clone(),
            depth,
            title,
            note,
        });
        stack.extend(
            children(&items, Some(item.id))
                .into_iter()
                .rev()
                .map(|child| (depth + 1, child)),
        );
    }

    Ok(ordered)
}

fn children(items: &[MenuItem], parent: Option<u64>) -> Vec<&MenuItem> {
    let mut children: Vec<&MenuItem> = items.iter().filter(|item| item.parent_id == parent).collect();
    children.sort_by_key(|item| (item.position, item.id));
    children
}

/// The pages outside the trash, nested pages indented under their parents...
async fn page_choices() -> laravel::Result<Vec<Choice>> {
    let tree = Tree::new(Page::query().filter(Page::not_trashed()).get().await?);

    Ok(tree
        .outline()
        .into_iter()
        .map(|(depth, page)| Choice {
            id: page.id,
            title: format!("{}{}", "— ".repeat(depth), page.title),
            note: status_note(page.status),
        })
        .collect())
}

/// Why a menu item to this post or page wouldn't show yet...
fn status_note(status: Status) -> Option<&'static str> {
    match status {
        Status::Published => None,
        Status::Scheduled => Some("Scheduled"),
        Status::Draft => Some("Draft"),
    }
}
