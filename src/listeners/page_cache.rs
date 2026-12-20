//! Any change to what the public site shows retires the cached pages. Model events catch every place that saves a
//! model, now and later; writes that skip them (bulk updates, settings, pivot syncs) call `page_cache::flush` themselves.

use laravel::event::{Event, listener};
use laravel::model::{Created, Deleted, Updated};

use crate::models::{Category, Media, MediaFolder, Menu, MenuItem, Page, Post, Tag, User};
use crate::support::page_cache;

macro_rules! flush_on_changes {
    ($($model:ty => $created:ident, $updated:ident, $deleted:ident;)*) => {
        $(
            #[listener]
            pub async fn $created(_: Event<Created<$model>>) -> laravel::Result<()> {
                page_cache::flush().await
            }

            #[listener]
            pub async fn $updated(_: Event<Updated<$model>>) -> laravel::Result<()> {
                page_cache::flush().await
            }

            #[listener]
            pub async fn $deleted(_: Event<Deleted<$model>>) -> laravel::Result<()> {
                page_cache::flush().await
            }
        )*
    };
}

flush_on_changes! {
    Post => post_created, post_updated, post_deleted;
    Page => page_created, page_updated, page_deleted;
    Category => category_created, category_updated, category_deleted;
    Tag => tag_created, tag_updated, tag_deleted;
    Media => media_created, media_updated, media_deleted;
    MediaFolder => media_folder_created, media_folder_updated, media_folder_deleted;
    Menu => menu_created, menu_updated, menu_deleted;
    MenuItem => menu_item_created, menu_item_updated, menu_item_deleted;
    User => user_created, user_updated, user_deleted;
}
