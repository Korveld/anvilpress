//! Menus as a theme shows them: the tree of each of the theme's menu locations, with every address worked out when
//! the page renders, so a menu follows renamed pages and posts. An item whose target the site doesn't show (a draft,
//! the trash, a page under an unpublished one, something deleted) is left out with the items under it.

use std::collections::{BTreeMap, HashMap};

use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::{blog, category_archives, tag_archives};
use crate::models::{Category, Menu, MenuItem, MenuItemKind, Page, Post, SiteSettings, Tag};
use crate::support::themes::Theme;

/// A link in a theme's menu. `current` marks the page being shown and the items above it; `is_page` only the item
/// that links to it, for `aria-current="page"`...
#[derive(Debug, Clone, Serialize)]
pub struct MenuLink {
    pub label: String,
    pub url: String,
    pub current: bool,
    pub is_page: bool,
    pub children: Vec<MenuLink>,
}

/// The menus in `theme`'s locations, keyed by location; a location without a menu is missing...
pub async fn for_theme(theme: &Theme, current_path: &str) -> laravel::Result<BTreeMap<String, Vec<MenuLink>>> {
    let locations: Vec<Option<String>> = theme
        .manifest
        .menus
        .iter()
        .map(|menu| Some(menu.location.clone()))
        .collect();
    if locations.is_empty() {
        return Ok(BTreeMap::new());
    }

    let menus = Menu::query()
        .filter(Menu::location.is_in(&locations))
        .with(Menu::items)
        .get()
        .await?;
    if menus.is_empty() {
        return Ok(BTreeMap::new());
    }

    let targets = Targets::load(menus.iter().flat_map(|menu| menu.items.iter())).await?;

    Ok(menus
        .iter()
        .filter_map(|menu| {
            let location = menu.location.clone()?;
            Some((location, tree(&menu.items, None, &targets, current_path)))
        })
        .collect())
}

fn tree(items: &[MenuItem], parent: Option<u64>, targets: &Targets, current_path: &str) -> Vec<MenuLink> {
    let mut siblings: Vec<&MenuItem> = items.iter().filter(|item| item.parent_id == parent).collect();
    siblings.sort_by_key(|item| (item.position, item.id));

    siblings
        .into_iter()
        .filter_map(|item| {
            let (title, path) = targets.resolve(item)?;
            let children = tree(items, Some(item.id), targets, current_path);
            let is_page = path_of(&path).is_some_and(|path| path == current_path);

            Some(MenuLink {
                label: if item.label.is_empty() {
                    title
                } else {
                    item.label.clone()
                },
                url: laravel::url::to(&path),
                current: is_page || children.iter().any(|child| child.current),
                is_page,
                children,
            })
        })
        .collect()
}

/// The path of an address on this site, without its query or fragment, to compare with the current page's...
fn path_of(url: &str) -> Option<&str> {
    let path = url.split(['?', '#']).next()?;
    (url.starts_with('/') && !path.is_empty()).then_some(path)
}

/// Everything the menus link to that the site shows: titles and paths, loaded once for all items...
#[derive(Default)]
struct Targets {
    pages: HashMap<u64, (String, String)>,
    posts: HashMap<u64, (String, String)>,
    categories: HashMap<u64, (String, String)>,
    tags: HashMap<u64, (String, String)>,
}

impl Targets {
    async fn load(items: impl Iterator<Item = &MenuItem>) -> laravel::Result<Self> {
        let mut ids: HashMap<MenuItemKind, Vec<u64>> = HashMap::new();
        for item in items {
            if let Some(id) = item.target_id {
                ids.entry(item.kind).or_default().push(id);
            }
        }
        let wanted = |kind| ids.get(&kind).cloned().unwrap_or_default();

        let mut targets = Self::default();

        if !wanted(MenuItemKind::Page).is_empty() {
            targets.pages = published_page_paths().await?;
        }

        let posts = wanted(MenuItemKind::Post);
        if !posts.is_empty() {
            for post in Post::query()
                .filter(Post::id.is_in(&posts) & Post::published())
                .get()
                .await?
            {
                targets
                    .posts
                    .insert(post.id, (post.title, path(route!(blog::show, &post.slug)?)));
            }
        }

        let categories = wanted(MenuItemKind::Category);
        if !categories.is_empty() {
            for category in Category::query().filter(Category::id.is_in(&categories)).get().await? {
                let url = route!(category_archives::show, &category.slug)?;
                targets.categories.insert(category.id, (category.name, path(url)));
            }
        }

        let tags = wanted(MenuItemKind::Tag);
        if !tags.is_empty() {
            for tag in Tag::query().filter(Tag::id.is_in(&tags)).get().await? {
                targets
                    .tags
                    .insert(tag.id, (tag.name, path(route!(tag_archives::show, &tag.slug)?)));
            }
        }

        Ok(targets)
    }

    /// The item's title and its address: a path on this site, or a custom link as written...
    fn resolve(&self, item: &MenuItem) -> Option<(String, String)> {
        let found = |map: &HashMap<u64, (String, String)>| item.target_id.and_then(|id| map.get(&id)).cloned();

        match item.kind {
            MenuItemKind::Page => found(&self.pages),
            MenuItemKind::Post => found(&self.posts),
            MenuItemKind::Category => found(&self.categories),
            MenuItemKind::Tag => found(&self.tags),
            MenuItemKind::Custom => item.url.clone().map(|url| (item.label.clone(), url)),
        }
    }
}

/// Every published page whose ancestors are published too, with its path; the home page's page is at `/`...
async fn published_page_paths() -> laravel::Result<HashMap<u64, (String, String)>> {
    let pages: HashMap<u64, Page> = Page::query()
        .filter(Page::published())
        .get()
        .await?
        .into_iter()
        .map(|page| (page.id, page))
        .collect();
    let front_page = SiteSettings::current().await?.front_page_id;

    let mut paths = HashMap::with_capacity(pages.len());
    for page in pages.values() {
        let mut slugs = vec![page.slug.as_str()];
        let mut next = page.parent_id;
        let mut reachable = true;
        while let Some(id) = next {
            // A missing parent isn't published; the length check stops at a loop of parents...
            let Some(parent) = pages.get(&id).filter(|_| slugs.len() <= pages.len()) else {
                reachable = false;
                break;
            };
            slugs.push(&parent.slug);
            next = parent.parent_id;
        }
        if !reachable {
            continue;
        }

        slugs.reverse();
        let path = if front_page == Some(page.id) {
            "/".to_owned()
        } else {
            format!("/{}", slugs.join("/"))
        };
        paths.insert(page.id, (page.title.clone(), path));
    }

    Ok(paths)
}

/// `route!` gives absolute addresses; menus keep paths, so they compare with the current page's...
fn path(url: String) -> String {
    let base = laravel::url::to("/");
    let base = base.trim_end_matches('/');

    match url.strip_prefix(base) {
        Some("") => "/".to_owned(),
        Some(path) if path.starts_with('/') => path.to_owned(),
        _ => url,
    }
}
