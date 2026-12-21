use std::collections::HashMap;
use std::fmt::Write;
use std::sync::LazyLock;

use super::{Block, Document, Inline, ListItem, escape, inline_html, is_image_url};
use crate::support::markdown;

/// The text is cleaned again here, not only when saved: documents also come from migrations and older versions.
static RENDERED_INLINE: LazyLock<ammonia::Builder<'static>> =
    LazyLock::new(|| inline_html(Some("noopener noreferrer")));

static NO_TAGS: LazyLock<ammonia::Builder<'static>> = LazyLock::new(ammonia::Builder::empty);

/// The document as HTML for the site and the editor's preview. Empty paragraphs and headings are left out, and so
/// are plugin blocks, which only [`render_with`] can show.
pub fn render(document: &Document) -> String {
    render_with(document, &HashMap::new())
}

/// The document as HTML, with the HTML in `rendered` in place of the blocks at those positions: plugin blocks and
/// classic blocks with shortcodes, which plugins render (`hooks::render_content`) and which must already be clean.
pub fn render_with(document: &Document, rendered: &HashMap<usize, String>) -> String {
    let mut html = String::new();

    for (index, block) in document.blocks.iter().enumerate() {
        let start = html.len();
        match rendered.get(&index) {
            Some(output) => html.push_str(output.trim_end()),
            None => render_block(block, &mut html),
        }
        if html.len() > start {
            html.push('\n');
        }
    }

    html
}

