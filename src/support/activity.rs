//! The activity log: who did what in the admin and when. Model events record changes to content and accounts
//! (`listeners/activity.rs`), so a new place that saves a model is logged without thinking about it; writes that
//! dispatch no events (settings, menu items, a post's terms, scheduled publishing) call `record` themselves.
//!
//! An entry's author comes from the request: the `remember_activity_source` middleware puts the signed-in user, the IP and the user
//! agent into the request's context, and `remember_api_source` adds the token a request to the API came with. Code that runs outside a request (the scheduler, console commands) has none, and
//! its entries belong to the system.

use std::collections::BTreeSet;
use std::net::IpAddr;

use laravel::context;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::models::{Activity, ApiToken, Category, Media, MediaFolder, Menu, Page, Post, Tag, User};

/// How long entries are kept; the scheduler deletes older ones daily...
pub const KEEP_DAYS: i64 = 90;

const SOURCE: &str = "activity.source";
const MAX_TEXT: usize = 255;

/// Who and where a request comes from, as entries record it...
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Source {
    pub user: Option<(u64, String)>,
    /// The name of the API token the user came with, if any...
    #[serde(default)]
    pub token: Option<String>,
    pub ip: Option<IpAddr>,
    pub user_agent: Option<String>,
}

/// What an entry is about; the label is kept as it was, since the thing may be renamed or deleted later...
#[derive(Clone, Debug)]
pub struct Subject {
    pub kind: &'static str,
    pub id: u64,
    pub label: String,
}

impl Subject {
    pub fn new(kind: &'static str, id: u64, label: impl Into<String>) -> Self {
        Self {
            kind,
            id,
            label: label.into(),
        }
    }
}

impl From<&Post> for Subject {
    fn from(post: &Post) -> Self {
        Self::new("post", post.id, &post.title)
    }
}

impl From<&Page> for Subject {
    fn from(page: &Page) -> Self {
        Self::new("page", page.id, &page.title)
    }
}

impl From<&Category> for Subject {
    fn from(category: &Category) -> Self {
        Self::new("category", category.id, &category.name)
    }
}

impl From<&Tag> for Subject {
    fn from(tag: &Tag) -> Self {
        Self::new("tag", tag.id, &tag.name)
    }
}

impl From<&Media> for Subject {
    fn from(media: &Media) -> Self {
        Self::new("media", media.id, &media.filename)
    }
}

impl From<&MediaFolder> for Subject {
    fn from(folder: &MediaFolder) -> Self {
        Self::new("media_folder", folder.id, &folder.name)
    }
}

impl From<&Menu> for Subject {
    fn from(menu: &Menu) -> Self {
        Self::new("menu", menu.id, &menu.name)
    }
}

impl From<&ApiToken> for Subject {
    fn from(token: &ApiToken) -> Self {
        Self::new("api_token", token.id, &token.name)
    }
}

impl From<&User> for Subject {
    fn from(user: &User) -> Self {
        Self::new("user", user.id, &user.name)
    }
}

/// Remembers who is making the current request and from where, for the entries it writes...
pub fn remember_source(source: Source) {
    context::add_hidden(SOURCE, source);
}

/// The request's author and address; empty outside a request...
pub fn source() -> Source {
    context::get_hidden(SOURCE).unwrap_or_default()
}

/// Records an action by whoever makes the current request, or by the system...
pub async fn record(action: &str, subject: Option<Subject>, details: Value) -> laravel::Result<()> {
    write(source(), action, subject, details).await
}

/// Records an action by `user`, for requests that sign them in or out, when the request's own author is about to change...
pub async fn record_as(user: &User, action: &str, subject: Option<Subject>, details: Value) -> laravel::Result<()> {
    let source = Source {
        user: Some((user.id, user.name.clone())),
        ..source()
    };

    write(source, action, subject, details).await
}

/// Records that fields of the subject changed. One request that changes the same thing in several steps (a post's
/// columns, then its categories) adds the fields to a single entry...
pub async fn record_changes(action: &str, subject: Subject, fields: &[&str]) -> laravel::Result<()> {
    if fields.is_empty() {
        return Ok(());
    }

    let key = format!("activity.entry.{action}.{}.{}", subject.kind, subject.id);

    if let Some(id) = context::get_hidden::<u64>(&key)
        && let Some(mut entry) = Activity::find(id).await?
    {
        let mut merged: BTreeSet<String> = fields_of(&entry.details);
        merged.extend(fields.iter().map(|field| (*field).to_owned()));

        let mut details = entry.details.clone();
        details["fields"] = json!(merged);
        update!(entry { details: details }).await?;

        return Ok(());
    }

    let entry = insert(source(), action, Some(subject), json!({ "fields": fields })).await?;
    context::add_hidden(&key, entry.id);

    Ok(())
}

/// Deletes entries older than `days`; returns how many...
pub async fn prune(days: i64) -> laravel::Result<u64> {
    let cutoff = laravel::now() - days.days();

    Activity::query().filter(Activity::created_at.lt(cutoff)).delete().await
}

/// The names of the fields an entry lists as changed...
pub fn fields_of(details: &Value) -> BTreeSet<String> {
    details
        .get("fields")
        .and_then(Value::as_array)
        .map(|fields| fields.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default()
}

async fn write(source: Source, action: &str, subject: Option<Subject>, details: Value) -> laravel::Result<()> {
    insert(source, action, subject, details).await.map(drop)
}

async fn insert(source: Source, action: &str, subject: Option<Subject>, details: Value) -> laravel::Result<Activity> {
    let (user_id, user_name) = source.user.unzip();
    let mut details = match details {
        Value::Object(map) => map,
        _ => Map::new(),
    };
    if let Some(token) = source.token {
        details.insert("token".to_owned(), token.into());
    }
    let details = Value::Object(details);

    create!(Activity {
        user_id: user_id,
        user_name: user_name,
        action: action,
        subject_type: subject.as_ref().map(|subject| subject.kind),
        subject_id: subject.as_ref().map(|subject| subject.id),
        subject_label: subject.map(|subject| truncate(subject.label)).unwrap_or_default(),
        details: details,
        ip: source.ip,
        user_agent: source.user_agent,
    })
    .await
}

pub fn truncate(mut text: String) -> String {
    if let Some((end, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(end);
    }

    text
}
