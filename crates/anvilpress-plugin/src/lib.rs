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
    API_VERSION, Block, BlockRequest, Destination, Document, Entry, Excerpting, Kind, MediaFile, MetaTag, PageDraft,
    PluginBlock, PostDraft, PublicPage, Rejection, Rendering, Saving, ShortcodeRequest, Status, hooks,
};

pub mod content;
mod host;
pub mod http;
pub mod log;
pub mod settings;
pub mod storage;

#[doc(hidden)]
pub mod __private;

/// What a handler returns when it fails: any error converts into it with `?`. A plugin's failed call is skipped and
/// logged by AnvilPress; too many in a row turn the plugin off.
pub type Error = extism_pdk::Error;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Refuses the save a `post.saving` or `page.saving` handler was given: the editor shows `message` on `field`
/// (`title`, `slug`, `excerpt` or `content`). Return it as the handler's error: `return Err(reject(…))`.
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

pub mod prelude {
    pub use crate::{
        Document, Entry, Error, Kind, MediaFile, MetaTag, Result, Status, action, content, filter, http, log, reject,
        render_block, render_shortcode, settings, storage,
    };
}
