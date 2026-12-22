use laravel::auth::Authenticated;
use laravel::db;
use laravel::inertia::{self, Page as InertiaPage, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use laravel::view::View;
use serde::Serialize;

use crate::actions;
use crate::actions::pages::Tree;
use crate::http::handlers::admin::editor::{self, EditorUrls};
use crate::http::handlers::admin::{
    block_conversions, media_library, previews, published_pages, restored_pages, trashed_pages,
};
use crate::models::{Page, PagePolicy, SiteSettings, Status, User};
use crate::support::blocks::Document;
use crate::support::hooks::{
    self,
    catalog::{self, Kind, Meta, PageDraft, PageSaving, Saving},
};
use crate::support::plugins::{meta, widgets};

#[laravel::query]
#[derive(Serialize)]
pub struct PageFilters {
    status: Option<Status>,
    #[validate(max_length(100))]
    search: Option<String>,
    #[default]
    trashed: bool,
}

#[laravel::input]
#[validate(authorize(PagePolicy::create))]
pub struct StorePage {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    slug: Option<String>,
    content: Option<serde_json::Value>,
    /// What plugins' panels hold, by plugin and field (`plugins::meta`)...
    meta: Option<serde_json::Value>,
    parent_id: Option<u64>,
}

#[laravel::input]
#[validate(authorize(PagePolicy::update, route))]
pub struct UpdatePage {
    #[validate(required, max_length(255))]
    title: String,
    #[validate(max_length(255))]
    slug: Option<String>,
    content: Option<serde_json::Value>,
    /// What plugins' panels hold, by plugin and field (`plugins::meta`)...
    meta: Option<serde_json::Value>,
    parent_id: Option<u64>,
}

/// One line of the pages list: the page, how deep it sits under the pages shown, and its address...
#[derive(Serialize)]
struct Row {
    page: Page,
    depth: usize,
    path: String,
}

/// Lists pages as a tree, or the trash with `?trashed=true`; filters keep the tree of the pages that match...
pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    user.authorize(PagePolicy::view_any, ()).await?;

    let filters: PageFilters = request.query().await?;
    let search = filters.search.as_deref().map(str::to_lowercase);

    let pages = Page::query().with(Page::author).get().await?;
    let trash_count = pages.iter().filter(|page| page.is_trashed()).count();

    let matching: Vec<Page> = pages
        .iter()
        .filter(|page| page.is_trashed() == filters.trashed)
        .filter(|page| filters.status.is_none_or(|status| page.status == status))
        .filter(|page| {
            search
                .as_deref()
                .is_none_or(|search| page.title.to_lowercase().contains(search))
        })
        .cloned()
        .collect();

    let everything = Tree::new(pages);
    let rows: Vec<Row> = Tree::new(matching)
        .outline()
        .into_iter()
        .map(|(depth, page)| Row {
            path: everything.path(page),
            page: page.clone(),
            depth,
        })
        .collect();

    let partial = request.header("hx-target") == Some("results");

    let ids: Vec<u64> = rows.iter().map(|row| row.page.id).collect();
    let columns = widgets::columns(&user, Kind::Page, &ids).await?;
    let trash_days = actions::posts::TRASH_DAYS;

    Ok(view(
        "admin.pages.index",
        data! { rows, filters, trash_count, trash_days, columns },
    )
    .fragment_if(partial, "results"))
}

pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<InertiaPage> {
    user.authorize(PagePolicy::create, ()).await?;

    editor(&user, None).await
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StorePage>,
) -> laravel::Result<Redirect> {
    let parent_id = parent_for(form.parent_id, None).await?;
    let meta = meta::check(&user, Kind::Page, None, form.meta).await?;
    let (draft, content) = drafted(
        &form.title,
        form.slug,
        form.content,
        None,
        user.id,
        parent_id,
        meta.saved,
    )
    .await?;
    let slug = slug_for(draft.slug.as_deref(), &draft.title, parent_id, None).await?;

    let page = db::transaction(async |_| {
        let page = create!(Page {
            author: &user,
            parent_id: parent_id,
            title: &draft.title,
            slug: &slug,
            content: &content,
        })
        .await?;
        actions::post_meta::store(Kind::Page, page.id, &meta.changes).await?;

        Ok(page)
    })
    .await?;

    Ok(redirect!(edit, &page).with("status", "Draft saved."))
}

