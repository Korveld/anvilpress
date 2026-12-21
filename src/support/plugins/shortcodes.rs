//! Shortcodes in classic blocks, as in WordPress: `[name key="value" flag]`, with content up to `[/name]` when the
//! closing tag is there. Only names a plugin that's on declared are shortcodes; anything else in brackets is text.
//! Code (inline and fenced) is left alone, `[text](url)` and `[text][ref]` stay links, and `[[name]]` writes
//! `[name]` itself.
//!
//! The content of a shortcode is handed to its plugin as written: shortcodes inside it aren't rendered.

use std::collections::BTreeMap;
use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use crate::support::markdown;

/// A document renders at most this many shortcodes; the rest stay text...
pub const MAX_SHORTCODES: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcode {
    /// Where it is in the Markdown, closing tag included...
    pub span: Range<usize>,
    pub name: String,
    pub attrs: BTreeMap<String, String>,
    pub content: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Shortcode(Shortcode),
    /// `[[name …]]`: the brackets inside are written as text...
    Escaped {
        span: Range<usize>,
        text: String,
    },
}

/// The shortcodes of known names in `markdown`, in order, at most [`MAX_SHORTCODES`]...
pub fn find(markdown: &str, known: impl Fn(&str) -> bool) -> Vec<Piece> {
    let code = code_ranges(markdown);
    let in_code = |at: usize| code.iter().any(|range| range.contains(&at));
    let mut pieces = Vec::new();
    let mut at = 0;

    while let Some(offset) = markdown[at..].find('[') {
        let start = at + offset;
        if pieces.len() >= MAX_SHORTCODES {
            break;
        }
        if in_code(start) {
            at = start + 1;
            continue;
        }

        if markdown[start..].starts_with("[[")
            && let Some(tag) = open_tag(markdown, start + 1)
            && known(&tag.name)
            && markdown[tag.end..].starts_with(']')
        {
            pieces.push(Piece::Escaped {
                span: start..tag.end + 1,
                text: markdown[start + 1..tag.end].to_owned(),
            });
            at = tag.end + 1;
            continue;
        }

        let Some(tag) = open_tag(markdown, start).filter(|tag| known(&tag.name)) else {
            at = start + 1;
            continue;
        };
        // `[name](url)` and `[name][ref]` are links...
        if markdown[tag.end..].starts_with(['(', '[']) {
            at = tag.end;
            continue;
        }

        let closing = format!("[/{}]", tag.name);
        let (content, end) = match tag.self_closing {
            true => (None, tag.end),
            false => match markdown[tag.end..].find(&closing) {
                Some(offset) if !in_code(tag.end + offset) => {
                    let close = tag.end + offset;
                    (Some(markdown[tag.end..close].to_owned()), close + closing.len())
                }
                _ => (None, tag.end),
            },
        };
        pieces.push(Piece::Shortcode(Shortcode {
            span: start..end,
            name: tag.name,
            attrs: tag.attrs,
            content,
        }));
        at = end;
    }

    pieces
}

struct OpenTag {
    name: String,
    attrs: BTreeMap<String, String>,
    self_closing: bool,
    /// Just past the closing `]`...
    end: usize,
}

/// `[name attrs]` or `[name attrs /]` at `start`, or nothing when it isn't one: a bad name, an unclosed quote, a
/// line break or no `]`...
fn open_tag(markdown: &str, start: usize) -> Option<OpenTag> {
    let rest = markdown.get(start + 1..)?;
    let close = rest.find(']')?;
    let inside = &rest[..close];
    if inside.contains(['\n', '[']) {
        return None;
    }

    let name_end = inside
        .find(|character: char| {
            !(character.is_ascii_lowercase() || character.is_ascii_digit() || "-_".contains(character))
        })
        .unwrap_or(inside.len());
    let name = &inside[..name_end];
    if name.is_empty() || !name.starts_with(|first: char| first.is_ascii_lowercase()) {
        return None;
    }

    let mut attributes = inside[name_end..].trim();
    if !attributes.is_empty() && !inside[name_end..].starts_with(char::is_whitespace) {
        return None;
    }
    let self_closing = attributes.ends_with('/');
    if self_closing {
        attributes = attributes[..attributes.len() - 1].trim_end();
    }

    Some(OpenTag {
        name: name.to_owned(),
        attrs: parse_attributes(attributes)?,
        self_closing,
        end: start + 1 + close + 1,
    })
}

