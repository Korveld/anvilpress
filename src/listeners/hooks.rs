//! The hooks' actions (`support::hooks::catalog`) come from model events, so every place that saves a post, a page or
//! a file tells them, now and later: the editor, publishing, the scheduler and the trash. Model events wait for the
//! transaction to commit, so handlers never hear of a change that was rolled back.

use laravel::event::{Event, listener};
use laravel::model::{Created, Deleted, Updated};

use crate::models::{Media, Page, Post, Status};
use crate::support::hooks::catalog::{
    self, Entry, MediaUploaded, PageDeleted, PagePublished, PageRestored, PageSaved, PageTrashed, PostDeleted,
    PostPublished, PostRestored, PostSaved, PostTrashed,
};
use crate::support::hooks::{self, Action};

#[listener]
pub async fn post_created(event: Event<Created<Post>>) -> laravel::Result<()> {
    let entry = catalog::entry_of_post(&event.model).await?;
    let published = event.model.status == Status::Published;

    tell::<PostSaved, PostPublished, PostTrashed, PostRestored>(entry, Change::created(published)).await
}

#[listener]
pub async fn post_updated(event: Event<Updated<Post>>) -> laravel::Result<()> {
    let changes = &event.changes;
    let change = Change {
        published: changes.has(Post::status) && *changes.new(Post::status) == Status::Published,
        trashed: changes
            .has(Post::deleted_at)
            .then(|| changes.new(Post::deleted_at).is_some()),
    };

    tell::<PostSaved, PostPublished, PostTrashed, PostRestored>(catalog::entry_of_post(&event.model).await?, change)
        .await
}

#[listener]
pub async fn post_deleted(event: Event<Deleted<Post>>) -> laravel::Result<()> {
    hooks::dispatch::<PostDeleted>(&catalog::entry_of_post(&event.model).await?).await
}

#[listener]
pub async fn page_created(event: Event<Created<Page>>) -> laravel::Result<()> {
    let entry = catalog::entry_of_page(&event.model).await?;
    let published = event.model.status == Status::Published;

    tell::<PageSaved, PagePublished, PageTrashed, PageRestored>(entry, Change::created(published)).await
}

#[listener]
pub async fn page_updated(event: Event<Updated<Page>>) -> laravel::Result<()> {
    let changes = &event.changes;
    let change = Change {
        published: changes.has(Page::status) && *changes.new(Page::status) == Status::Published,
        trashed: changes
            .has(Page::deleted_at)
            .then(|| changes.new(Page::deleted_at).is_some()),
    };

    tell::<PageSaved, PagePublished, PageTrashed, PageRestored>(catalog::entry_of_page(&event.model).await?, change)
        .await
}

#[listener]
pub async fn page_deleted(event: Event<Deleted<Page>>) -> laravel::Result<()> {
    hooks::dispatch::<PageDeleted>(&catalog::entry_of_page(&event.model).await?).await
}

#[listener]
pub async fn media_created(event: Event<Created<Media>>) -> laravel::Result<()> {
    hooks::dispatch::<MediaUploaded>(&catalog::media_file(&event.model).await?).await
}

/// What a save did besides changing fields: `published` when the status became published (now, or when the scheduled
/// time came), `trashed` when it went into the trash or came back...
struct Change {
    published: bool,
    trashed: Option<bool>,
}

impl Change {
    fn created(published: bool) -> Self {
        Self {
            published,
            trashed: None,
        }
    }
}

async fn tell<Saved, Published, Trashed, Restored>(entry: Entry, change: Change) -> laravel::Result<()>
where
    Saved: Action<Payload = Entry>,
    Published: Action<Payload = Entry>,
    Trashed: Action<Payload = Entry>,
    Restored: Action<Payload = Entry>,
{
    hooks::dispatch::<Saved>(&entry).await?;

    match change.trashed {
        Some(true) => hooks::dispatch::<Trashed>(&entry).await?,
        Some(false) => hooks::dispatch::<Restored>(&entry).await?,
        None if change.published && entry.url.is_some() => hooks::dispatch::<Published>(&entry).await?,
        None => {}
    }

    Ok(())
}
