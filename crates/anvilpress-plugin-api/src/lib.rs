//! The data AnvilPress exchanges with its plugins, shared by AnvilPress itself and by the plugin SDK
//! (`anvilpress-plugin`), so the two never disagree on a shape.
//!
//! - [`hooks`]: every hook of the plugin API, with its value and context (filters) or payload (actions).
//! - The values: [`Entry`] (a post or a page), [`MediaFile`], [`Document`] (content as blocks) and the rest.
//! - [`admin`]: the plugin's own pages in the admin, as components, and their actions.
//! - [`host`]: the requests the host functions take and the answers they give.
//!
//! Everything here is plain data in JSON through `serde`. A change of a name or a shape is a new [`API_VERSION`].

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub mod admin;
mod document;

pub use document::{
    Block, Classic, Code, DOCUMENT_VERSION, Document, Heading, Image, List, ListItem, Paragraph, PluginBlock, Quote,
    Separator,
};

/// The version of the plugin API: the hooks, their data and the host functions. A plugin's manifest names the one it
/// was written for (`api = 1`).
pub const API_VERSION: u32 = 1;

/// A filter: a value handlers may change, and what they're told about where it comes from...
pub trait Filter {
    const NAME: &'static str;

    type Value: Serialize + DeserializeOwned + Send + 'static;
    type Context: Serialize + DeserializeOwned + Send + 'static;
}

/// An action: something that happened, with what handlers are told about it...
pub trait Action {
    const NAME: &'static str;

    type Payload: Serialize + DeserializeOwned + Send + 'static;
}

/// What a filter's handler receives...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FilterInput<V, C> {
    pub value: V,
    pub context: C,
}

/// What an action's handler receives...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionInput<P> {
    pub payload: P,
}

/// What a filter's handler answers: the value, changed or not, or a refusal of the save it belongs to (only
/// `post.saving` and `page.saving` may refuse)...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply<V = serde_json::Value> {
    Value(V),
    Reject(Rejection),
}

/// A refusal, shown on the form's field like any other validation error...
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rejection {
    pub field: String,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Post,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Scheduled,
    Published,
}

/// The values of a plugin's panels in the editor for one post or page, by field, defaults filled in...
pub type Meta = serde_json::Map<String, serde_json::Value>;

/// A post or a page...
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
    /// When it was or will be published, in RFC 3339 (`2026-12-21T09:30:00Z`)...
    pub published_at: Option<String>,
    /// The same moment on the site's clock (`2026-12-21T11:30:00+02:00`), for its day or month as the site shows it...
    #[serde(default)]
    pub published_at_local: Option<String>,
    pub trashed: bool,
    /// The public address, while the site shows the entry...
    pub url: Option<String>,
    pub content: Document,
    /// What the plugin's own panels hold for it (`[[panel]]` in the manifest); other plugins' values aren't here...
    #[serde(default)]
    pub meta: Meta,
}

/// A file in the media library...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaFile {
    pub id: u64,
    pub author_id: u64,
    pub filename: String,
    pub url: String,
    pub mime_type: String,
    /// In bytes...
    pub size: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

/// A post about to be saved from the editor...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PostDraft {
    pub title: String,
    /// The slug asked for; none to make one from the title...
    pub slug: Option<String>,
    pub excerpt: String,
    pub content: Document,
}

/// A page about to be saved from the editor...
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
    /// What the plugin's own panels will hold once it's saved; to read, not to change...
    #[serde(default)]
    pub meta: Meta,
}

/// Where rendered content is going...
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    Site,
    Feed,
    Preview,
}

/// The post or page whose content is rendered; none for the editor's preview of an unsaved document...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rendering {
    pub destination: Destination,
    pub kind: Option<Kind>,
    pub id: Option<u64>,
    /// What the plugin's own panels hold for it (`[[panel]]` in the manifest); other plugins' values aren't here...
    #[serde(default)]
    pub meta: Meta,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Excerpting {
    pub id: u64,
    /// What the plugin's own panels hold for it (`[[panel]]` in the manifest); other plugins' values aren't here...
    #[serde(default)]
    pub meta: Meta,
}