/// `key="value" key='value' key=value flag`; a flag is `""`. An unclosed quote makes it no shortcode at all...
fn parse_attributes(mut text: &str) -> Option<BTreeMap<String, String>> {
    let mut attrs = BTreeMap::new();

    loop {
        text = text.trim_start();
        if text.is_empty() {
            return Some(attrs);
        }
        let key_end = text
            .find(|character: char| !(character.is_ascii_alphanumeric() || "-_".contains(character)))
            .unwrap_or(text.len());
        if key_end == 0 {
            return None;
        }
        let key = text[..key_end].to_ascii_lowercase();
        text = &text[key_end..];

        if let Some(after) = text.strip_prefix('=') {
            let (value, rest) = match after.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let closing = after[1..].find(quote)?;
                    (&after[1..1 + closing], &after[1 + closing + 1..])
                }
                _ => {
                    let end = after.find(char::is_whitespace).unwrap_or(after.len());
                    (&after[..end], &after[end..])
                }
            };
            attrs.insert(key, value.to_owned());
            text = rest;
        } else {
            attrs.insert(key, String::new());
        }
    }
}

/// Where inline code and code blocks are in the Markdown...
fn code_ranges(source: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut block_start = None;

    for (event, range) in Parser::new_ext(source, markdown::OPTIONS).into_offset_iter() {
        match event {
            Event::Code(_) => ranges.push(range),
            Event::Start(Tag::CodeBlock(_)) => block_start = Some(range.start),
            Event::End(TagEnd::CodeBlock) => {
                if let Some(start) = block_start.take() {
                    ranges.push(start..range.end);
                }
            }
            _ => {}
        }
    }

    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcodes(markdown: &str) -> Vec<Piece> {
        find(markdown, |name| ["toc", "note", "gallery", "x-y"].contains(&name))
    }

    fn one(markdown: &str) -> Shortcode {
        match shortcodes(markdown).as_slice() {
            [Piece::Shortcode(shortcode)] => shortcode.clone(),
            other => panic!("{markdown}: {other:?}"),
        }
    }

    #[test]
    fn attributes_are_read_in_any_quoting() {
        let found = one(r#"Before [toc title="On this page" depth='3' plain=yes numbered] after"#);

        assert_eq!(found.name, "toc");
        assert_eq!(
            found.attrs,
            BTreeMap::from([
                ("depth".to_owned(), "3".to_owned()),
                ("numbered".to_owned(), String::new()),
                ("plain".to_owned(), "yes".to_owned()),
                ("title".to_owned(), "On this page".to_owned()),
            ])
        );
        assert_eq!(found.content, None);
        assert_eq!(
            &r#"Before [toc title="On this page" depth='3' plain=yes numbered] after"#[found.span],
            r#"[toc title="On this page" depth='3' plain=yes numbered]"#
        );

        // A quote of one kind inside the other...
        assert_eq!(one(r#"[note title='Say "hi"']"#).attrs["title"], r#"Say "hi""#);
    }

    #[test]
    fn content_runs_to_the_first_closing_tag() {
        let found = one("[note kind=tip]Some **bold** [toc] text[/note] and more");
        assert_eq!(found.content.as_deref(), Some("Some **bold** [toc] text"));
        assert_eq!(found.span, 0.."[note kind=tip]Some **bold** [toc] text[/note]".len());

        // Nested shortcodes of the same name: the first closing tag ends the outer one, as in WordPress...
        let found = one("[note]a [note]b[/note] c[/note]");
        assert_eq!(found.content.as_deref(), Some("a [note]b"));

        assert_eq!(one("[gallery /]").content, None);
        assert_eq!(one("[note]no closing tag").content, None);
    }

    #[test]
    fn what_isnt_a_known_shortcode_stays_text() {
        for markdown in [
            "[unknown]",
            "[toc](https://example.com)",
            "[toc][reference]",
            "`[toc]` in code",
            "```\n[toc]\n```",
            "    [toc] indented code",
            r#"[toc title="unclosed]"#,
            "[toc\n]",
            "[Toc]",
            "[toc=1]",
            "[]",
        ] {
            assert_eq!(shortcodes(markdown), vec![], "{markdown}");
        }
    }

    #[test]
    fn double_brackets_write_a_shortcode_as_text() {
        assert_eq!(
            shortcodes("Write [[toc depth=2]] to get one."),
            vec![Piece::Escaped {
                span: 6.."Write [[toc depth=2]]".len(),
                text: "[toc depth=2]".to_owned(),
            }]
        );
        assert_eq!(shortcodes("[[unknown]]"), vec![]);
    }

    #[test]
    fn several_shortcodes_and_hyphenated_names_are_found() {
        let pieces = shortcodes("[toc]\n\nText [x-y a=1] and [note]n[/note].");
        let names: Vec<&str> = pieces
            .iter()
            .map(|piece| match piece {
                Piece::Shortcode(shortcode) => shortcode.name.as_str(),
                Piece::Escaped { .. } => "escaped",
            })
            .collect();
        assert_eq!(names, ["toc", "x-y", "note"]);
    }

    #[test]
    fn a_document_renders_a_limited_number() {
        let markdown = "[toc] ".repeat(MAX_SHORTCODES + 10);
        assert_eq!(shortcodes(&markdown).len(), MAX_SHORTCODES);
    }
}
