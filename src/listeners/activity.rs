//! Writes the activity log (`support::activity`) from model and sign-in events, so every place that saves a model is
//! logged, now and later. Only the names of changed fields go into an entry, never their values: content and
//! passwords stay out of the log.

use laravel::auth::events::{LoggedIn, LoggedOut, LoginFailed, LoginThrottled};
use laravel::event::{Event, listener};
use laravel::model::{Created, Deleted, Updated};
use laravel::time::Timestamp;
use serde_json::json;

use crate::models::{ApiToken, Category, Media, MediaFolder, Menu, Page, Post, Status, Tag, User};
use crate::support::activity::{self, Subject};

/// Columns that change by themselves or hold derived data, and so say nothing about what someone did...
const BOOKKEEPING: [&str; 2] = ["created_at", "updated_at"];

macro_rules! log_writes {
    ($($model:ty => $kind:literal, $created_verb:literal, $created:ident, $updated:ident, $deleted:ident, skip $skip:expr;)*) => {
        $(
            #[listener]
            pub async fn $created(event: Event<Created<$model>>) -> laravel::Result<()> {
                activity::record(concat!($kind, ".", $created_verb), Some(Subject::from(&event.model)), json!({})).await
            }

            #[listener]
            pub async fn $updated(event: Event<Updated<$model>>) -> laravel::Result<()> {
                let fields = changed(event.changes.columns(), &$skip);

                activity::record_changes(concat!($kind, ".updated"), Subject::from(&event.model), &fields).await
            }

            #[listener]
            pub async fn $deleted(event: Event<Deleted<$model>>) -> laravel::Result<()> {
                activity::record(concat!($kind, ".deleted"), Some(Subject::from(&event.model)), json!({})).await
            }
        )*
    };
}

log_writes! {
    Category => "category", "created", category_created, category_updated, category_deleted, skip [];
    Tag => "tag", "created", tag_created, tag_updated, tag_deleted, skip [];
    // Resizing sets `has_sizes`; renaming or moving a file changes `path` along with the name or folder...
    Media => "media", "uploaded", media_created, media_updated, media_deleted, skip ["has_sizes", "path"];
    MediaFolder => "media_folder", "created", media_folder_created, media_folder_updated, media_folder_deleted, skip [];
    Menu => "menu", "created", menu_created, menu_updated, menu_deleted, skip [];
}

#[listener]
pub async fn post_created(event: Event<Created<Post>>) -> laravel::Result<()> {
    activity::record("post.created", Some(Subject::from(&event.model)), json!({})).await
}

#[listener]
pub async fn post_updated(event: Event<Updated<Post>>) -> laravel::Result<()> {
    let changes = &event.changes;

    content_updated(
        Subject::from(&event.model),
        changes
            .has(Post::deleted_at)
            .then(|| changes.new(Post::deleted_at).is_some()),
        changes.has(Post::status).then(|| *changes.new(Post::status)),
        event.model.published_at,
        changes.columns(),
    )
    .await
}

#[listener]
pub async fn post_deleted(event: Event<Deleted<Post>>) -> laravel::Result<()> {
    activity::record("post.deleted", Some(Subject::from(&event.model)), json!({})).await
}

#[listener]
pub async fn page_created(event: Event<Created<Page>>) -> laravel::Result<()> {
    activity::record("page.created", Some(Subject::from(&event.model)), json!({})).await
}

#[listener]
pub async fn page_updated(event: Event<Updated<Page>>) -> laravel::Result<()> {
    let changes = &event.changes;

    content_updated(
        Subject::from(&event.model),
        changes
            .has(Page::deleted_at)
            .then(|| changes.new(Page::deleted_at).is_some()),
        changes.has(Page::status).then(|| *changes.new(Page::status)),
        event.model.published_at,
        changes.columns(),
    )
    .await
}

#[listener]
pub async fn page_deleted(event: Event<Deleted<Page>>) -> laravel::Result<()> {
    activity::record("page.deleted", Some(Subject::from(&event.model)), json!({})).await
}