fn render_block(block: &Block, html: &mut String) {
    match block {
        Block::Paragraph(paragraph) if !paragraph.text.is_empty() => {
            let _ = write!(html, "<p>{}</p>", inline(&paragraph.text));
        }
        Block::Heading(heading) if !heading.text.is_empty() => {
            let level = heading.level.clamp(2, 4);
            let _ = write!(html, "<h{level}>{}</h{level}>", inline(&heading.text));
        }
        Block::Paragraph(_) | Block::Heading(_) => {}
        Block::List(list) => render_list(list.ordered, &list.items, html),
        Block::Quote(quote) => {
            let _ = write!(html, "<blockquote><p>{}</p>", inline(&quote.text));
            if !quote.citation.is_empty() {
                let _ = write!(html, "<cite>{}</cite>", inline(&quote.citation));
            }
            html.push_str("</blockquote>");
        }
        Block::Code(code) => {
            html.push_str("<pre><code");
            if !code.language.is_empty() {
                let _ = write!(html, r#" class="language-{}""#, escape(&code.language));
            }
            let _ = write!(html, ">{}</code></pre>", escape(&code.code));
        }
        Block::Separator(_) => html.push_str("<hr>"),
        Block::Image(image) if is_image_url(&image.url) => {
            let _ = write!(
                html,
                r#"<figure><img src="{}" alt="{}""#,
                escape(&image.url),
                escape(&image.alt)
            );
            if let (Some(width), Some(height)) = (image.width, image.height) {
                let _ = write!(html, r#" width="{width}" height="{height}""#);
            }
            html.push_str(r#" loading="lazy">"#);
            if !image.caption.is_empty() {
                let _ = write!(html, "<figcaption>{}</figcaption>", inline(&image.caption));
            }
            html.push_str("</figure>");
        }
        Block::Image(_) => {}
        Block::Classic(classic) => html.push_str(markdown::render(&classic.markdown).trim_end()),
        Block::Plugin(_) => {}
    }
}

fn render_list(ordered: bool, items: &[ListItem], html: &mut String) {
    let tag = if ordered { "ol" } else { "ul" };

    let _ = write!(html, "<{tag}>");
    for item in items {
        let _ = write!(html, "<li>{}", inline(&item.text));
        if !item.items.is_empty() {
            render_list(ordered, &item.items, html);
        }
        html.push_str("</li>");
    }
    let _ = write!(html, "</{tag}>");
}

fn inline(text: &Inline) -> String {
    RENDERED_INLINE.clean(text.as_str()).to_string()
}

/// The words of the document without markup, for descriptions and excerpts. Images and separators have no words.
pub fn to_plain_text(document: &Document) -> String {
    let mut text = String::new();

    for block in &document.blocks {
        match block {
            Block::Paragraph(paragraph) => push_words(&mut text, &plain(&paragraph.text)),
            Block::Heading(heading) => push_words(&mut text, &plain(&heading.text)),
            Block::List(list) => push_items(&mut text, &list.items),
            Block::Quote(quote) => {
                push_words(&mut text, &plain(&quote.text));
                push_words(&mut text, &plain(&quote.citation));
            }
            Block::Code(code) => push_words(&mut text, &code.code),
            Block::Classic(classic) => push_words(&mut text, &markdown::to_plain_text(&classic.markdown)),
            Block::Separator(_) | Block::Image(_) | Block::Plugin(_) => {}
        }
    }

    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn push_items(text: &mut String, items: &[ListItem]) {
    for item in items {
        push_words(text, &plain(&item.text));
        push_items(text, &item.items);
    }
}

fn push_words(text: &mut String, words: &str) {
    text.push_str(words);
    text.push(' ');
}

/// Cleaning gives the text one known serialization, whose only entities are these four.
fn plain(text: &Inline) -> String {
    let html = super::INLINE_HTML.clean(text.as_str()).to_string().replace("<br>", " ");

    NO_TAGS
        .clean(&html)
        .to_string()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::{render, to_plain_text};

    fn document(blocks: Vec<Block>) -> Document {
        Document {
            version: VERSION,
            blocks,
        }
    }

    fn text(html: &str) -> Inline {
        Inline(html.into())
    }

    fn paragraph(html: &str) -> Block {
        Block::Paragraph(Paragraph { text: text(html) })
    }

    fn image(url: &str, alt: &str, caption: &str) -> Block {
        Block::Image(Image {
            media_id: Some(1),
            url: url.into(),
            alt: alt.into(),
            caption: text(caption),
            width: None,
            height: None,
        })
    }

    #[test]
    fn it_renders_text_blocks() {
        let html = render(&document(vec![
            Block::Heading(Heading {
                level: 2,
                text: text("Title"),
            }),
            paragraph("Some <strong>bold</strong>, <em>em</em> and <code>code</code>.<br>Next line"),
            Block::Quote(Quote {
                text: text("Words"),
                citation: text("Someone"),
            }),
            Block::Quote(Quote {
                text: text("Unsigned"),
                citation: Inline::default(),
            }),
            Block::Separator(Separator {}),
        ]));

        assert_eq!(
            html,
            "<h2>Title</h2>\n\
             <p>Some <strong>bold</strong>, <em>em</em> and <code>code</code>.<br>Next line</p>\n\
             <blockquote><p>Words</p><cite>Someone</cite></blockquote>\n\
             <blockquote><p>Unsigned</p></blockquote>\n\
             <hr>\n"
        );
    }

    #[test]
    fn it_renders_nested_lists() {
        let item = |html: &str, items: Vec<ListItem>| ListItem {
            text: text(html),
            items,
        };

        let html = render(&document(vec![
            Block::List(List {
                ordered: false,
                items: vec![item("one", vec![item("nested", vec![])]), item("two", vec![])],
            }),
            Block::List(List {
                ordered: true,
                items: vec![item("first", vec![])],
            }),
        ]));

        assert_eq!(
            html,
            "<ul><li>one<ul><li>nested</li></ul></li><li>two</li></ul>\n<ol><li>first</li></ol>\n"
        );
    }

    #[test]
    fn it_renders_code_as_text() {
        let html = render(&document(vec![
            Block::Code(Code {
                code: "if a < b && c > \"d\" {}\n<script>".into(),
                language: "rust".into(),
            }),
            Block::Code(Code {
                code: "plain".into(),
                language: String::new(),
            }),
        ]));

        assert_eq!(
            html,
            "<pre><code class=\"language-rust\">if a &lt; b &amp;&amp; c &gt; &quot;d&quot; {}\n&lt;script&gt;</code></pre>\n\
             <pre><code>plain</code></pre>\n"
        );
    }

    #[test]
    fn it_renders_images_as_figures() {
        let html = render(&document(vec![
            image("/media-sizes/medium/a.jpg", "A \"cat\" & a dog", "By <em>me</em>"),
            image("/media/b.png", "", ""),
        ]));

        assert_eq!(
            html,
            "<figure><img src=\"/media-sizes/medium/a.jpg\" alt=\"A &quot;cat&quot; &amp; a dog\" loading=\"lazy\">\
             <figcaption>By <em>me</em></figcaption></figure>\n\
             <figure><img src=\"/media/b.png\" alt=\"\" loading=\"lazy\"></figure>\n"
        );
    }

    #[test]
    fn images_reserve_their_shape_when_their_size_is_known() {
        let html = render(&document(vec![Block::Image(Image {
            media_id: Some(3),
            url: "/media-sizes/medium/wide.jpg".into(),
            alt: "Wide".into(),
            caption: Inline::default(),
            width: Some(3000),
            height: Some(1500),
        })]));

        assert_eq!(
            html,
            "<figure><img src=\"/media-sizes/medium/wide.jpg\" alt=\"Wide\" width=\"3000\" height=\"1500\" loading=\"lazy\"></figure>\n"
        );
    }

    #[test]
    fn it_renders_classic_blocks_as_markdown() {
        let html = render(&document(vec![Block::Classic(Classic {
            markdown: "| a | b |\n| - | - |\n| 1 | 2 |\n\n<script>alert(1)</script>".into(),
        })]));

        assert!(html.contains("<table>"));
        assert!(!html.contains("<script"));
    }

    #[test]
    fn links_open_safely() {
        let html = render(&document(vec![paragraph(
            r#"<a href="https://example.com">web</a> <a href="/about">site</a>"#,
        )]));

        assert_eq!(
            html,
            "<p><a href=\"https://example.com\" rel=\"noopener noreferrer\">web</a> \
             <a href=\"/about\" rel=\"noopener noreferrer\">site</a></p>\n"
        );
    }

    #[test]
    fn it_leaves_out_empty_paragraphs_and_headings() {
        let html = render(&document(vec![
            paragraph(""),
            Block::Heading(Heading {
                level: 3,
                text: Inline::default(),
            }),
            paragraph("text"),
        ]));

        assert_eq!(html, "<p>text</p>\n");
        assert_eq!(render(&Document::default()), "");
    }

    /// A stored document normally passed `Document::parse`; these did not, as one from a buggy migration might not.
    #[test]
    fn it_cleans_what_was_never_checked() {
        let html = render(&document(vec![
            paragraph(
                r#"<script>alert(1)</script><img src=x onerror=alert(1)><a href="javascript:alert(1)" onclick="x">js</a>"#,
            ),
            Block::Heading(Heading {
                level: 1,
                text: text("<h1>big</h1>"),
            }),
            Block::Code(Code {
                code: "x".into(),
                language: "\"><script>".into(),
            }),
            image("javascript:alert(1)", "x", ""),
            image("/media/a.png", "\" onerror=\"alert(1)", "<script>1</script>cap"),
            Block::Quote(Quote {
                text: text("<iframe src=x></iframe>q"),
                citation: text("<style>x</style>c"),
            }),
        ]));

        assert!(!html.contains("<script"), "{html}");
        assert!(!html.contains("onerror=alert"), "{html}");
        assert!(!html.contains("javascript:"), "{html}");
        assert!(!html.contains("onclick"), "{html}");
        assert!(!html.contains("<iframe"), "{html}");
        assert!(!html.contains("<style"), "{html}");
        assert!(!html.contains("<h1>"), "{html}");
        assert!(html.contains("<h2>big</h2>"), "{html}");
        assert!(html.contains(r#"alt="&quot; onerror=&quot;alert(1)""#), "{html}");
        assert!(html.contains(r#"class="language-&quot;&gt;&lt;script&gt;""#), "{html}");
    }

    #[test]
    fn it_extracts_plain_text() {
        let text = to_plain_text(&document(vec![
            Block::Heading(Heading {
                level: 2,
                text: text("Title"),
            }),
            paragraph("Tom &amp; Jerry <strong>&lt;3</strong><br>next&nbsp;line <a href=\"/x\">link</a>"),
            Block::List(List {
                ordered: false,
                items: vec![ListItem {
                    text: text("one"),
                    items: vec![ListItem {
                        text: text("two"),
                        items: vec![],
                    }],
                }],
            }),
            Block::Quote(Quote {
                text: text("Quote"),
                citation: text("Author"),
            }),
            Block::Code(Code {
                code: "let x = 1;".into(),
                language: String::new(),
            }),
            image("/media/a.png", "alt words", "caption words"),
            Block::Separator(Separator {}),
            Block::Classic(Classic {
                markdown: "Some **classic** text\n\n<script>alert(1)</script>".into(),
            }),
            paragraph("<script>alert(1)</script>after"),
        ]));

        assert_eq!(
            text,
            "Title Tom & Jerry <3 next line link one two Quote Author let x = 1; Some classic text after"
        );
    }
}
