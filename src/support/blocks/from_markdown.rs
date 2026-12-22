use std::fmt::Write;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, LinkType, Parser, Tag};

use super::{Block, Classic, Code, Document, Heading, Image, Inline, List, ListItem, Paragraph, Quote, Separator};
use super::{VERSION, escape};
use crate::support::markdown;

/// Markdown with no block of its own (tables, raw HTML, strikethrough, an image inside a list…): the whole top-level
/// element it is in is kept as a classic block, so nothing is lost.
struct Unsupported;

type Converted<T> = Result<T, Unsupported>;

/// Converts a Markdown document into blocks, for posts written before blocks and for Markdown pasted into the editor.
pub fn from_markdown(source: &str) -> Document {
    let (events, ranges): (Vec<_>, Vec<_>) = Parser::new_ext(source, markdown::OPTIONS).into_offset_iter().unzip();
    let mut blocks = Vec::new();
    let mut start = 0;

    while start < events.len() {
        let end = element_end(&events, start);
        let converted = convert(&events[start..=end]).and_then(|converted| {
            converted
                .into_iter()
                .map(|block| block.checked().map_err(|_| Unsupported))
                .collect::<Converted<Vec<_>>>()
        });

        match converted {
            Ok(converted) => blocks.extend(converted),
            Err(Unsupported) => push_classic(&mut blocks, source[ranges[start].clone()].trim_end()),
        }
        start = end + 1;
    }

    Document {
        version: VERSION,
        blocks,
    }
}

fn push_classic(blocks: &mut Vec<Block>, markdown: &str) {
    if let Some(Block::Classic(previous)) = blocks.last_mut() {
        previous.markdown.push_str("\n\n");
        previous.markdown.push_str(markdown);
    } else {
        blocks.push(Block::Classic(Classic {
            markdown: markdown.to_owned(),
        }));
    }
}

/// The index of the event that closes the element starting at `start`; an event without children closes itself.
fn element_end(events: &[Event], start: usize) -> usize {
    let mut depth = 0;

    for (index, event) in events.iter().enumerate().skip(start) {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return index;
        }
    }

    events.len() - 1
}

/// The events between an element's start and end.
fn children<'e, 'a>(events: &'e [Event<'a>]) -> &'e [Event<'a>] {
    &events[1..events.len() - 1]
}

fn convert(events: &[Event]) -> Converted<Vec<Block>> {
    Ok(match &events[0] {
        Event::Rule => vec![Block::Separator(Separator {})],
        Event::Start(Tag::Paragraph) => paragraph(children(events))?,
        Event::Start(Tag::Heading { level, .. }) => {
            let level = match level {
                HeadingLevel::H1 | HeadingLevel::H2 => 2,
                HeadingLevel::H3 => 3,
                _ => 4,
            };
            vec![Block::Heading(Heading {
                level,
                text: inline(children(events))?,
            })]
        }
        Event::Start(Tag::BlockQuote(_)) => vec![Block::Quote(quote(children(events))?)],
        Event::Start(Tag::CodeBlock(kind)) => vec![Block::Code(code(kind, children(events))?)],
        Event::Start(Tag::List(start)) => {
            let ordered = start.is_some();
            vec![Block::List(List {
                ordered,
                items: items(children(events), ordered)?,
            })]
        }
        _ => return Err(Unsupported),
    })
}

