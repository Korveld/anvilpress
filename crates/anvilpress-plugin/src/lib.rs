//! Write [AnvilPress](https://github.com/Korveld/anvilpress) plugins in Rust.
//!
//! A plugin is a WebAssembly module with a `plugin.toml` beside it. For each hook its manifest lists, the module
//! exports a function named after the hook; [`filter!`] and [`action!`] write those exports for you:
//!
//! ```ignore
//! use anvilpress_plugin::prelude::*;
//!
//! // `content.render`: the HTML of a post's or page's content...
//! filter!(content_render, |html, rendering| {
//!     let greeting: String = settings::get("greeting")?.unwrap_or_else(|| "Hello".to_owned());
//!     Ok(format!("{html}<p>{greeting}</p>"))
//! });
//!
//! // `post.published`: a post appeared on the site...
//! action!(post_published, |post| {
//!     storage::set("last_published", &post.id)?;
//!     log::info(format!("{} was published", post.title));
//!     Ok(())
//! });
//! ```
//!
//! Build it for `wasm32-unknown-unknown` as a `cdylib`, and copy `target/wasm32-unknown-unknown/release/{crate}.wasm`
//! to `plugins/{slug}/plugin.wasm` next to its `plugin.toml`. The hooks, the manifest and the limits a plugin runs
//! under are described in AnvilPress's `docs/plugins.md`.

pub use anvilpress_plugin_api as api;
pub use anvilpress_plugin_api::{
    API_VERSION, Anchor, Block, BlockRequest, Destination, Document, Entry, Excerpting, Kind, MediaFile, Meta, MetaTag,
    PageDraft, PluginBlock, PostDraft, PublicPage, Rejection, Rendering, Saving, ShortcodeRequest, Status, admin,
    hooks,
};

pub mod content;
mod host;
pub mod http;
pub mod log;
pub mod settings;
pub mod storage;
pub mod time;

#[doc(hidden)]
pub mod __private;

/// What a handler returns when it fails: any error converts into it with `?`. A plugin's failed call is skipped and
/// logged by AnvilPress; too many in a row turn the plugin off.
pub type Error = extism_pdk::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Refuses the save a `post.saving` or `page.saving` handler was given: the editor shows `message` on `field`
/// (`title`, `slug`, `excerpt` or `content`). From an [`admin_action!`] handler, `field` is one of the action's
/// fields. Return it as the handler's error: `return Err(reject(…))`.
pub fn reject(field: impl Into<String>, message: impl Into<String>) -> Error {
    Error::new(__private::Rejected(Rejection {
        field: field.into(),
        message: message.into(),
    }))
}

/// Exports the handler of a filter: `filter!(content_render, |html, rendering| …)`. The first argument is the hook
/// with `_` for `.` (a module of [`hooks`]); the handler gets the value and its context and returns the value.
#[macro_export]
macro_rules! filter {
    ($hook:ident, $handler:expr $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $hook() -> i32 {
            $crate::__private::filter::<$crate::hooks::$hook::Hook>($handler)
        }
    };
}

/// Exports the handler of an action: `action!(post_published, |post| …)`. The handler gets the payload.
#[macro_export]
macro_rules! action {
    ($hook:ident, $handler:expr $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $hook() -> i32 {
            $crate::__private::action::<$crate::hooks::$hook::Hook>($handler)
        }
    };
}

/// Exports the renderer of the plugin's blocks: `render_block!(|block| …)`. The handler gets a
/// [`api::BlockRequest`] (`block.name` says which of the manifest's blocks) and returns its HTML.
#[macro_export]
macro_rules! render_block {
    ($handler:expr $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn render_block() -> i32 {
            $crate::__private::render::<$crate::api::BlockRequest>($handler)
        }
    };
}

/// Exports the renderer of the plugin's shortcodes: `render_shortcode!(|shortcode| …)`. The handler gets a
/// [`api::ShortcodeRequest`] and returns its HTML.
#[macro_export]
macro_rules! render_shortcode {
    ($handler:expr $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn render_shortcode() -> i32 {
            $crate::__private::render::<$crate::api::ShortcodeRequest>($handler)
        }
    };
}

/// Exports the plugin's admin pages: `admin_page!(|request| …)`. The handler gets an [`admin::PageRequest`]
/// (`request.page` says which of the manifest's pages) and returns an [`admin::Page`] of components.
#[macro_export]
macro_rules! admin_page {
    ($handler:expr $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn admin_page() -> i32 {
            $crate::__private::answer::<$crate::admin::PageRequest, $crate::admin::Page>($handler)
        }
    };
}

/// Exports the actions of the plugin's admin pages: `admin_action!(|request| …)`. The handler gets an
/// [`admin::ActionRequest`] and returns an [`admin::ActionReply`]; [`reject`] puts a message on a field.
#[macro_export]
macro_rules! admin_action {
    ($handler:expr $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn admin_action() -> i32 {
            $crate::__private::admin_action($handler)
        }
    };
}

/// Exports the plugin's dashboard cards: `dashboard_card!(|request| …)`. The handler gets an [`admin::CardRequest`]
/// (`request.card` says which of the manifest's cards) and returns an [`admin::Card`].
#[macro_export]
macro_rules! dashboard_card {
    ($handler:expr $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn dashboard_card() -> i32 {
            $crate::__private::answer::<$crate::admin::CardRequest, $crate::admin::Card>($handler)
        }
    };
}

/// Exports the plugin's columns in the lists of posts and pages: `list_column!(|request| …)`. The handler gets an
/// [`admin::ColumnRequest`] with every row of the list and returns an [`admin::Column`], which
/// [`fill`](admin::ColumnRequest::fill) makes row by row.
#[macro_export]
macro_rules! list_column {
    ($handler:expr $(,)?) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn list_column() -> i32 {
            $crate::__private::answer::<$crate::admin::ColumnRequest, $crate::admin::Column>($handler)
        }
    };
}

pub mod prelude {
    pub use crate::{
        Document, Entry, Error, Kind, MediaFile, MetaTag, Result, Status, action, admin, admin_action, admin_page,
        content, dashboard_card, filter, http, list_column, log, reject, render_block, render_shortcode, settings,
        storage, time,
    };
}