/// A `<meta>` tag for a public page's `<head>`...
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaTag {
    /// A `name`, or an Open Graph `property` such as `og:locale`...
    pub name: String,
    pub content: String,
}

/// The public page being rendered: the kind of page (`front-page`, `home`, `single`, `page`, `category`, `tag`,
/// `search`) and the post, page, category or tag it shows...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PublicPage {
    pub template: String,
    pub id: Option<u64>,
    /// What the plugin's own panels hold for it (`[[panel]]` in the manifest); other plugins' values aren't here...
    #[serde(default)]
    pub meta: Meta,
}

/// The function a plugin exports to render its blocks...
pub const RENDER_BLOCK: &str = "render_block";

/// The function a plugin exports to render its shortcodes...
pub const RENDER_SHORTCODE: &str = "render_shortcode";

/// A heading of a rendered document, and the `id` it has on the page: a link to `#{id}` leads to it. Headings in
/// classic blocks are here too, which a [`Document`] holds only as Markdown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    pub id: String,
    /// 1 to 6; blocks' headings are 2 to 4, and only a classic block may hold the rest...
    pub level: u8,
    /// Its words, without markup...
    pub text: String,
}

/// What `render_block` gets: one of the plugin's blocks in a document being rendered. `attrs` are the block's
/// attributes as its fields declare them, defaults filled in.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockRequest {
    pub name: String,
    pub attrs: serde_json::Map<String, serde_json::Value>,
    /// The whole document the block is in, for blocks that show something of it (a table of contents)...
    pub document: Document,
    /// The document's headings in order, by their ids on the page...
    #[serde(default)]
    pub headings: Vec<Anchor>,
    pub context: Rendering,
}

/// What `render_shortcode` gets: `[name key="value" flag]content[/name]` in a classic block. Attributes are text, as
/// written; a flag without a value is `""`. `content` is the Markdown between the tags, as written (shortcodes in it
/// aren't rendered), or none for a shortcode without a closing tag.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShortcodeRequest {
    pub name: String,
    pub attrs: BTreeMap<String, String>,
    pub content: Option<String>,
    pub document: Document,
    /// The document's headings in order, by their ids on the page...
    #[serde(default)]
    pub headings: Vec<Anchor>,
    pub context: Rendering,
}

/// What `render_block` and `render_shortcode` answer: HTML, which AnvilPress cleans as it cleans hooks' HTML...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rendered {
    pub html: String,
}

/// Every hook, one module each: `hooks::content_render::Hook` is the `content.render` filter, also named
/// `hooks::ContentRender`. A plugin exports a function named like the module for each hook it handles.
pub mod hooks {
    pub use super::{Action, Filter};

