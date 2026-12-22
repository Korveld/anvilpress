//! The hooks of the plugin API. Their names, values, contexts and payloads live in `anvilpress-plugin-api`, the crate
//! the plugin SDK shares, so AnvilPress and its plugins can't disagree on a shape; this module adds what only the
//! core knows: how a handler's value is checked ([`FilterRules`]) and how entries are made from models. The `meta` in
//! contexts and payloads starts empty: each plugin's handler gets its own (`plugins::meta`).

use std::collections::HashMap;

use laravel::prelude::*;
use laravel::time::Timestamp;

pub use anvilpress_plugin_api::hooks::{
    ACTIONS, ContentRender, FILTERS, HeadMeta, MediaUploaded, PageAfterContent, PageBeforeContent, PageDeleted,
    PagePublished, PageRestored, PageSaved, PageSaving, PageTrashed, PostAfterContent, PostBeforeContent, PostDeleted,
    PostExcerpt, PostPublished, PostRestored, PostSaved, PostSaving, PostTrashed,
};
pub use anvilpress_plugin_api::{
    Destination, Entry, Excerpting, Kind, MediaFile, Meta, MetaTag, PageDraft, PostDraft, PublicPage, Rendering, Saving,
};

use super::FilterRules;
use crate::http::handlers::blog;
use crate::models::{Media, Page, Post, SiteSettings, Status};
use crate::support::blocks;

/// Plain text sent back by a filter is kept within this many characters...
const MAX_TEXT: usize = 1_000;

pub fn status(status: Status) -> anvilpress_plugin_api::Status {
    match status {
        Status::Draft => anvilpress_plugin_api::Status::Draft,
        Status::Scheduled => anvilpress_plugin_api::Status::Scheduled,
        Status::Published => anvilpress_plugin_api::Status::Published,
    }
}

/// A stored document as plugins see it; the two types have one JSON shape (`tests/hooks.rs` holds them to it)...
pub fn document(document: &blocks::Document) -> laravel::Result<anvilpress_plugin_api::Document> {
    Ok(serde_json::from_value(serde_json::to_value(document)?)?)
}

/// A document a handler returned, checked and cleaned like one from the editor...
pub fn checked_document(document: &anvilpress_plugin_api::Document) -> Result<blocks::Document, String> {
    let value = serde_json::to_value(document).map_err(|error| error.to_string())?;

    blocks::Document::parse(value).map_err(|error| error.to_string())
}

fn shown(status: Status, published_at: Option<Timestamp>, trashed: bool) -> bool {
    status == Status::Published && published_at.is_some_and(|at| at <= laravel::now().timestamp()) && !trashed
}

/// A moment as plugins read it, in UTC and on the site's clock...
pub async fn moments(at: Timestamp) -> laravel::Result<(String, String)> {
    let timezone = SiteSettings::current().await?.timezone;

    Ok((
        SiteSettings::format(at, "%Y-%m-%dT%H:%M:%SZ", "UTC")?,
        SiteSettings::format(at, "%Y-%m-%dT%H:%M:%S%:z", &timezone)?,
    ))
}

async fn published_moments(at: Option<Timestamp>) -> laravel::Result<(Option<String>, Option<String>)> {
    Ok(match at {
        Some(at) => {
            let (utc, local) = moments(at).await?;
            (Some(utc), Some(local))
        }
        None => (None, None),
    })
}

/// The posts or pages with `ids`, whatever their status, by id...
pub async fn entries(kind: Kind, ids: &[u64]) -> laravel::Result<HashMap<u64, Entry>> {
    let mut entries = HashMap::with_capacity(ids.len());
    match kind {
        Kind::Post => {
            for post in Post::query().filter(Post::id.is_in(ids)).get().await? {
                entries.insert(post.id, entry_of_post(&post).await?);
            }
        }
        Kind::Page => {
            for page in Page::query().filter(Page::id.is_in(ids)).get().await? {
                entries.insert(page.id, entry_of_page(&page).await?);
            }
        }
    }

    Ok(entries)
}

pub async fn entry_of_post(post: &Post) -> laravel::Result<Entry> {
    let (published_at, published_at_local) = published_moments(post.published_at).await?;

    Ok(Entry {
        kind: Kind::Post,
        id: post.id,
        author_id: post.author_id,
        parent_id: None,
        title: post.title.clone(),
        slug: post.slug.clone(),
        excerpt: Some(post.excerpt.clone()),
        status: status(post.status),
        published_at,
        published_at_local,
        trashed: post.is_trashed(),
        url: if shown(post.status, post.published_at, post.is_trashed()) {
            Some(route!(blog::show, &post.slug)?)
        } else {
            None
        },
        content: document(&post.content)?,
        meta: Meta::new(),
    })
}

