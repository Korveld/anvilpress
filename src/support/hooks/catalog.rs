//! The hooks of API version 1: their names, values, contexts and payloads. Plugins are written against these, so a
//! change here is a change of `API_VERSION`; `docs/plugins.md` describes them for plugin authors.

use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::{Action, Filter};
use crate::http::handlers::blog;
use crate::models::{Media, Page, Post, Status};
use crate::support::blocks::Document;

/// Every hook a handler may be added to...
pub const NAMES: &[&str] = &[
    PostSaved::NAME,
    PostPublished::NAME,
    PostTrashed::NAME,
    PostRestored::NAME,
    PostDeleted::NAME,
    PageSaved::NAME,
    PagePublished::NAME,
    PageTrashed::NAME,
    PageRestored::NAME,
    PageDeleted::NAME,
    MediaUploaded::NAME,
    PostSaving::NAME,
    PageSaving::NAME,
    ContentRender::NAME,
    PostExcerpt::NAME,
    HeadMeta::NAME,
    PostBeforeContent::NAME,
    PostAfterContent::NAME,
    PageBeforeContent::NAME,
    PageAfterContent::NAME,
];

/// The hooks that are actions; the rest are filters...
pub const ACTIONS: &[&str] = &[
    PostSaved::NAME,
    PostPublished::NAME,
    PostTrashed::NAME,
    PostRestored::NAME,
    PostDeleted::NAME,
    PageSaved::NAME,
    PagePublished::NAME,
    PageTrashed::NAME,
    PageRestored::NAME,
    PageDeleted::NAME,
    MediaUploaded::NAME,
];

/// Plain text sent back by a filter is kept within this many characters...
const MAX_TEXT: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Post,
    Page,
}

/// A post or a page as handlers see it...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub kind: Kind,
    pub id: u64,
    pub author_id: u64,
    /// The parent of a page; posts have none...
    pub parent_id: Option<u64>,
    pub title: String,
    pub slug: String,
    /// The excerpt as written; pages have none...
    pub excerpt: Option<String>,
    pub status: Status,
    pub published_at: Option<Timestamp>,
    pub trashed: bool,
    /// The public address, while the site shows the entry...
    pub url: Option<String>,
    pub content: Document,
}

impl Entry {
    pub fn of_post(post: &Post) -> laravel::Result<Self> {
        let shown = post.status == Status::Published
            && post.published_at.is_some_and(|at| at <= laravel::now().timestamp())
            && !post.is_trashed();

        Ok(Self {
            kind: Kind::Post,
            id: post.id,
            author_id: post.author_id,
            parent_id: None,
            title: post.title.clone(),
            slug: post.slug.clone(),
            excerpt: Some(post.excerpt.clone()),
            status: post.status,
            published_at: post.published_at,
            trashed: post.is_trashed(),
            url: if shown {
                Some(route!(blog::show, &post.slug)?)
            } else {
                None
            },
            content: post.content.clone(),
        })
    }

    pub async fn of_page(page: &Page) -> laravel::Result<Self> {
        let shown = page.status == Status::Published
            && page.published_at.is_some_and(|at| at <= laravel::now().timestamp())
            && !page.is_trashed();

        Ok(Self {
            kind: Kind::Page,
            id: page.id,
            author_id: page.author_id,
            parent_id: page.parent_id,
            title: page.title.clone(),
            slug: page.slug.clone(),
            excerpt: None,
            status: page.status,
            published_at: page.published_at,
            trashed: page.is_trashed(),
            url: if shown {
                Some(laravel::url::to(&page.path().await?))
            } else {
                None
            },
            content: page.content.clone(),
        })
    }
}

/// An uploaded file as handlers see it...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaFile {
    pub id: u64,
    pub author_id: u64,
    pub filename: String,
    pub url: String,
    pub mime_type: String,
    pub size: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

