//! The JSON API, `/api/v1` (`docs/api.md`): what the site shows for everyone, and what the admin does for whoever has
//! a token. Changes go through the same `actions` and policies as the admin's.

use std::collections::HashMap;

use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};

use crate::models::{Media, MediaSize, Status, User};
use crate::support::blocks::Document;
use crate::support::hooks::{
    self,
    catalog::{Destination, Kind, Meta, Rendering},
};

pub mod categories;
pub mod me;
pub mod media;
pub mod menus;
pub mod pages;
pub mod posts;
pub mod site;
pub mod tags;

const PER_PAGE: u64 = 20;
const MAX_PER_PAGE: u64 = 100;
/// Rendering runs plugins, so a page of entries with their content is shorter...
const MAX_PER_PAGE_WITH_CONTENT: u64 = 20;

/// One page of a list...
#[derive(Debug, Serialize)]
pub struct List<T> {
    data: Vec<T>,
    page: u64,
    per_page: u64,
    total: u64,
    last_page: u64,
}

impl<T> List<T> {
    /// The page of `paginator`, with its items as the API shows them...
    fn of<M>(paginator: &Paginator<M>, data: Vec<T>) -> Self {
        Self {
            data,
            page: paginator.current_page(),
            per_page: paginator.per_page(),
            total: paginator.total(),
            last_page: paginator.last_page(),
        }
    }
}

fn per_page(asked: Option<u64>, content: bool) -> u64 {
    let most = if content {
        MAX_PER_PAGE_WITH_CONTENT
    } else {
        MAX_PER_PAGE
    };

    asked.unwrap_or(PER_PAGE).clamp(1, most)
}

/// The statuses to list; without one, what's published...
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum StatusFilter {
    #[default]
    Published,
    Draft,
    Scheduled,
    Any,
}

impl StatusFilter {
    fn status(self) -> Option<Status> {
        match self {
            Self::Published => Some(Status::Published),
            Self::Draft => Some(Status::Draft),
            Self::Scheduled => Some(Status::Scheduled),
            Self::Any => None,
        }
    }
}

/// What a client may ask a post or a page to be; a date to come makes `published` scheduled...
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Publication {
    Draft,
    Published,
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Stay,
    Unpublish,
    /// Now without a date...
    Publish(Option<Timestamp>),
}

/// What `status` and `published_at` ask of an entry that is at `current`...
fn step(current: Status, status: Option<Publication>, at: Option<Timestamp>) -> laravel::Result<Step> {
    Ok(match (status, at) {
        (None, None) => Step::Stay,
        (Some(Publication::Draft), Some(_)) => {
            invalid!(published_at => "A draft has no date. Send the status published with it.")
        }
        (Some(Publication::Draft), None) if current == Status::Draft => Step::Stay,
        (Some(Publication::Draft), None) => Step::Unpublish,
        (Some(Publication::Published), None) if current == Status::Published => Step::Stay,
        (Some(Publication::Published), at) => Step::Publish(at),
        (None, Some(_)) if current == Status::Draft => {
            invalid!(published_at => "Send the status published with the date.")
        }
        (None, at) => Step::Publish(at),
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct Author {
    id: u64,
    name: String,
}

/// The names of the users with `ids`; never their emails or roles...
async fn authors(ids: &[u64]) -> laravel::Result<HashMap<u64, Author>> {
    Ok(User::query()
        .filter(User::id.is_in(ids))
        .get()
        .await?
        .into_iter()
        .map(|user| {
            let author = Author {
                id: user.id,
                name: user.name,
            };
            (user.id, author)
        })
        .collect())
}

/// The content as blocks and as the site shows it, with plugins' blocks, shortcodes and filters...
#[derive(Debug, Serialize)]
pub struct Content {
    blocks: Document,
    rendered: String,
}

impl Content {
    async fn of(document: &Document, kind: Kind, id: u64) -> laravel::Result<Self> {
        let rendering = Rendering {
            destination: Destination::Site,
            kind: Some(kind),
            id: Some(id),
            meta: Meta::new(),
        };

        Ok(Self {
            blocks: document.clone(),
            rendered: hooks::render_content(document, &rendering).await?,
        })
    }
}

/// A file of the library...
#[derive(Debug, Serialize)]
pub struct File {
    id: u64,
    filename: String,
    mime_type: String,
    size: i64,
    width: Option<i32>,
    height: Option<i32>,
    url: String,
    /// Resized copies; the file itself until they're made, or when it has none (PDFs, GIFs)...
    medium_url: String,
    thumb_url: String,
    created_at: Timestamp,
}

impl File {
    async fn of(media: &Media) -> laravel::Result<Self> {
        Ok(Self {
            id: media.id,
            filename: media.filename.clone(),
            mime_type: media.mime_type.clone(),
            size: media.size,
            width: media.width,
            height: media.height,
            url: laravel::url::to(&media.url().await?),
            medium_url: laravel::url::to(&media.size_url(MediaSize::Medium).await?),
            thumb_url: laravel::url::to(&media.size_url(MediaSize::Thumb).await?),
            created_at: media.created_at,
        })
    }
}