pub async fn entry_of_page(page: &Page) -> laravel::Result<Entry> {
    let url = if shown(page.status, page.published_at, page.is_trashed()) {
        Some(laravel::url::to(&page.path().await?))
    } else {
        None
    };

    entry_of_page_at(page, url).await
}

/// A page whose address is known already, as in a list, where looking up each one's parents would add up...
pub async fn entry_of_page_at(page: &Page, url: Option<String>) -> laravel::Result<Entry> {
    let (published_at, published_at_local) = published_moments(page.published_at).await?;

    Ok(Entry {
        kind: Kind::Page,
        id: page.id,
        author_id: page.author_id,
        parent_id: page.parent_id,
        title: page.title.clone(),
        slug: page.slug.clone(),
        excerpt: None,
        status: status(page.status),
        published_at,
        published_at_local,
        trashed: page.is_trashed(),
        url,
        content: document(&page.content)?,
        meta: Meta::new(),
    })
}

pub async fn media_file(media: &Media) -> laravel::Result<MediaFile> {
    Ok(MediaFile {
        id: media.id,
        author_id: media.author_id,
        filename: media.filename.clone(),
        url: media.url().await?,
        mime_type: media.mime_type.clone(),
        size: media.size,
        width: media.width,
        height: media.height,
    })
}

impl FilterRules for PostSaving {
    const REJECTS_ON: &'static [&'static str] = &["title", "slug", "excerpt", "content"];

    fn accept(draft: &mut PostDraft) -> Result<(), String> {
        check_title(&draft.title)?;
        check_slug(draft.slug.as_deref())?;
        if draft.excerpt.chars().count() > MAX_TEXT {
            return Err("the excerpt is too long".to_owned());
        }
        draft.content = recleaned(&draft.content)?;

        Ok(())
    }
}

impl FilterRules for PageSaving {
    const REJECTS_ON: &'static [&'static str] = &["title", "slug", "content"];

    fn accept(draft: &mut PageDraft) -> Result<(), String> {
        check_title(&draft.title)?;
        check_slug(draft.slug.as_deref())?;
        draft.content = recleaned(&draft.content)?;

        Ok(())
    }
}

fn check_title(title: &str) -> Result<(), String> {
    match title.trim().chars().count() {
        0 => Err("the title is empty".to_owned()),
        1..=255 => Ok(()),
        _ => Err("the title is too long".to_owned()),
    }
}

fn check_slug(slug: Option<&str>) -> Result<(), String> {
    match slug {
        Some(slug) if slug.chars().count() > 255 => Err("the slug is too long".to_owned()),
        _ => Ok(()),
    }
}

/// A returned document, checked and cleaned like the editor's, as plugins see it again...
fn recleaned(document: &anvilpress_plugin_api::Document) -> Result<anvilpress_plugin_api::Document, String> {
    let cleaned = checked_document(document)?;

    self::document(&cleaned).map_err(|error| error.to_string())
}

impl FilterRules for ContentRender {}

impl FilterRules for PostExcerpt {
    fn accept(text: &mut String) -> Result<(), String> {
        if text.chars().count() > MAX_TEXT {
            return Err("the excerpt is too long".to_owned());
        }

        Ok(())
    }
}

/// Names are letters, digits and `:._-`, at most 64 of them; at most 50 tags...
impl FilterRules for HeadMeta {
    fn accept(tags: &mut Vec<MetaTag>) -> Result<(), String> {
        if tags.len() > 50 {
            return Err("too many meta tags".to_owned());
        }
        for tag in tags.iter() {
            let name_is_plain = !tag.name.is_empty()
                && tag.name.len() <= 64
                && tag
                    .name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'.' | b'_' | b'-'));
            if !name_is_plain {
                return Err(format!("{:?} isn't a meta tag name", tag.name));
            }
            if tag.content.chars().count() > MAX_TEXT {
                return Err(format!("the content of {} is too long", tag.name));
            }
        }

        Ok(())
    }
}

impl FilterRules for PostBeforeContent {}
impl FilterRules for PostAfterContent {}
impl FilterRules for PageBeforeContent {}
impl FilterRules for PageAfterContent {}
