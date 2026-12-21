//! The content of posts and pages: a document of blocks, as AnvilPress stores it. A plugin may return a changed
//! document from `post.saving` or `page.saving`; AnvilPress checks and cleans it like one from the editor.

use serde::{Deserialize, Serialize};

/// The version of the document format...
pub const DOCUMENT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub version: u32,
    pub blocks: Vec<Block>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            version: DOCUMENT_VERSION,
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

/// Text inside a block is a little HTML: `strong`, `em`, `code`, `a href` and `br`; anything else is removed when
/// AnvilPress saves it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Paragraph {
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heading {
    /// 2 to 4: the title is the page's only `h1`...
    pub level: u8,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct List {
    pub ordered: bool,
    pub items: Vec<ListItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListItem {
    pub text: String,
    /// A nested list of the same kind under this item...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ListItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quote {
    pub text: String,
    #[serde(default)]
    pub citation: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Code {
    /// Plain text...
    pub code: String,
    #[serde(default)]
    pub language: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Separator {}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Image {
    /// The media library's file the image came from, if any...
    #[serde(default)]
    pub media_id: Option<u64>,
    /// An `https://` address, or a path on the site such as `/media-sizes/medium/…`...
    pub url: String,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

/// A block a plugin renders: which plugin, which of its blocks, and the attributes its form set...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginBlock {
    pub plugin: String,
    pub name: String,
    #[serde(default)]
    pub attrs: serde_json::Map<String, serde_json::Value>,
}

/// Markdown that has no block of its own (tables, raw HTML), from posts written before blocks...
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Classic {
    pub markdown: String,
}

impl Document {
    /// The document's words without markup, roughly as AnvilPress makes descriptions from it...
    pub fn plain_text(&self) -> String {
        fn strip(html: &str, text: &mut String) {
            let mut in_tag = false;
            for character in html.chars() {
                match character {
                    '<' => in_tag = true,
                    '>' if in_tag => {
                        in_tag = false;
                        text.push(' ');
                    }
                    _ if !in_tag => text.push(character),
                    _ => {}
                }
            }
            text.push(' ');
        }
        fn items(list: &[ListItem], text: &mut String) {
            for item in list {
                strip(&item.text, text);
                items(&item.items, text);
            }
        }

        let mut text = String::new();
        for block in &self.blocks {
            match block {
                Block::Paragraph(Paragraph { text: html }) | Block::Heading(Heading { text: html, .. }) => {
                    strip(html, &mut text);
                }
                Block::List(list) => items(&list.items, &mut text),
                Block::Quote(quote) => {
                    strip(&quote.text, &mut text);
                    strip(&quote.citation, &mut text);
                }
                Block::Code(code) => {
                    text.push_str(&code.code);
                    text.push(' ');
                }
                Block::Classic(classic) => strip(&classic.markdown, &mut text),
                Block::Separator(_) | Block::Image(_) | Block::Plugin(_) => {}
            }
        }

        text.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&nbsp;", " ")
            .replace("&amp;", "&")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
}
