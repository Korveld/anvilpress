use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// A list of links an admin arranges; `location` is the place in the active theme that shows it, from its
/// `theme.toml`. A location shows one menu at most...
#[model]
pub struct Menu {
    pub id: u64,
    pub name: String,
    pub location: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub items: HasMany<MenuItem>,
}

/// One link of a menu, under its `parent` and ordered by `position` among its siblings. Pages, posts, categories and
/// tags are linked by `target_id`, so the address follows them; a custom link keeps its own `url`...
#[model]
pub struct MenuItem {
    pub id: u64,
    pub menu_id: u64,
    pub parent_id: Option<u64>,
    #[default]
    pub position: i32,
    pub kind: MenuItemKind,
    pub target_id: Option<u64>,
    pub url: Option<String>,
    /// Shown instead of the target's title when not empty; a custom link always has one...
    #[default]
    pub label: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub menu: BelongsTo<Menu>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MenuItemKind {
    Page,
    Post,
    Category,
    Tag,
    Custom,
}

/// Menus nest three levels deep: an item, its children and their children...
pub const MAX_MENU_DEPTH: usize = 3;

#[factory(Menu)]
pub struct MenuFactory;

impl MenuFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Menu> {
        create!(Menu { name: fake.words(2) })
    }
}