/// A paragraph's images become image blocks of their own, splitting the text around them.
fn paragraph(events: &[Event]) -> Converted<Vec<Block>> {
    let mut blocks = Vec::new();
    let mut text_start = 0;
    let mut depth = 0;
    let mut index = 0;

    while index < events.len() {
        match &events[index] {
            Event::Start(Tag::Image { dest_url, .. }) => {
                if depth > 0 {
                    return Err(Unsupported);
                }
                let end = element_end(events, index);
                push_paragraph(&mut blocks, &events[text_start..index])?;
                blocks.push(Block::Image(Image {
                    media_id: None,
                    url: dest_url.to_string(),
                    alt: plain(children(&events[index..=end])),
                    caption: Inline::default(),
                    width: None,
                    height: None,
                }));
                index = end + 1;
                text_start = index;
                continue;
            }
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        index += 1;
    }
    push_paragraph(&mut blocks, &events[text_start..])?;

    Ok(blocks)
}

fn push_paragraph(blocks: &mut Vec<Block>, events: &[Event]) -> Converted<()> {
    let text = inline(events)?;
    if !text.is_empty() {
        blocks.push(Block::Paragraph(Paragraph { text }));
    }
    Ok(())
}

fn quote(events: &[Event]) -> Converted<Quote> {
    let mut paragraphs = Vec::new();
    let mut index = 0;

    while index < events.len() {
        let Event::Start(Tag::Paragraph) = events[index] else {
            return Err(Unsupported);
        };
        let end = element_end(events, index);
        paragraphs.push(inline(children(&events[index..=end]))?.0);
        index = end + 1;
    }

    Ok(Quote {
        text: Inline(paragraphs.join("<br><br>")),
        citation: Inline::default(),
    })
}

fn code(kind: &CodeBlockKind, events: &[Event]) -> Converted<Code> {
    let mut code = String::new();
    for event in events {
        let Event::Text(text) = event else {
            return Err(Unsupported);
        };
        code.push_str(text);
    }
    if code.ends_with('\n') {
        code.pop();
    }

    let language = match kind {
        CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or_default(),
        CodeBlockKind::Indented => "",
    };
    let known = language.len() <= 32
        && language
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+#._-".contains(c));

    Ok(Code {
        code,
        language: if known { language.to_owned() } else { String::new() },
    })
}

fn items(events: &[Event], ordered: bool) -> Converted<Vec<ListItem>> {
    let mut items = Vec::new();
    let mut index = 0;

    while index < events.len() {
        let Event::Start(Tag::Item) = events[index] else {
            return Err(Unsupported);
        };
        let end = element_end(events, index);
        items.push(item(children(&events[index..=end]), ordered)?);
        index = end + 1;
    }

    Ok(items)
}

/// A tight item holds its text directly, a loose one in paragraphs; a nested list must be of the same kind and
/// come last.
fn item(events: &[Event], ordered: bool) -> Converted<ListItem> {
    let mut parts = Vec::new();
    let mut nested = None;
    let mut text_start = 0;
    let mut index = 0;

    while index < events.len() {
        let block = match &events[index] {
            Event::Start(Tag::Paragraph) => Some(None),
            Event::Start(Tag::List(start)) => Some(Some(start.is_some())),
            Event::Start(Tag::Emphasis | Tag::Strong | Tag::Link { .. }) | Event::End(_) => None,
            Event::Start(_) => return Err(Unsupported),
            _ => None,
        };
        let Some(list) = block else {
            index += 1;
            continue;
        };

        if nested.is_some() {
            return Err(Unsupported);
        }
        push_part(&mut parts, &events[text_start..index])?;
        let end = element_end(events, index);
        match list {
            None => parts.push(inline(children(&events[index..=end]))?.0),
            Some(nested_ordered) if nested_ordered == ordered => {
                nested = Some(items(children(&events[index..=end]), ordered)?);
            }
            Some(_) => return Err(Unsupported),
        }
        index = end + 1;
        text_start = index;
    }
    if nested.is_some() && text_start < events.len() {
        return Err(Unsupported);
    }
    push_part(&mut parts, &events[text_start..])?;

    Ok(ListItem {
        text: Inline(parts.join("<br>")),
        items: nested.unwrap_or_default(),
    })
}

fn push_part(parts: &mut Vec<String>, events: &[Event]) -> Converted<()> {
    let text = inline(events)?;
    if !text.is_empty() {
        parts.push(text.0);
    }
    Ok(())
}

/// Inline Markdown as the HTML a block's text allows; it is cleaned afterwards with every block.
fn inline(events: &[Event]) -> Converted<Inline> {
    let mut html = String::new();

    for event in events {
        match event {
            Event::Text(text) => html.push_str(&escape(text)),
            Event::Code(code) => {
                let _ = write!(html, "<code>{}</code>", escape(code));
            }
            Event::SoftBreak => html.push(' '),
            Event::HardBreak => html.push_str("<br>"),
            Event::Start(Tag::Strong) => html.push_str("<strong>"),
            Event::End(pulldown_cmark::TagEnd::Strong) => html.push_str("</strong>"),
            Event::Start(Tag::Emphasis) => html.push_str("<em>"),
            Event::End(pulldown_cmark::TagEnd::Emphasis) => html.push_str("</em>"),
            Event::Start(Tag::Link {
                link_type, dest_url, ..
            }) => {
                let href = match link_type {
                    LinkType::Email => format!("mailto:{dest_url}"),
                    _ => dest_url.to_string(),
                };
                let _ = write!(html, r#"<a href="{}">"#, escape(&href));
            }
            Event::End(pulldown_cmark::TagEnd::Link) => html.push_str("</a>"),
            _ => return Err(Unsupported),
        }
    }

    Ok(Inline(html.trim().to_owned()))
}

fn plain(events: &[Event]) -> String {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) | Event::Code(text) => Some(text.as_ref()),
            Event::SoftBreak | Event::HardBreak => Some(" "),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::support::markdown;

    fn blocks(source: &str) -> Vec<Block> {
        from_markdown(source).blocks
    }

    fn paragraph(html: &str) -> Block {
        Block::Paragraph(Paragraph {
            text: Inline(html.into()),
        })
    }

    fn classic(source: &str) -> Block {
        Block::Classic(Classic {
            markdown: source.into(),
        })
    }

    fn item(html: &str, items: Vec<ListItem>) -> ListItem {
        ListItem {
            text: Inline(html.into()),
            items,
        }
    }

    #[test]
    fn it_converts_paragraphs_with_inline_markup() {
        assert_eq!(
            blocks(
                "Some **bold**, *em*, `a < b` and a [link](https://example.com \"title\").\nSame paragraph  \nnew line\n\n\
                 Mail <a@example.com>, site <https://example.com>, [local](/about) and [bad](javascript:alert(1))."
            ),
            vec![
                paragraph(
                    "Some <strong>bold</strong>, <em>em</em>, <code>a &lt; b</code> and a \
                     <a href=\"https://example.com\">link</a>. Same paragraph<br>new line"
                ),
                paragraph(
                    "Mail <a href=\"mailto:a@example.com\">a@example.com</a>, site \
                     <a href=\"https://example.com\">https://example.com</a>, <a href=\"/about\">local</a> and <a>bad</a>."
                ),
            ]
        );
    }

    #[test]
    fn it_converts_headings_to_levels_two_to_four() {
        assert_eq!(
            blocks("# One\n\n## Two\n\n### Three\n\n#### Four\n\n###### Six *em*"),
            [
                (2, "One"),
                (2, "Two"),
                (3, "Three"),
                (4, "Four"),
                (4, "Six <em>em</em>")
            ]
            .map(|(level, text)| Block::Heading(Heading {
                level,
                text: Inline(text.into())
            }))
        );
    }

    #[test]
    fn it_converts_lists() {
        assert_eq!(
            blocks("- one\n  - nested **bold**\n  - nested two\n- two\n\n1. first\n\n   more\n2. second\n\n3) other"),
            vec![
                Block::List(List {
                    ordered: false,
                    items: vec![
                        item(
                            "one",
                            vec![item("nested <strong>bold</strong>", vec![]), item("nested two", vec![])]
                        ),
                        item("two", vec![]),
                    ],
                }),
                Block::List(List {
                    ordered: true,
                    items: vec![item("first<br>more", vec![]), item("second", vec![])]
                }),
                Block::List(List {
                    ordered: true,
                    items: vec![item("other", vec![])]
                }),
            ]
        );
    }

    #[test]
    fn it_converts_quotes_code_and_separators() {
        assert_eq!(
            blocks(
                "> Words of\n> wisdom\n>\n> More\n\n```rust title=x\nfn main() {}\n```\n\n    indented\n\n---\n\n```\"><x>\nraw\n```"
            ),
            vec![
                Block::Quote(Quote {
                    text: Inline("Words of wisdom<br><br>More".into()),
                    citation: Inline::default()
                }),
                Block::Code(Code {
                    code: "fn main() {}".into(),
                    language: "rust".into()
                }),
                Block::Code(Code {
                    code: "indented".into(),
                    language: String::new()
                }),
                Block::Separator(Separator {}),
                Block::Code(Code {
                    code: "raw".into(),
                    language: String::new()
                }),
            ]
        );
    }

    #[test]
    fn images_become_blocks_of_their_own() {
        assert_eq!(
            blocks("![A *cat*](/media-sizes/medium/cat.jpg)\n\nBefore ![dog](/media/dog.png \"title\") after"),
            vec![
                Block::Image(Image {
                    media_id: None,
                    url: "/media-sizes/medium/cat.jpg".into(),
                    alt: "A cat".into(),
                    caption: Inline::default(),
                    width: None,
                    height: None,
                }),
                paragraph("Before"),
                Block::Image(Image {
                    media_id: None,
                    url: "/media/dog.png".into(),
                    alt: "dog".into(),
                    caption: Inline::default(),
                    width: None,
                    height: None,
                }),
                paragraph("after"),
            ]
        );
    }

    #[test]
    fn what_has_no_block_stays_classic() {
        let table = "| a | b |\n| - | - |\n| 1 | 2 |";

        assert_eq!(
            blocks(&format!(
                "Intro\n\n{table}\n\n<div>raw</div>\n\nText ~~struck~~\n\nEnd\n\n- item ![img](/media/a.png)\n\n\
                 1. step\n   - detail\n\n> - quoted list\n\n**![linked](/media/a.png)**\n\n![relative](media/a.png)"
            )),
            vec![
                paragraph("Intro"),
                classic(&format!("{table}\n\n<div>raw</div>\n\nText ~~struck~~")),
                paragraph("End"),
                classic(
                    "- item ![img](/media/a.png)\n\n1. step\n   - detail\n\n> - quoted list\n\n\
                     **![linked](/media/a.png)**\n\n![relative](media/a.png)"
                ),
            ]
        );
    }

    #[test]
    fn an_empty_document_has_no_blocks() {
        assert_eq!(blocks(""), vec![]);
        assert_eq!(blocks("\n\n  \n"), vec![]);
    }

    #[test]
    fn converted_documents_keep_their_words() {
        let source = "# Title\n\nSome **bold** text, `code` and a [link](https://example.com).\n\n\
                      - one\n  - two\n\n> Quote\n\n```rust\nlet x = 1;\n```\n\n---\n\n\
                      | a | b |\n| - | - |\n| 1 | 2 |\n\nTom & Jerry <3";

        let document = from_markdown(source);

        assert_eq!(to_plain_text(&document), markdown::to_plain_text(source));
        assert_eq!(Document::parse(serde_json::to_value(&document).unwrap()), Ok(document));
    }

    #[test]
    fn simple_documents_render_as_before() {
        let source =
            "## Title\n\nSome **bold** and *em* with a [link](https://example.com).\n\n- one\n- two\n\n1. first\n\n---";

        // Headings have ids now, which Markdown alone doesn't give them...
        let before = markdown::render(source)
            .replace('\n', "")
            .replace("<h2>Title", r#"<h2 id="h-title">Title"#);
        let after = render(&from_markdown(source)).replace('\n', "");

        assert_eq!(after, before);
    }
}
