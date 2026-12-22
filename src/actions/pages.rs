use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::invalid;
use serde_json::Value;

use crate::actions::{documents, post_meta};
use crate::models::{Page, RESERVED_SLUGS, Status, User};
use crate::support::blocks::Document;
use crate::support::hooks::{
    self,
    catalog::{self, Kind, Meta, PageDraft, PageSaving, Saving},
};
use crate::support::plugins::meta;

/// What a page is saved with, from the editor or the API; a part that's none is empty or, for the slug, made from the
/// title...
#[derive(Debug, Default)]
pub struct PageFields {
    pub title: String,
    pub slug: Option<String>,
    pub content: Option<Value>,
    /// What plugins' panels hold, by plugin and field (`plugins::meta`); fields left out stay as they are...
    pub meta: Option<Value>,
    pub parent_id: Option<u64>,
}

/// Creates a draft by `user`...
pub async fn create(user: &User, fields: PageFields) -> laravel::Result<Page> {
    let parent_id = parent_for(fields.parent_id, None).await?;
    let meta = meta::check(user, Kind::Page, None, fields.meta).await?;
    let (draft, content) = drafted(
        &fields.title,
        fields.slug,
        fields.content,
        None,
        user.id,
        parent_id,
        meta.saved,
    )
    .await?;
    let slug = slug_for(draft.slug.as_deref(), &draft.title, parent_id, None).await?;

    db::transaction(async |_| {
        let page = create!(Page {
            author: user,
            parent_id: parent_id,
            title: &draft.title,
            slug: &slug,
            content: &content,
        })
        .await?;
        post_meta::store(Kind::Page, page.id, &meta.changes).await?;

        Ok(page)
    })
    .await
}

/// Saves the page as `user` left it...
pub async fn save(user: &User, mut page: Page, fields: PageFields) -> laravel::Result<Page> {
    let parent_id = parent_for(fields.parent_id, Some(page.id)).await?;
    let meta = meta::check(user, Kind::Page, Some(page.id), fields.meta).await?;
    let (draft, content) = drafted(
        &fields.title,
        fields.slug,
        fields.content,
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
        post_meta::save_for_page(&mut page, before, &meta.changes).await
    })
    .await?;

    Ok(page)
}

/// What was sent, checked, then passed through the `page.saving` filter, which may change it or refuse it...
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
        content: catalog::document(&documents::checked(content).await?)?,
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

/// The chosen parent, if it's a live page outside the edited page's own branch...
async fn parent_for(parent_id: Option<u64>, page_id: Option<u64>) -> laravel::Result<Option<u64>> {
    let Some(parent_id) = parent_id else {
        return Ok(None);
    };

    if !may_have_parent(page_id, parent_id).await? {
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
        return unique_slug(title, parent_id, except).await;
    };

    let slug = typed.slug();

    if slug.is_empty() {
        invalid!(slug => "The slug needs at least one letter or number.");
    }

    if is_reserved(&slug, parent_id) {
        invalid!(slug => "The site already uses this address; choose another slug or a parent page.");
    }

    if slug_taken(&slug, parent_id, except).await? {
        invalid!(slug => "Another page under the same parent already uses this slug.");
    }

    Ok(slug)
}

/// Turns `source` into a slug no sibling uses, adding `-2`, `-3`, … when it's taken or reserved by a route...
pub async fn unique_slug(source: &str, parent_id: Option<u64>, except: Option<u64>) -> laravel::Result<String> {
    let base = match source.slug() {
        slug if slug.is_empty() => "page".to_owned(),
        slug => slug,
    };

    let mut candidate = base.clone();
    let mut suffix = 2;

    while is_reserved(&candidate, parent_id) || slug_taken(&candidate, parent_id, except).await? {
        candidate = format!("{base}-{suffix}");
        suffix += 1;
    }

    Ok(candidate)
}

/// Whether a sibling, trashed or not, already uses the slug; the database's unique index counts trashed pages too...
pub async fn slug_taken(slug: &str, parent_id: Option<u64>, except: Option<u64>) -> laravel::Result<bool> {
    Page::query()
        .filter(Page::slug.eq(slug) & Page::parent_id.eq(parent_id))
        .filter(except.map(|id| Page::id.ne(id)))
        .exists()
        .await
}

pub fn is_reserved(slug: &str, parent_id: Option<u64>) -> bool {
    parent_id.is_none() && RESERVED_SLUGS.contains(&slug)
}

/// Whether `page_id` may move under `parent_id`: the parent must be live and must not be the page or one of its descendants...
pub async fn may_have_parent(page_id: Option<u64>, parent_id: u64) -> laravel::Result<bool> {
    let mut seen = HashSet::new();
    let mut next = Some(parent_id);

    while let Some(id) = next {
        if Some(id) == page_id || !seen.insert(id) {
            return Ok(false);
        }

        let Some(ancestor) = Page::find(id).await? else {
            return Ok(false);
        };

        if ancestor.is_trashed() {
            return Ok(false);
        }

        next = ancestor.parent_id;
    }

    Ok(true)
}

