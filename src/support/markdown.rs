use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};

/// The Markdown the site understands, the same for rendering, plain text and converting to blocks.
pub const OPTIONS: Options = Options::ENABLE_TABLES.union(Options::ENABLE_STRIKETHROUGH);

/// Renders Markdown to HTML that is safe to show: raw HTML in the source is sanitized, not trusted...
pub fn render(source: &str) -> String {
    let mut unsafe_html = String::with_capacity(source.len() * 3 / 2);
    html::push_html(&mut unsafe_html, Parser::new_ext(source, OPTIONS));

    ammonia::clean(&unsafe_html)
}

/// The words of a Markdown document without markup or raw HTML, for descriptions and excerpts...
pub fn to_plain_text(source: &str) -> String {
    let mut text = String::with_capacity(source.len());

    for event in Parser::new_ext(source, OPTIONS) {
        match event {
            Event::Text(value) | Event::Code(value) => text.push_str(&value),
            Event::SoftBreak
            | Event::HardBreak
            | Event::Start(Tag::List(_))
            | Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::TableCell
                | TagEnd::Table,
            ) => text.push(' '),
            _ => {}
        }
    }

    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{render, to_plain_text};

    #[test]
    fn it_extracts_plain_text() {
        assert_eq!(
            to_plain_text(
                "# Title\n\nSome **bold** `code`.\n\n<script>alert(1)</script>\n\n- one\n  - nested\n- two\n\n\
                 | a | b |\n| - | - |\n| 1 | 2 |\nAfter"
            ),
            "Title Some bold code. one nested two a b 1 2 After"
        );
    }

    #[test]
    fn it_renders_markdown() {
        let html = render(
            "# Title\n\nSome **bold** text and a [link](https://example.com).\n\n| a | b |\n| - | - |\n| 1 | 2 |",
        );

        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains(r#"<a href="https://example.com" rel="noopener noreferrer">link</a>"#));
        assert!(html.contains("<table>"));
    }

    #[test]
    fn it_strips_dangerous_html() {
        let html = render(
            "<script>alert(1)</script>\n\n<img src=x onerror=alert(1)>\n\n[click](javascript:alert(1))\n\n<iframe src=\"https://evil.example\"></iframe>",
        );

        assert!(!html.contains("<script"));
        assert!(!html.contains("onerror"));
        assert!(!html.contains("javascript:"));
        assert!(!html.contains("<iframe"));
    }
}
