//! The content of posts and pages: a document of blocks, stored as JSON and rendered to HTML on the server, as in
//! Gutenberg. Text inside a block is a small subset of HTML ([`Inline`]); everything the editor sends is checked and
//! cleaned by [`Document::parse`] before it is saved.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use laravel::db;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod anchors;
mod from_markdown;
mod render;

pub use from_markdown::from_markdown;
pub use render::{Placeholders, Rendered, render, render_blocks, to_plain_text};

/// The version of the document format; it changes only with a migration of the stored documents.
pub const VERSION: u32 = 1;

pub const MAX_BLOCKS: usize = 2_000;
pub const MAX_LIST_DEPTH: usize = 5;
pub const MAX_TEXT_LENGTH: usize = 50_000;
pub const MAX_CODE_LENGTH: usize = 100_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
pub struct Document {
    pub version: u32,
    pub blocks: Vec<Block>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            version: VERSION,
            blocks: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum Block {
    Paragraph(Paragraph),
    Heading(Heading),
    List(List),
    Quote(Quote),
    Code(Code),
    Separator(Separator),
    Image(Image),
    Classic(Classic),
    Plugin(PluginBlock),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paragraph {
    pub text: Inline,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heading {
    /// 2 to 4: the post's title is the page's only `h1`.
    pub level: u8,
    pub text: Inline,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct List {
    pub ordered: bool,
    pub items: Vec<ListItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListItem {
    pub text: Inline,
    /// A nested list of the same kind under this item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ListItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    pub text: Inline,
    #[serde(default)]
    pub citation: Inline,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    /// Plain text, escaped when rendered.
    pub code: String,
    #[serde(default)]
    pub language: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Separator {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    /// The library file the image came from; `None` once the file is deleted or for an image from another site.
    #[serde(default)]
    pub media_id: Option<u64>,
    /// Without the domain for files of this site (`/media-sizes/medium/…`), so content survives a change of domain.
    pub url: String,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub caption: Inline,
    /// The library file's own size in pixels: the page reserves the image's shape before it loads, and the editor
    /// knows whether a medium copy exists (only for images larger than it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

/// Markdown that has no block of its own (tables, raw HTML), kept from posts written before blocks and rendered
/// as before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Classic {
    pub markdown: String,
}

/// A block a plugin renders (`support::plugins`): which plugin, which of its blocks, and the attributes its form set.
/// The document keeps it whatever happens to the plugin; while the plugin is off or gone the site shows nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginBlock {
    pub plugin: String,
    pub name: String,
    #[serde(default)]
    pub attrs: serde_json::Map<String, Value>,
}

/// A plugin block's attributes are kept up to this size, as JSON...
pub const MAX_PLUGIN_ATTRS_BYTES: usize = 64 * 1024;

/// Formatted text inside a block: only `strong`, `em`, `code`, `a href` and `br`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Inline(String);

impl Inline {
    /// Keeps the allowed tags and safe link addresses and drops everything else, keeping the text.
    pub fn clean(html: &str) -> Self {
        Self(INLINE_HTML.clean(html).to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The stored text carries no `rel`; the page adds it when it renders the links ([`render`]).
static INLINE_HTML: LazyLock<ammonia::Builder<'static>> = LazyLock::new(|| inline_html(None));

fn inline_html(link_rel: Option<&'static str>) -> ammonia::Builder<'static> {
    let mut builder = ammonia::Builder::empty();
    builder
        .tags(HashSet::from(["strong", "em", "code", "a", "br"]))
        .tag_attributes(HashMap::from([("a", HashSet::from(["href"]))]))
        .generic_attributes(HashSet::new())
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .link_rel(link_rel);
    builder
}

/// Why a document was refused; `block` is the position of the block in the document, from 0.
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum InvalidDocument {
    #[error("The content is not a document of blocks: {0}")]
    Shape(String),
    #[error("The content uses an unknown format version ({0}).")]
    Version(u32),
    #[error("The content has more than {MAX_BLOCKS} blocks.")]
    TooManyBlocks,
    #[error("Block {}: {message}", block + 1)]
    Block { block: usize, message: String },
}

#[derive(Deserialize)]
struct Envelope {
    version: u32,
    blocks: Vec<Value>,
}

impl Document {
    /// Reads a document as the editor sends it, block by block so an error names the block, and cleans the text.
    pub fn parse(value: Value) -> Result<Self, InvalidDocument> {
        let envelope: Envelope =
            serde_json::from_value(value).map_err(|error| InvalidDocument::Shape(error.to_string()))?;

        if envelope.version != VERSION {
            return Err(InvalidDocument::Version(envelope.version));
        }
        if envelope.blocks.len() > MAX_BLOCKS {
            return Err(InvalidDocument::TooManyBlocks);
        }

        let blocks = envelope
            .blocks
            .into_iter()
            .enumerate()
            .map(|(index, value)| {
                serde_json::from_value::<Block>(value)
                    .map_err(|error| error.to_string())
                    .and_then(Block::checked)
                    .map_err(|message| InvalidDocument::Block { block: index, message })
            })
            .collect::<Result<_, _>>()?;

        Ok(Self {
            version: VERSION,
            blocks,
        })
    }
}

impl Block {
    fn checked(self) -> Result<Self, String> {
        Ok(match self {
            Self::Paragraph(Paragraph { text }) => Self::Paragraph(Paragraph { text: text.checked()? }),
            Self::Heading(Heading { level, text }) => {
                if !(2..=4).contains(&level) {
                    return Err("A heading's level must be 2, 3 or 4.".into());
                }
                Self::Heading(Heading {
                    level,
                    text: text.checked()?,
                })
            }
            Self::List(List { ordered, items }) => Self::List(List {
                ordered,
                items: checked_items(items, 1)?,
            }),
            Self::Quote(Quote { text, citation }) => Self::Quote(Quote {
                text: text.checked()?,
                citation: citation.checked()?,
            }),
            Self::Code(Code { code, language }) => {
                if code.len() > MAX_CODE_LENGTH {
                    return Err(format!("The code is longer than {MAX_CODE_LENGTH} characters."));
                }
                if language.len() > 32
                    || !language
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "+#._-".contains(c))
                {
                    return Err("The code's language must be a short name such as rust or c++.".into());
                }
                Self::Code(Code { code, language })
            }
            Self::Separator(separator) => Self::Separator(separator),
            Self::Image(Image {
                media_id,
                url,
                alt,
                caption,
                width,
                height,
            }) => {
                if !is_image_url(&url) {
                    return Err("An image needs an address on this site or an http(s) address.".into());
                }
                if alt.len() > 1_000 {
                    return Err("The image's alt text is longer than 1000 characters.".into());
                }
                if [width, height]
                    .iter()
                    .flatten()
                    .any(|&size| size == 0 || size > 100_000)
                {
                    return Err("The image's size must be between 1 and 100000 pixels.".into());
                }
                Self::Image(Image {
                    media_id,
                    url,
                    alt,
                    caption: caption.checked()?,
                    width,
                    height,
                })
            }
            Self::Classic(Classic { markdown }) => {
                if markdown.len() > MAX_CODE_LENGTH {
                    return Err(format!(
                        "The classic block is longer than {MAX_CODE_LENGTH} characters."
                    ));
                }
                Self::Classic(Classic { markdown })
            }
            Self::Plugin(block) => {
                if !is_name(&block.plugin, b'-') || !is_name(&block.name, b'_') {
                    return Err(
                        "A plugin's block names its plugin and block in lowercase letters, digits and - or _.".into(),
                    );
                }
                if Value::Object(block.attrs.clone()).to_string().len() > MAX_PLUGIN_ATTRS_BYTES {
                    return Err(format!(
                        "A plugin block's attributes take more than {MAX_PLUGIN_ATTRS_BYTES} bytes."
                    ));
                }
                Self::Plugin(block)
            }
        })
    }
}

impl Inline {
    fn checked(self) -> Result<Self, String> {
        if self.0.len() > MAX_TEXT_LENGTH {
            return Err(format!("The text is longer than {MAX_TEXT_LENGTH} characters."));
        }
        Ok(Self::clean(&self.0))
    }
}

fn checked_items(items: Vec<ListItem>, depth: usize) -> Result<Vec<ListItem>, String> {
    if depth > MAX_LIST_DEPTH {
        return Err(format!("A list can be nested at most {MAX_LIST_DEPTH} levels deep."));
    }
    items
        .into_iter()
        .map(|item| {
            Ok(ListItem {
                text: item.text.checked()?,
                items: checked_items(item.items, depth + 1)?,
            })
        })
        .collect()
}

/// A plugin's slug (with `-`) or a block's name (with `_`): lowercase, starting with a letter, up to 64 characters...
fn is_name(name: &str, separator: u8) -> bool {
    name.len() <= 64
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == separator)
}

fn is_image_url(url: &str) -> bool {
    let site_path = url.starts_with('/') && !url.starts_with("//");
    let web = url.starts_with("https://") || url.starts_with("http://");

    (site_path || web) && url.len() <= 2_048 && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn parse_blocks(blocks: Value) -> Result<Vec<Block>, InvalidDocument> {
        Document::parse(json!({ "version": 1, "blocks": blocks })).map(|document| document.blocks)
    }

    #[test]
    fn it_reads_every_kind_of_block() {
        let blocks = parse_blocks(json!([
            { "type": "paragraph", "data": { "text": "Some <strong>bold</strong> text" } },
            { "type": "heading", "data": { "level": 2, "text": "Title" } },
            { "type": "list", "data": { "ordered": false, "items": [
                { "text": "one", "items": [{ "text": "nested" }] },
                { "text": "two" }
            ] } },
            { "type": "quote", "data": { "text": "Words", "citation": "Someone" } },
            { "type": "code", "data": { "code": "fn main() {}", "language": "rust" } },
            { "type": "separator", "data": {} },
            { "type": "image", "data": { "media_id": 7, "url": "/media-sizes/medium/a.jpg", "alt": "A" } },
            { "type": "classic", "data": { "markdown": "| a |\n| - |\n| 1 |" } }
        ]))
        .unwrap();

        assert_eq!(blocks.len(), 8);
        assert_eq!(
            blocks[2],
            Block::List(List {
                ordered: false,
                items: vec![
                    ListItem {
                        text: Inline("one".into()),
                        items: vec![ListItem {
                            text: Inline("nested".into()),
                            items: vec![]
                        }],
                    },
                    ListItem {
                        text: Inline("two".into()),
                        items: vec![]
                    },
                ],
            })
        );
        assert_eq!(
            blocks[6],
            Block::Image(Image {
                media_id: Some(7),
                url: "/media-sizes/medium/a.jpg".into(),
                alt: "A".into(),
                caption: Inline::default(),
                width: None,
                height: None,
            })
        );
    }

    #[test]
    fn it_writes_the_shape_it_reads() {
        let document = Document {
            version: VERSION,
            blocks: vec![
                Block::Heading(Heading {
                    level: 3,
                    text: Inline("Title".into()),
                }),
                Block::Separator(Separator {}),
            ],
        };

        let value = serde_json::to_value(&document).unwrap();

        assert_eq!(
            value,
            json!({ "version": 1, "blocks": [
                { "type": "heading", "data": { "level": 3, "text": "Title" } },
                { "type": "separator", "data": {} }
            ] })
        );
        assert_eq!(Document::parse(value), Ok(document));
    }

    #[test]
    fn it_keeps_only_the_allowed_inline_html() {
        let text = r#"<b>b</b> <strong class="x" onclick="alert(1)">s</strong> <em>e</em> <code>c</code><br>
            <a href="https://example.com" target="_blank">web</a> <a href="/about">site</a>
            <a href="mailto:a@example.com">mail</a> <a href="javascript:alert(1)">js</a>
            <script>alert(1)</script><span style="color:red">span</span><img src=x onerror=alert(1)>"#;

        let blocks = parse_blocks(json!([{ "type": "paragraph", "data": { "text": text } }])).unwrap();
        let Block::Paragraph(Paragraph { text }) = &blocks[0] else {
            panic!("a paragraph")
        };

        assert_eq!(
            text.as_str(),
            r#"b <strong>s</strong> <em>e</em> <code>c</code><br>
            <a href="https://example.com">web</a> <a href="/about">site</a>
            <a href="mailto:a@example.com">mail</a> <a>js</a>
            span"#
        );
    }

    #[test]
    fn cleaning_twice_changes_nothing() {
        let once = Inline::clean("Tom &amp; Jerry <em>&lt;3</em> <a href=\"/a?b=1&amp;c=2\">x</a>");

        assert_eq!(Inline::clean(once.as_str()), once);
    }

    #[test]
    fn it_cleans_text_inside_lists_quotes_and_captions() {
        let blocks = parse_blocks(json!([
            { "type": "list", "data": { "ordered": true, "items": [
                { "text": "<i>x</i><script>1</script>", "items": [{ "text": "<em onclick=1>y</em>" }] }
            ] } },
            { "type": "quote", "data": { "text": "<u>q</u>", "citation": "<a href=\"javascript:1\">c</a>" } },
            { "type": "image", "data": { "url": "/media/a.png", "caption": "<img src=x>cap" } }
        ]))
        .unwrap();

        let Block::List(list) = &blocks[0] else {
            panic!("a list")
        };
        assert_eq!(list.items[0].text.as_str(), "x");
        assert_eq!(list.items[0].items[0].text.as_str(), "<em>y</em>");

        let Block::Quote(quote) = &blocks[1] else {
            panic!("a quote")
        };
        assert_eq!((quote.text.as_str(), quote.citation.as_str()), ("q", "<a>c</a>"));

        let Block::Image(image) = &blocks[2] else {
            panic!("an image")
        };
        assert_eq!(image.caption.as_str(), "cap");
    }

    #[test]
    fn it_names_the_block_that_is_wrong() {
        let error = parse_blocks(json!([
            { "type": "paragraph", "data": { "text": "fine" } },
            { "type": "heading", "data": { "level": 1, "text": "Title" } }
        ]))
        .unwrap_err();

        assert_eq!(error.to_string(), "Block 2: A heading's level must be 2, 3 or 4.");
    }

    #[test]
    fn it_refuses_what_it_does_not_know() {
        let unknown_type = parse_blocks(json!([{ "type": "video", "data": {} }])).unwrap_err();
        let unknown_field =
            parse_blocks(json!([{ "type": "paragraph", "data": { "text": "x", "style": "red" } }])).unwrap_err();
        let missing_text = parse_blocks(json!([{ "type": "paragraph", "data": {} }])).unwrap_err();

        assert!(matches!(unknown_type, InvalidDocument::Block { block: 0, .. }));
        assert!(matches!(unknown_field, InvalidDocument::Block { block: 0, .. }));
        assert!(matches!(missing_text, InvalidDocument::Block { block: 0, .. }));
        assert!(matches!(
            Document::parse(json!({ "blocks": [] })),
            Err(InvalidDocument::Shape(_))
        ));
        assert!(matches!(Document::parse(json!("text")), Err(InvalidDocument::Shape(_))));
        assert_eq!(
            Document::parse(json!({ "version": 2, "blocks": [] })),
            Err(InvalidDocument::Version(2))
        );
    }

    #[test]
    fn it_refuses_unsafe_image_addresses() {
        for url in [
            "javascript:alert(1)",
            "data:image/png;base64,AAAA",
            "//evil.example/a.png",
            "media/a.png",
            "/a b.png",
            "",
        ] {
            let result = parse_blocks(json!([{ "type": "image", "data": { "url": url } }]));
            assert!(
                matches!(result, Err(InvalidDocument::Block { block: 0, .. })),
                "{url} should be refused"
            );
        }

        for url in ["/media-sizes/medium/a.png", "https://example.com/a.png"] {
            assert!(
                parse_blocks(json!([{ "type": "image", "data": { "url": url } }])).is_ok(),
                "{url}"
            );
        }
    }

    #[test]
    fn image_sizes_are_positive_and_sane() {
        let image = |width: Value| json!([{ "type": "image", "data": { "url": "/media/a.png", "width": width, "height": 10 } }]);

        assert!(parse_blocks(image(json!(4000))).is_ok());
        assert!(parse_blocks(image(json!(0))).is_err());
        assert!(parse_blocks(image(json!(1_000_000))).is_err());
        assert!(parse_blocks(image(json!(-5))).is_err());
    }

    #[test]
    fn it_checks_code_languages_and_limits() {
        assert!(parse_blocks(json!([{ "type": "code", "data": { "code": "x", "language": "c++" } }])).is_ok());
        assert!(parse_blocks(json!([{ "type": "code", "data": { "code": "x", "language": "\"><script>" } }])).is_err());
        assert!(
            parse_blocks(json!([{ "type": "code", "data": { "code": "x".repeat(MAX_CODE_LENGTH + 1) } }])).is_err()
        );
        assert!(
            parse_blocks(json!([{ "type": "paragraph", "data": { "text": "x".repeat(MAX_TEXT_LENGTH + 1) } }]))
                .is_err()
        );

        let separators = vec![json!({ "type": "separator", "data": {} }); MAX_BLOCKS + 1];
        assert_eq!(
            parse_blocks(Value::Array(separators)),
            Err(InvalidDocument::TooManyBlocks)
        );
    }

    #[test]
    fn lists_have_a_depth_limit() {
        let mut item = json!({ "text": "deepest" });
        for _ in 0..MAX_LIST_DEPTH {
            item = json!({ "text": "level", "items": [item] });
        }

        let result = parse_blocks(json!([{ "type": "list", "data": { "ordered": false, "items": [item] } }]));

        assert!(matches!(result, Err(InvalidDocument::Block { block: 0, .. })));
    }
}