impl MediaFile {
    pub async fn of(media: &Media) -> laravel::Result<Self> {
        Ok(Self {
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
}

macro_rules! actions {
    ($($(#[$doc:meta])* $name:ident = $hook:literal, $payload:ty;)*) => {
        $(
            $(#[$doc])*
            pub struct $name;

            impl Action for $name {
                const NAME: &'static str = $hook;

                type Payload = $payload;
            }
        )*
    };
}

actions! {
    /// A post was created or changed, after the change is committed; also when it was published or trashed...
    PostSaved = "post.saved", Entry;
    /// A post appeared on the site: published now, or its scheduled time came...
    PostPublished = "post.published", Entry;
    PostTrashed = "post.trashed", Entry;
    /// A post came back from the trash, as a draft...
    PostRestored = "post.restored", Entry;
    /// A post was deleted for good; the payload is the post as it was...
    PostDeleted = "post.deleted", Entry;
    PageSaved = "page.saved", Entry;
    PagePublished = "page.published", Entry;
    PageTrashed = "page.trashed", Entry;
    PageRestored = "page.restored", Entry;
    PageDeleted = "page.deleted", Entry;
    MediaUploaded = "media.uploaded", MediaFile;
}

/// What is about to be saved from the editor; handlers may change it or refuse it...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PostDraft {
    pub title: String,
    /// The slug asked for; none to make one from the title...
    pub slug: Option<String>,
    pub excerpt: String,
    pub content: Document,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageDraft {
    pub title: String,
    pub slug: Option<String>,
    pub content: Document,
}

/// Who saves, and what: no id for a new post or page...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Saving {
    pub id: Option<u64>,
    pub author_id: u64,
    pub parent_id: Option<u64>,
}

pub struct PostSaving;

impl Filter for PostSaving {
    const NAME: &'static str = "post.saving";
    const REJECTS_ON: &'static [&'static str] = &["title", "slug", "excerpt", "content"];

    type Value = PostDraft;
    type Context = Saving;

    fn accept(draft: &mut PostDraft) -> Result<(), String> {
        check_title(&draft.title)?;
        check_slug(draft.slug.as_deref())?;
        if draft.excerpt.chars().count() > MAX_TEXT {
            return Err("the excerpt is too long".to_owned());
        }
        draft.content = reparse(&draft.content)?;

        Ok(())
    }
}

pub struct PageSaving;

impl Filter for PageSaving {
    const NAME: &'static str = "page.saving";
    const REJECTS_ON: &'static [&'static str] = &["title", "slug", "content"];

    type Value = PageDraft;
    type Context = Saving;

    fn accept(draft: &mut PageDraft) -> Result<(), String> {
        check_title(&draft.title)?;
        check_slug(draft.slug.as_deref())?;
        draft.content = reparse(&draft.content)?;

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

/// A document a handler returned is checked and cleaned like one from the editor...
fn reparse(document: &Document) -> Result<Document, String> {
    let value = serde_json::to_value(document).map_err(|error| error.to_string())?;

    Document::parse(value).map_err(|error| error.to_string())
}

/// Where rendered content is going...
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    Site,
    Feed,
    Preview,
}

/// The post or page whose content is rendered; none for the preview of an unsaved document...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rendering {
    pub destination: Destination,
    pub kind: Option<Kind>,
    pub id: Option<u64>,
}

/// The HTML of a post's or page's content; what handlers return is cleaned...
pub struct ContentRender;

impl Filter for ContentRender {
    const NAME: &'static str = "content.render";

    type Value = String;
    type Context = Rendering;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Excerpting {
    pub id: u64,
}

/// A post's summary in lists, the feed and its meta description: plain text, shortened again after the handlers...
pub struct PostExcerpt;

impl Filter for PostExcerpt {
    const NAME: &'static str = "post.excerpt";

    type Value = String;
    type Context = Excerpting;

    fn accept(text: &mut String) -> Result<(), String> {
        if text.chars().count() > MAX_TEXT {
            return Err("the excerpt is too long".to_owned());
        }

        Ok(())
    }
}

/// A `<meta>` tag a handler adds to a public page's `<head>`...
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaTag {
    /// A `name`, or an Open Graph `property` such as `og:locale`...
    pub name: String,
    pub content: String,
}

/// The public page being rendered: the theme's template, and the post, page, category or tag it shows...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PublicPage {
    pub template: String,
    pub id: Option<u64>,
}

/// Extra `<meta>` tags for a public page. Names are letters, digits and `:._-`, at most 64 of them; tags the core
/// writes (the title, description, canonical and its Open Graph tags) aren't replaced.
pub struct HeadMeta;

impl Filter for HeadMeta {
    const NAME: &'static str = "head";

    type Value = Vec<MetaTag>;
    type Context = PublicPage;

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

macro_rules! slots {
    ($($(#[$doc:meta])* $name:ident = $hook:literal;)*) => {
        $(
            $(#[$doc])*
            pub struct $name;

            impl Filter for $name {
                const NAME: &'static str = $hook;

                type Value = String;
                type Context = Entry;
            }
        )*
    };
}

slots! {
    /// HTML a theme shows before a post's content with `{{ hook("post.before_content") }}`; starts empty...
    PostBeforeContent = "post.before_content";
    PostAfterContent = "post.after_content";
    PageBeforeContent = "page.before_content";
    PageAfterContent = "page.after_content";
}