/// A post or a page: moving to the trash and back, and publishing, are entries of their own, apart from edits...
async fn content_updated(
    subject: Subject,
    trashed: Option<bool>,
    status: Option<Status>,
    published_at: Option<Timestamp>,
    columns: impl Iterator<Item = &'static str>,
) -> laravel::Result<()> {
    let kind = subject.kind;

    if let Some(trashed) = trashed {
        let verb = if trashed { "trashed" } else { "restored" };
        activity::record(&format!("{kind}.{verb}"), Some(subject.clone()), json!({})).await?;
    }

    // A post comes back from the trash as a draft; "restored" says so already...
    if let Some(status) = status.filter(|_| trashed.is_none()) {
        let (verb, details) = match status {
            Status::Published => ("published", json!({})),
            Status::Scheduled => ("scheduled", json!({ "at": published_at })),
            Status::Draft => ("unpublished", json!({})),
        };
        activity::record(&format!("{kind}.{verb}"), Some(subject.clone()), details).await?;
    }

    // The date belongs to publishing when the status changes with it, and is an edit when only the date moves...
    let mut skip = vec!["search_text", "deleted_at", "status"];
    if status.is_some() {
        skip.push("published_at");
    }

    activity::record_changes(&format!("{kind}.updated"), subject, &changed(columns, &skip)).await
}

#[listener]
pub async fn api_token_created(event: Event<Created<ApiToken>>) -> laravel::Result<()> {
    let details = json!({ "access": event.model.access });

    activity::record("api_token.created", Some(Subject::from(&event.model)), details).await
}

/// Names the owner when someone else, an admin, revokes it...
#[listener]
pub async fn api_token_revoked(event: Event<Deleted<ApiToken>>) -> laravel::Result<()> {
    let owner = event.model.user_id;
    let details = match activity::source().user {
        Some((id, _)) if id != owner => json!({ "owner": User::find(owner).await?.map(|user| user.name) }),
        _ => json!({}),
    };

    activity::record("api_token.revoked", Some(Subject::from(&event.model)), details).await
}

#[listener]
pub async fn user_created(event: Event<Created<User>>) -> laravel::Result<()> {
    activity::record(
        "user.created",
        Some(Subject::from(&event.model)),
        json!({ "role": event.model.role }),
    )
    .await
}

#[listener]
pub async fn user_updated(event: Event<Updated<User>>) -> laravel::Result<()> {
    let changes = &event.changes;
    let subject = Subject::from(&event.model);

    if changes.has(User::role) {
        let details = json!({ "from": changes.old(User::role), "to": changes.new(User::role) });
        activity::record("user.role_changed", Some(subject.clone()), details).await?;
    }

    // Signing in rehashes a password whose bcrypt cost is out of date; that request has no author yet, and the
    // password stays the same...
    if changes.has(User::password) && activity::source().user.is_some() {
        activity::record("user.password_changed", Some(subject.clone()), json!({})).await?;
    }

    if changes.has(User::two_factor_confirmed_at) {
        let action = if event.model.two_factor_confirmed_at.is_some() {
            "user.two_factor_enabled"
        } else {
            "user.two_factor_disabled"
        };
        activity::record(action, Some(subject.clone()), json!({})).await?;
    } else if changes.has(User::two_factor_recovery_codes) && event.model.has_two_factor() {
        activity::record("user.recovery_codes_regenerated", Some(subject.clone()), json!({})).await?;
    }

    let fields = changed(
        changes.columns(),
        &[
            "role",
            "password",
            "remember_token",
            "two_factor_secret",
            "two_factor_recovery_codes",
            "two_factor_confirmed_at",
            "two_factor_last_step",
        ],
    );
    activity::record_changes("user.updated", subject, &fields).await
}

#[listener]
pub async fn user_deleted(event: Event<Deleted<User>>) -> laravel::Result<()> {
    activity::record("user.deleted", Some(Subject::from(&event.model)), json!({})).await
}

#[listener]
pub async fn signed_in(event: Event<LoggedIn<User>>) -> laravel::Result<()> {
    let details = if event.remember {
        json!({ "remembered": true })
    } else {
        json!({})
    };

    activity::record_as(&event.user, "login.succeeded", None, details).await
}

#[listener]
pub async fn sign_in_failed(event: Event<LoginFailed<User>>) -> laravel::Result<()> {
    activity::record(
        "login.failed",
        event.user.as_ref().map(Subject::from),
        json!({ "login": event.login }),
    )
    .await
}

#[listener]
pub async fn sign_in_throttled(event: Event<LoginThrottled>) -> laravel::Result<()> {
    activity::record("login.throttled", None, json!({ "login": event.login })).await
}

#[listener]
pub async fn signed_out(event: Event<LoggedOut<User>>) -> laravel::Result<()> {
    activity::record_as(&event.user, "logout", None, json!({})).await
}

fn changed(columns: impl Iterator<Item = &'static str>, skip: &[&str]) -> Vec<&'static str> {
    columns
        .filter(|column| !BOOKKEEPING.contains(column) && !skip.contains(column))
        .collect()
}