    macro_rules! actions {
        ($($(#[$doc:meta])* $module:ident, $alias:ident = $name:literal, $payload:ty;)*) => {
            $(
                $(#[$doc])*
                pub mod $module {
                    pub struct Hook;

                    impl super::Action for Hook {
                        const NAME: &'static str = $name;

                        type Payload = $payload;
                    }
                }

                pub type $alias = $module::Hook;
            )*

            /// The names of every action...
            pub const ACTIONS: &[&str] = &[$($name),*];
        };
    }

    macro_rules! filters {
        ($($(#[$doc:meta])* $module:ident, $alias:ident = $name:literal, $value:ty, $context:ty;)*) => {
            $(
                $(#[$doc])*
                pub mod $module {
                    pub struct Hook;

                    impl super::Filter for Hook {
                        const NAME: &'static str = $name;

                        type Value = $value;
                        type Context = $context;
                    }
                }

                pub type $alias = $module::Hook;
            )*

            /// The names of every filter...
            pub const FILTERS: &[&str] = &[$($name),*];
        };
    }

    actions! {
        /// A post was created or changed in any way, after the change is committed...
        post_saved, PostSaved = "post.saved", crate::Entry;
        /// A post appeared on the site: published now, or its scheduled time came...
        post_published, PostPublished = "post.published", crate::Entry;
        post_trashed, PostTrashed = "post.trashed", crate::Entry;
        /// A post came back from the trash, as a draft...
        post_restored, PostRestored = "post.restored", crate::Entry;
        /// A post was deleted for good; the payload is the post as it was...
        post_deleted, PostDeleted = "post.deleted", crate::Entry;
        page_saved, PageSaved = "page.saved", crate::Entry;
        page_published, PagePublished = "page.published", crate::Entry;
        page_trashed, PageTrashed = "page.trashed", crate::Entry;
        page_restored, PageRestored = "page.restored", crate::Entry;
        page_deleted, PageDeleted = "page.deleted", crate::Entry;
        /// A file was added to the media library...
        media_uploaded, MediaUploaded = "media.uploaded", crate::MediaFile;
    }

    filters! {
        /// A post about to be saved from the editor; may be changed or refused...
        post_saving, PostSaving = "post.saving", crate::PostDraft, crate::Saving;
        /// A page about to be saved from the editor; may be changed or refused...
        page_saving, PageSaving = "page.saving", crate::PageDraft, crate::Saving;
        /// A post's or page's content as HTML, wherever it's shown...
        content_render, ContentRender = "content.render", String, crate::Rendering;
        /// A post's summary as plain text, in lists, the feed and its meta description...
        post_excerpt, PostExcerpt = "post.excerpt", String, crate::Excerpting;
        /// Extra `<meta>` tags for a public page...
        head, HeadMeta = "head", Vec<crate::MetaTag>, crate::PublicPage;
        /// HTML before a post's content, where the theme shows `hook("post.before_content")`...
        post_before_content, PostBeforeContent = "post.before_content", String, crate::Entry;
        post_after_content, PostAfterContent = "post.after_content", String, crate::Entry;
        page_before_content, PageBeforeContent = "page.before_content", String, crate::Entry;
        page_after_content, PageAfterContent = "page.after_content", String, crate::Entry;
    }

    /// Whether `name` is a hook of this version of the API...
    pub fn exists(name: &str) -> bool {
        ACTIONS.contains(&name) || FILTERS.contains(&name)
    }

    /// The function a plugin exports for a hook: its name with `_` for `.`...
    pub fn export_name(name: &str) -> String {
        name.replace('.', "_")
    }
}

/// The host functions' requests and answers. Each host function takes one JSON value and answers
/// `{"ok": …}` or `{"error": "…"}`.
pub mod host {
    use super::*;

    /// The names of the host functions, in the `extism:host/user` module...
    pub const FUNCTIONS: &[&str] = &[
        "log",
        "setting_get",
        "content_get",
        "content_list",
        "storage_get",
        "storage_set",
        "storage_delete",
        "http_fetch",
        "now",
    ];

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Answer<T> {
        Ok(T),
        Error(String),
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Level {
        Debug,
        Info,
        Warn,
        Error,
    }

    /// `log`...
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct LogRequest {
        pub level: Level,
        pub message: String,
    }

    /// `setting_get`, `storage_get` and `storage_delete`...
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct KeyRequest {
        pub key: String,
    }

    /// `storage_set`...
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct StoreRequest {
        pub key: String,
        pub value: serde_json::Value,
    }

    /// `content_get`: a published post or page by id, or a post by slug...
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct ContentRequest {
        pub kind: Kind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub id: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub slug: Option<String>,
    }

    /// `content_list`: a page of the published posts or pages...
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct ListRequest {
        pub kind: Kind,
        /// From 1...
        #[serde(default = "first")]
        pub page: u32,
        /// 1 to 100, or to 20 with `content`...
        #[serde(default = "twenty")]
        pub per_page: u32,
        #[serde(default)]
        pub order: Order,
        /// Whether each comes with its document...
        #[serde(default)]
        pub content: bool,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Order {
        /// The latest published first...
        #[default]
        Newest,
        /// The earliest published first: pages already read stay the same when something new is published...
        Oldest,
    }

    fn first() -> u32 {
        1
    }

    fn twenty() -> u32 {
        20
    }

    impl ListRequest {
        pub fn new(kind: Kind) -> Self {
            Self {
                kind,
                page: first(),
                per_page: twenty(),
                order: Order::default(),
                content: false,
            }
        }

        pub fn page(mut self, page: u32) -> Self {
            self.page = page;
            self
        }

        pub fn per_page(mut self, per_page: u32) -> Self {
            self.per_page = per_page;
            self
        }

        pub fn oldest_first(mut self) -> Self {
            self.order = Order::Oldest;
            self
        }

        pub fn with_content(mut self) -> Self {
            self.content = true;
            self
        }
    }

    /// What `content_list` answers...
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Listing {
        pub items: Vec<Listed>,
        /// How many there are on all pages...
        pub total: u64,
    }

    /// A published post or page in a list...
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct Listed {
        pub kind: Kind,
        pub id: u64,
        pub author_id: u64,
        pub parent_id: Option<u64>,
        pub title: String,
        pub slug: String,
        pub excerpt: Option<String>,
        pub published_at: String,
        /// The same moment on the site's clock...
        pub published_at_local: String,
        pub url: String,
        /// Only when the request asked for it...
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub content: Option<Document>,
        /// What the plugin's own panels hold for it...
        #[serde(default)]
        pub meta: Meta,
    }

    /// `now`: the current moment...
    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Now {
        /// `2026-12-21T09:30:00Z`...
        pub utc: String,
        /// The same moment on the site's clock: `2026-12-21T11:30:00+02:00`...
        pub local: String,
        /// The site's time zone, such as `Europe/Kyiv`...
        pub timezone: String,
    }

    /// `http_fetch`...
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct FetchRequest {
        #[serde(default = "get")]
        pub method: String,
        pub url: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        pub headers: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub body: Option<String>,
    }

    fn get() -> String {
        "GET".to_owned()
    }

    impl FetchRequest {
        pub fn get(url: impl Into<String>) -> Self {
            Self {
                method: get(),
                url: url.into(),
                headers: BTreeMap::new(),
                body: None,
            }
        }
    }

    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct FetchResponse {
        pub status: u16,
        pub headers: BTreeMap<String, String>,
        pub body: String,
    }

    impl FetchResponse {
        /// The body read as JSON...
        pub fn json<T: DeserializeOwned>(&self) -> serde_json::Result<T> {
            serde_json::from_str(&self.body)
        }

        pub fn successful(&self) -> bool {
            (200..300).contains(&self.status)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replies_and_answers_have_their_documented_shapes() {
        assert_eq!(
            serde_json::to_value(Reply::Value(json!("x"))).unwrap(),
            json!({ "value": "x" })
        );
        let rejection = Reply::<()>::Reject(Rejection {
            field: "title".to_owned(),
            message: "No.".to_owned(),
        });
        assert_eq!(
            serde_json::to_value(rejection).unwrap(),
            json!({ "reject": { "field": "title", "message": "No." } })
        );
        assert_eq!(serde_json::to_value(host::Answer::Ok(1)).unwrap(), json!({ "ok": 1 }));
        assert_eq!(
            serde_json::to_value(host::Answer::<()>::Error("down".to_owned())).unwrap(),
            json!({ "error": "down" })
        );
        let request: host::FetchRequest = serde_json::from_value(json!({ "url": "https://example.com" })).unwrap();
        assert_eq!(request.method, "GET");
    }

    #[test]
    fn hooks_are_named_and_exported_as_documented() {
        assert_eq!(<hooks::ContentRender as Filter>::NAME, "content.render");
        assert_eq!(hooks::export_name(hooks::PostAfterContent::NAME), "post_after_content");
        assert!(hooks::exists("media.uploaded") && hooks::exists("head") && !hooks::exists("post.exploded"));
        assert_eq!(hooks::ACTIONS.len() + hooks::FILTERS.len(), 20);
    }

    #[test]
    fn plain_text_has_the_words_only() {
        let document: Document = serde_json::from_value(json!({ "version": 1, "blocks": [
            { "type": "heading", "data": { "level": 2, "text": "Title" } },
            { "type": "paragraph", "data": { "text": "Some <strong>bold</strong> &amp; more." } },
            { "type": "list", "data": { "ordered": false, "items": [{ "text": "one", "items": [{ "text": "two" }] }] } },
            { "type": "separator", "data": {} },
            { "type": "code", "data": { "code": "a < b" } },
        ] }))
        .unwrap();

        assert_eq!(document.plain_text(), "Title Some bold & more. one two a < b");
    }
}
