use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::pagination;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use serde::Serialize;
use serde_json::Value;

use crate::actions;
use crate::actions::pages::{PageFields, Tree};
use crate::http::handlers::api::{self, Author, Content, List, Publication, StatusFilter, Step};
use crate::models::{Page, PagePolicy, Status, User};
use crate::support::hooks::catalog::{Kind, Meta};
use crate::support::plugins::meta;

#[laravel::query]
pub struct PageFilters {
    #[default]
    status: StatusFilter,
    /// The pages right under this one...
    parent: Option<u64>,
    #[validate(max_length(100))]
    search: Option<String>,
    per_page: Option<u64>,
    /// Whether each comes with its content...
    #[default]
    content: bool,
}

#[laravel::input]
#[validate(authorize(PagePolicy::create))]
pub struct StorePage {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    slug: Option<String>,
    content: Option<Value>,
    /// What plugins' panels hold, by plugin and field...
    meta: Option<Value>,
    parent_id: Option<u64>,
    status: Option<Publication>,
    published_at: Option<Timestamp>,
}

/// Fields left out stay as they are...
#[laravel::input]
#[validate(authorize(PagePolicy::update, route))]
pub struct UpdatePage {
    #[validate(required, max_length(255))]
    title: Sometimes<String>,
    #[validate(max_length(255))]
    slug: Sometimes<Option<String>>,
    content: Sometimes<Option<Value>>,
    meta: Option<Value>,
    parent_id: Sometimes<Option<u64>>,
    status: Option<Publication>,
    published_at: Option<Timestamp>,
}

#[derive(Debug, Serialize)]
pub struct PageEntry {
    id: u64,
    status: Status,
    title: String,
    slug: String,
    /// Where it is among the pages: `/company/team`, or `/` for the one the home page shows...
    path: String,
    /// Its address while the site shows it, which takes published pages above it...
    url: Option<String>,
    parent_id: Option<u64>,
    author: Option<Author>,
    published_at: Option<Timestamp>,
    created_at: Timestamp,
    updated_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Content>,
    /// What plugins' panels hold, for those who may edit the page...
    #[serde(skip_serializing_if = "Option::is_none")]
    meta: Option<Meta>,
}

/// A page with its path, and whether the site shows it...
struct Placed {
    page: Page,
    path: String,
    shown: bool,
}

/// Lists pages by path, the published ones unless the filters say otherwise...
pub async fn index(
    user: Option<Authenticated<User>>,
    Query(filters): Query<PageFilters>,
) -> laravel::Result<Json<List<PageEntry>>> {
    let user = user.map(|Authenticated(user)| user);
    let status = filters.status.status();
    let search = filters.search.as_deref().map(str::to_lowercase);

    let mut pages: Vec<Placed> = visible_to(user.as_ref())
        .await?
        .into_iter()
        .filter(|placed| status.is_none_or(|status| placed.page.status == status))
        .filter(|placed| filters.parent.is_none_or(|id| placed.page.parent_id == Some(id)))
        .filter(|placed| {
            search
                .as_deref()
                .is_none_or(|search| placed.page.title.to_lowercase().contains(search))
        })
        .collect();
    pages.sort_by(|a, b| a.path.cmp(&b.path).then(a.page.id.cmp(&b.page.id)));

    let per_page = api::per_page(filters.per_page, filters.content);
    let page = pagination::current_page().max(1);
    let total = pages.len() as u64;
    let skipped = usize::try_from((page - 1).saturating_mul(per_page)).unwrap_or(usize::MAX);
    let mut data = Vec::new();
    for placed in pages.into_iter().skip(skipped).take(per_page as usize) {
        data.push(entry(placed, user.as_ref(), filters.content).await?);
    }

    Ok(Json(List {
        data,
        page,
        per_page,
        total,
        last_page: total.div_ceil(per_page).max(1),
    }))
}

pub async fn show(Params(id): Params<u64>, user: Option<Authenticated<User>>) -> laravel::Result<Json<PageEntry>> {
    found(|placed| placed.page.id == id, user).await
}

pub mod by_path {
    use super::*;

    pub async fn show(
        Params(path): Params<String>,
        user: Option<Authenticated<User>>,
    ) -> laravel::Result<Json<PageEntry>> {
        let path = format!("/{}", path.trim_matches('/'));

        found(|placed| placed.path == path, user).await
    }
}

