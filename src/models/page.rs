use std::collections::{HashMap, HashSet};

use laravel::auth::policy;
use laravel::db::Condition;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, ToSpan};

use crate::models::post::shorten;
use crate::models::{SiteSettings, Status, User};
use crate::support::blocks::{self, Document};

#[model]
pub struct Page {
    pub id: u64,
    pub parent_id: Option<u64>,
    pub author_id: u64,
    pub title: String,
    pub slug: String,
    #[default]
    pub content: Document,
    #[default]
    pub status: Status,
    pub published_at: Option<Timestamp>,
    /// Set while the page is in the trash...
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub parent: BelongsTo<Option<Page>>,
    #[has_many(foreign_key = "parent_id")]
    pub children: HasMany<Page>,
    #[belongs_to]
    pub author: BelongsTo<User>,
}

/// First path segments the site's own routes use, now or in later stages, so a root page can't take them...
pub const RESERVED_SLUGS: &[&str] = &[
    "admin",
    "api",
    "author",
    "blog",
    "broadcasting",
    "build",
    "category",
    "feed",
    "login",
    "logout",
    "media",
    "media-sizes",
    "plugin-ui",
    "plugins",
    "register",
    "search",
    "storage",
    "tag",
    "themes",
    "up",
];

impl Page {
    pub fn published() -> Condition {
        Page::status.eq(Status::Published) & Page::published_at.le(laravel::now()) & Page::not_trashed()
    }

    pub fn not_trashed() -> Condition {
        Page::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        Page::deleted_at.is_not_null()
    }

    pub fn is_trashed(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// The page's address: its ancestors' slugs from the root, then its own, as `/company/team`...
    pub async fn path(&self) -> laravel::Result<String> {
        let mut slugs = vec![self.slug.clone()];
        let mut seen = HashSet::from([self.id]);
        let mut next = self.parent_id;

        while let Some(id) = next.filter(|id| seen.insert(*id)) {
            let Some(parent) = Page::find(id).await? else {
                break;
            };
            next = parent.parent_id;
            slugs.push(parent.slug);
        }

        slugs.reverse();

        Ok(format!("/{}", slugs.join("/")))
    }

    /// Every page the site shows, by id, with its path: published, under published pages only. The page the home
    /// page shows is at `/`...
    pub async fn published_paths() -> laravel::Result<HashMap<u64, (Page, String)>> {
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
            paths.insert(page.id, (page.clone(), path));
        }

        Ok(paths)
    }

    /// The start of the content as plain text, for the meta description...
    pub fn summary(&self) -> String {
        shorten(blocks::to_plain_text(&self.content))
    }
}

pub struct PagePolicy;

#[policy]
impl PagePolicy {
    pub fn view_any(user: &User) -> bool {
        user.manages_content()
    }

    pub fn view(user: &User, _page: &Page) -> bool {
        user.manages_content()
    }

    pub fn create(user: &User) -> bool {
        user.manages_content()
    }

    pub fn update(user: &User, _page: &Page) -> bool {
        user.manages_content()
    }

    pub fn publish(user: &User, _page: &Page) -> bool {
        user.manages_content()
    }

    pub fn delete(user: &User, _page: &Page) -> bool {
        user.manages_content()
    }
}

#[factory(Page)]
pub struct PageFactory;

impl PageFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Page> {
        create!(Page {
            author: User::factory(),
            title: fake.words(2),
            slug: fake.unique().slug(),
            content: blocks::from_markdown(&fake.paragraphs(3)),
        })
    }

    pub fn published(self) -> Self {
        self.state(|page, fake| page.status(Status::Published).published_at(fake.past(30.days())))
    }
}