pub async fn edit(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<InertiaPage> {
    user.authorize(PagePolicy::update, &page).await?;

    editor(&user, Some(page)).await
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut page: Page,
    Valid(form): Valid<UpdatePage>,
) -> laravel::Result<Redirect> {
    if page.is_trashed() {
        return Ok(redirect!(edit, &page).with("error", "Restore the page before editing it."));
    }

    let parent_id = parent_for(form.parent_id, Some(page.id)).await?;
    let meta = meta::check(&user, Kind::Page, Some(page.id), form.meta).await?;
    let (draft, content) = drafted(
        &form.title,
        form.slug,
        form.content,
        Some(page.id),
        page.author_id,
        parent_id,
        meta.saved,
    )
    .await?;
    let slug = slug_for(draft.slug.as_deref(), &draft.title, parent_id, Some(page.id)).await?;

    let before = page.updated_at;
    db::transaction(async |_| {
        update!(page {
            parent_id: parent_id,
            title: &draft.title,
            slug: &slug,
            content: &content,
        })
        .await?;
        actions::post_meta::save_for_page(&mut page, before, &meta.changes).await
    })
    .await?;

    Ok(redirect!(edit, &page).with("status", "Page saved."))
}

/// What the editor sent, checked, then passed through the `page.saving` filter, which may change it or refuse it...
async fn drafted(
    title: &str,
    slug: Option<String>,
    content: Option<serde_json::Value>,
    id: Option<u64>,
    author_id: u64,
    parent_id: Option<u64>,
    meta: Meta,
) -> laravel::Result<(PageDraft, Document)> {
    let draft = PageDraft {
        title: title.to_owned(),
        slug,
        content: catalog::document(&editor::document(content).await?)?,
    };
    let saving = Saving {
        id,
        author_id,
        parent_id,
        meta,
    };

    let draft = hooks::apply::<PageSaving>(draft, &saving).await?;
    // Handlers' documents were checked as they came; this is the one to store...
    match catalog::checked_document(&draft.content) {
        Ok(content) => Ok((draft, content)),
        Err(error) => invalid!(content => error),
    }
}

/// Moves the page to the trash; `trashed_pages::destroy` deletes it for good...
pub async fn destroy(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Redirect> {
    user.authorize(PagePolicy::delete, &page).await?;

    // Subpages go first, so no live page ever hangs under one in the trash...
    if actions::pages::has_live_children(&page).await? {
        return Ok(redirect!(edit, &page).with("error", "Move or trash this page's subpages first."));
    }

    actions::pages::trash(page).await?;

    Ok(redirect!(index).with("status", "Page moved to the trash."))
}

/// What the editor shows of a page; the author's account details stay on the server...
#[derive(Serialize)]
struct EditorPage {
    id: u64,
    title: String,
    slug: String,
    content: Document,
    status: Status,
    published_at: Option<Timestamp>,
    deleted_at: Option<Timestamp>,
    /// `published_at` and `deleted_at` as the settings' date and time formats show them...
    published_label: Option<String>,
    deleted_label: Option<String>,
    updated_at: Timestamp,
    author: String,
    parent_id: Option<u64>,
}

/// A page the edited one may move under, with its depth for indenting the choice...
#[derive(Serialize)]
struct ParentOption {
    id: u64,
    title: String,
    path: String,
    depth: usize,
}

async fn editor(user: &User, page: Option<Page>) -> laravel::Result<InertiaPage> {
    let tree = Tree::new(Page::query().filter(Page::not_trashed()).get().await?);
    let excluded = page.as_ref().map(|page| tree.branch(page.id)).unwrap_or_default();

    let parents: Vec<ParentOption> = tree
        .outline()
        .into_iter()
        .filter(|(_, parent)| !excluded.contains(&parent.id))
        .map(|(depth, parent)| ParentOption {
            id: parent.id,
            title: parent.title.clone(),
            path: tree.path(parent),
            depth,
        })
        .collect();

    let urls = match &page {
        Some(page) => EditorUrls {
            index: route!(index)?,
            save: route!(update, page)?,
            preview: route!(previews::store)?,
            block_conversions: route!(block_conversions::store)?,
            media_library: route!(media_library::index)?,
            publication: Some(route!(published_pages::store, page)?),
            restoration: Some(route!(restored_pages::store, page)?),
            trash: Some(route!(destroy, page)?),
            delete_forever: Some(route!(trashed_pages::destroy, page)?),
            public: Some(laravel::url::to(&page.path().await?)),
        },
        None => EditorUrls {
            index: route!(index)?,
            save: route!(store)?,
            preview: route!(previews::store)?,
            block_conversions: route!(block_conversions::store)?,
            media_library: route!(media_library::index)?,
            publication: None,
            restoration: None,
            trash: None,
            delete_forever: None,
            public: None,
        },
    };

    let plugin_panels = meta::panels(user, Kind::Page, page.as_ref().map(|page| page.id)).await?;
    let settings = SiteSettings::load().await?;
    let page = match page {
        Some(page) => Some(EditorPage {
            author: User::find_or_fail(page.author_id).await?.name,
            published_label: page.published_at.map(|at| settings.format_moment(at)).transpose()?,
            deleted_label: page.deleted_at.map(|at| settings.format_moment(at)).transpose()?,
            id: page.id,
            title: page.title,
            slug: page.slug,
            content: page.content,
            status: page.status,
            published_at: page.published_at,
            deleted_at: page.deleted_at,
            updated_at: page.updated_at,
            parent_id: page.parent_id,
        }),
        None => None,
    };

    Ok(inertia::render(
        "Editor",
        props! {
            kind => "page",
            entry => page,
            author => user.name.clone(),
            parents => parents,
            urls => urls,
            plugin_blocks => editor::plugin_blocks().await?,
            plugin_panels => plugin_panels,
            trash_days => actions::posts::TRASH_DAYS,
        },
    ))
}

/// The chosen parent, if it's a live page outside the edited page's own branch...
async fn parent_for(parent_id: Option<u64>, page_id: Option<u64>) -> laravel::Result<Option<u64>> {
    let Some(parent_id) = parent_id else {
        return Ok(None);
    };

    if !actions::pages::may_have_parent(page_id, parent_id).await? {
        invalid!(parent_id => "Choose a page that isn't this page, one of its subpages or in the trash.");
    }

    Ok(Some(parent_id))
}

/// A slug the author typed must be free among the page's siblings; without one, the title's slug gets a numeric suffix when taken...
async fn slug_for(
    typed: Option<&str>,
    title: &str,
    parent_id: Option<u64>,
    except: Option<u64>,
) -> laravel::Result<String> {
    let Some(typed) = typed.filter(|slug| !slug.trim().is_empty()) else {
        return actions::pages::unique_slug(title, parent_id, except).await;
    };

    let slug = typed.slug();

    if slug.is_empty() {
        invalid!(slug => "The slug needs at least one letter or number.");
    }

    if actions::pages::is_reserved(&slug, parent_id) {
        invalid!(slug => "The site already uses this address; choose another slug or a parent page.");
    }

    if actions::pages::slug_taken(&slug, parent_id, except).await? {
        invalid!(slug => "Another page under the same parent already uses this slug.");
    }

    Ok(slug)
}