/// Publishes now, or schedules the page when `at` is in the future...
pub async fn publish(mut page: Page, at: Option<Timestamp>) -> laravel::Result<Page> {
    let now = laravel::now().timestamp();
    let at = at.unwrap_or(now);
    let status = if at > now { Status::Scheduled } else { Status::Published };

    update!(page {
        status: status,
        published_at: at
    })
    .await?;

    Ok(page)
}

pub async fn unpublish(mut page: Page) -> laravel::Result<Page> {
    update!(page { status: Status::Draft }).await?;

    Ok(page)
}

/// Whether the page still has subpages outside the trash, which would lose their place if it went...
pub async fn has_live_children(page: &Page) -> laravel::Result<bool> {
    Page::query()
        .filter(Page::parent_id.eq(page.id) & Page::not_trashed())
        .exists()
        .await
}

pub async fn has_children(page: &Page) -> laravel::Result<bool> {
    Page::query().filter(Page::parent_id.eq(page.id)).exists().await
}

/// Whether the page's parent is in the trash, so restoring it would hang it under a page that's gone...
pub async fn parent_is_trashed(page: &Page) -> laravel::Result<bool> {
    let Some(parent_id) = page.parent_id else {
        return Ok(false);
    };

    Page::query()
        .filter(Page::id.eq(parent_id) & Page::trashed())
        .exists()
        .await
}

pub async fn trash(mut page: Page) -> laravel::Result<Page> {
    update!(page {
        deleted_at: laravel::now()
    })
    .await?;

    Ok(page)
}

/// Restored pages come back as drafts, like posts...
pub async fn restore(mut page: Page) -> laravel::Result<Page> {
    update!(page {
        deleted_at: None::<Timestamp>,
        status: Status::Draft
    })
    .await?;

    Ok(page)
}

/// Deletes pages that have been in the trash for longer than `days`; returns how many went...
pub async fn empty_trash(days: i64) -> laravel::Result<u64> {
    let cutoff = laravel::now() - days.days();

    // A page goes to the trash only after its subpages, so whenever a parent is due, its children are due too, and
    // the oldest go first: deleting a parent before its children would take them by cascade, unlogged. One by one
    // rather than in bulk, so each deletion is logged...
    let due = Page::query()
        .filter(Page::trashed() & Page::deleted_at.lt(cutoff))
        .order_by(Page::deleted_at)
        .order_by(Page::id.desc())
        .get()
        .await?;
    let count = due.len() as u64;

    for page in due {
        page.delete().await?;
    }

    Ok(count)
}

/// Every page arranged by parent, for listing them as a tree and building their paths...
pub struct Tree {
    pages: HashMap<u64, Page>,
    children: HashMap<Option<u64>, Vec<u64>>,
}

impl Tree {
    pub fn new(pages: Vec<Page>) -> Self {
        let pages: HashMap<u64, Page> = pages.into_iter().map(|page| (page.id, page)).collect();
        let mut children: HashMap<Option<u64>, Vec<u64>> = HashMap::new();

        for page in pages.values() {
            // A page whose parent isn't in the set (filtered out, say) is listed at the top level...
            let parent = page.parent_id.filter(|id| pages.contains_key(id));
            children.entry(parent).or_default().push(page.id);
        }

        for ids in children.values_mut() {
            ids.sort_by_key(|id| (pages[id].title.to_lowercase(), *id));
        }

        Self { pages, children }
    }

    /// The pages depth first, each with its depth, siblings by title...
    pub fn outline(&self) -> Vec<(usize, &Page)> {
        let mut rows = Vec::with_capacity(self.pages.len());
        let mut stack: Vec<(usize, u64)> = self.child_ids(None).iter().rev().map(|id| (0, *id)).collect();

        while let Some((depth, id)) = stack.pop() {
            rows.push((depth, &self.pages[&id]));
            stack.extend(self.child_ids(Some(id)).iter().rev().map(|child| (depth + 1, *child)));
        }

        rows
    }

    /// The page's address, its ancestors' slugs from the root...
    pub fn path(&self, page: &Page) -> String {
        let mut slugs = vec![page.slug.as_str()];
        let mut seen = HashSet::from([page.id]);
        let mut next = page.parent_id;

        while let Some(parent) = next.and_then(|id| self.pages.get(&id)) {
            if !seen.insert(parent.id) {
                break;
            }

            slugs.push(&parent.slug);
            next = parent.parent_id;
        }

        slugs.reverse();

        format!("/{}", slugs.join("/"))
    }

    /// The page and everything under it...
    pub fn branch(&self, id: u64) -> HashSet<u64> {
        let mut branch = HashSet::new();
        let mut stack = vec![id];

        while let Some(id) = stack.pop() {
            if branch.insert(id) {
                stack.extend(self.child_ids(Some(id)));
            }
        }

        branch
    }

    fn child_ids(&self, parent: Option<u64>) -> &[u64] {
        self.children.get(&parent).map(Vec::as_slice).unwrap_or_default()
    }
}