/// A page the user may not see isn't found, so its number tells them nothing...
async fn found(
    wanted: impl Fn(&Placed) -> bool,
    user: Option<Authenticated<User>>,
) -> laravel::Result<Json<PageEntry>> {
    let user = user.map(|Authenticated(user)| user);
    let Some(placed) = visible_to(user.as_ref()).await?.into_iter().find(wanted) else {
        laravel::abort!(404);
    };

    Ok(Json(entry(placed, user.as_ref(), true).await?))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StorePage>,
) -> laravel::Result<Created<PageEntry>> {
    let step = api::step(Status::Draft, form.status, form.published_at)?;
    let fields = PageFields {
        title: form.title,
        slug: form.slug,
        content: form.content,
        meta: form.meta,
        parent_id: form.parent_id,
    };

    let page = db::transaction(async |_| {
        let page = actions::pages::create(&user, fields).await?;
        take(step, page).await
    })
    .await?;

    let Json(entry) = found(|placed| placed.page.id == page.id, Some(Authenticated(user))).await?;
    Ok(Created(entry))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(form): Valid<UpdatePage>,
) -> laravel::Result<Json<PageEntry>> {
    not_trashed(&page)?;

    let step = api::step(page.status, form.status, form.published_at)?;
    let fields = PageFields {
        title: form.title.present().cloned().unwrap_or_else(|| page.title.clone()),
        slug: form.slug.present().cloned().unwrap_or_else(|| Some(page.slug.clone())),
        content: match form.content.present().cloned() {
            Some(content) => content,
            None => Some(serde_json::to_value(&page.content)?),
        },
        meta: form.meta,
        parent_id: form.parent_id.present().cloned().unwrap_or(page.parent_id),
    };

    let page = db::transaction(async |_| {
        let page = actions::pages::save(&user, page, fields).await?;
        take(step, page).await
    })
    .await?;

    found(|placed| placed.page.id == page.id, Some(Authenticated(user))).await
}

/// Moves the page to the trash, where the admin restores it or deletes it for good; its subpages go first...
pub async fn destroy(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<NoContent> {
    user.authorize(PagePolicy::delete, &page).await?;
    not_trashed(&page)?;

    if actions::pages::has_live_children(&page).await? {
        laravel::abort!(409, "Move or trash this page's subpages first.");
    }

    actions::pages::trash(page).await?;

    Ok(NoContent)
}

/// The API knows no trash: what's in it isn't there...
fn not_trashed(page: &Page) -> laravel::Result<()> {
    if page.is_trashed() {
        laravel::abort!(404);
    }

    Ok(())
}

async fn take(step: Step, page: Page) -> laravel::Result<Page> {
    match step {
        Step::Stay => Ok(page),
        Step::Unpublish => actions::pages::unpublish(page).await,
        Step::Publish(at) => actions::pages::publish(page, at).await,
    }
}

/// The pages the site shows, or everything outside the trash for those who manage content...
async fn visible_to(user: Option<&User>) -> laravel::Result<Vec<Placed>> {
    let mut shown = Page::published_paths().await?;
    if !user.is_some_and(User::manages_content) {
        return Ok(shown
            .into_values()
            .map(|(page, path)| Placed {
                page,
                path,
                shown: true,
            })
            .collect());
    }

    let pages = Page::query().filter(Page::not_trashed()).get().await?;
    let tree = Tree::new(pages.clone());

    Ok(pages
        .into_iter()
        .map(|page| match shown.remove(&page.id) {
            Some((_, path)) => Placed {
                page,
                path,
                shown: true,
            },
            None => Placed {
                path: tree.path(&page),
                page,
                shown: false,
            },
        })
        .collect())
}

async fn entry(placed: Placed, user: Option<&User>, content: bool) -> laravel::Result<PageEntry> {
    let Placed { page, path, shown } = placed;

    Ok(PageEntry {
        id: page.id,
        status: page.status,
        url: shown.then(|| laravel::url::to(&path)),
        path,
        parent_id: page.parent_id,
        author: api::authors(&[page.author_id]).await?.remove(&page.author_id),
        published_at: page.published_at,
        created_at: page.created_at,
        updated_at: page.updated_at,
        content: if content {
            Some(Content::of(&page.content, Kind::Page, page.id).await?)
        } else {
            None
        },
        meta: match user {
            Some(user) if user.manages_content() => {
                meta::shown_to(user, Kind::Page, &[page.id]).await?.remove(&page.id)
            }
            _ => None,
        },
        title: page.title,
        slug: page.slug,
    })
}
