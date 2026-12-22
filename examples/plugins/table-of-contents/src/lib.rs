//! A table of contents: a block for the editor, and `[toc]` for classic blocks. AnvilPress gives every heading an id
//! and tells the plugin which (`headings`), so all that's left is a list of links.

use anvilpress_plugin::prelude::*;
use anvilpress_plugin::{Anchor, Destination};

const DEFAULT_TITLE: &str = "Contents";
const DEFAULT_DEPTH: u8 = 3;

render_block!(|block| {
    let title = block.attrs.get("title").and_then(|title| title.as_str());
    let depth = block.attrs.get("depth").and_then(|depth| depth.as_str());

    Ok(contents(&block.headings, title, depth, block.context.destination))
});

render_shortcode!(|shortcode| {
    let title = shortcode.attrs.get("title").map(String::as_str);
    let depth = shortcode.attrs.get("depth").map(String::as_str);

    Ok(contents(
        &shortcode.headings,
        title,
        depth,
        shortcode.context.destination,
    ))
});

fn contents(headings: &[Anchor], title: Option<&str>, depth: Option<&str>, destination: Destination) -> String {
    // A feed reader shows the text without the page around it, so links into the page lead nowhere...
    if destination == Destination::Feed {
        return String::new();
    }
    let depth = depth.and_then(|depth| depth.parse().ok()).unwrap_or(DEFAULT_DEPTH);
    let headings: Vec<&Anchor> = headings.iter().filter(|heading| heading.level <= depth).collect();
    if headings.is_empty() {
        // The editor shows the block by itself, without the post's headings...
        return match destination {
            Destination::Preview => "<p>The headings of the post will be listed here.</p>".to_owned(),
            _ => String::new(),
        };
    }

    let title = escape(title.unwrap_or(DEFAULT_TITLE));
    format!(
        r#"<nav class="toc" aria-label="{title}"><p class="toc-title">{title}</p>{}</nav>"#,
        list(&headings)
    )
}

/// The headings as a list, those under a heading as a list inside its item...
fn list(headings: &[&Anchor]) -> String {
    let mut html = String::from("<ul>");
    let mut rest = headings;
    while let Some((heading, after)) = rest.split_first() {
        let below = after.iter().take_while(|next| next.level > heading.level).count();
        let (children, next) = after.split_at(below);
        html.push_str(&format!(
            r##"<li><a href="#{}">{}</a>"##,
            escape(&heading.id),
            escape(&heading.text)
        ));
        if !children.is_empty() {
            html.push_str(&list(children));
        }
        html.push_str("</li>");
        rest = next;
    }
    html.push_str("</ul>");

    html
}

/// Text as HTML. AnvilPress removes anything dangerous from what a plugin returns, but a heading such as
/// "Using <b>" would lose its words...
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
