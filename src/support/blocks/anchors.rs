//! Ids for headings, so a table of contents or a shared link can lead to one: the heading's text as a slug, unique in
//! its document. They start with `h-`, as WordPress's do, which keeps a heading called "Content" apart from the
//! theme's own `id="content"`.

use std::collections::HashSet;

use anvilpress_plugin_api::Anchor;
use laravel::prelude::*;

/// Longer headings are cut to this many characters in their id...
const MAX_SLUG: usize = 80;

/// The ids given out in one document...
#[derive(Default)]
pub struct Ids(HashSet<String>);

impl Ids {
    /// An id no heading before had; none for a heading without words...
    pub fn next(&mut self, text: &str) -> Option<String> {
        if text.is_empty() {
            return None;
        }
        let slug: String = text.slug().chars().take(MAX_SLUG).collect();
        let base = match slug.trim_end_matches('-') {
            "" => "h-section".to_owned(),
            slug => format!("h-{slug}"),
        };
        let mut id = base.clone();
        let mut number = 2;
        while !self.0.insert(id.clone()) {
            id = format!("{base}-{number}");
            number += 1;
        }

        Some(id)
    }
}

/// Gives the headings in `html` ids and returns them in order. `html` must come from `ammonia`: every `<` outside a
/// quoted attribute opens a tag, and headings have no ids yet. `words` reads a heading's HTML as text.
pub fn add(html: &str, ids: &mut Ids, words: impl Fn(&str) -> String) -> (String, Vec<Anchor>) {
    let mut output = String::with_capacity(html.len());
    let mut anchors = Vec::new();
    let mut copied = 0;
    let mut position = 0;

    while let Some(start) = html[position..].find('<').map(|found| position + found) {
        let end = tag_end(html, start);
        position = end;
        let Some(level) = heading_level(&html[start..end]) else {
            continue;
        };
        let rest = &html[end..];
        let inside = &rest[..rest.find(&format!("</h{level}>")).unwrap_or(rest.len())];
        let text = words(inside);
        if let Some(id) = ids.next(&text) {
            let name_end = start + "<h2".len();
            output.push_str(&html[copied..name_end]);
            // A slug is letters, digits and hyphens, so it needs no escaping...
            output.push_str(&format!(r#" id="{id}""#));
            copied = name_end;
            anchors.push(Anchor { id, level, text });
        }
    }
    output.push_str(&html[copied..]);

    (output, anchors)
}

/// Where the tag that starts at `start` ends, past any `>` in its quoted attributes...
fn tag_end(html: &str, start: usize) -> usize {
    let mut quoted = false;
    for (offset, byte) in html.as_bytes()[start..].iter().enumerate() {
        match byte {
            b'"' => quoted = !quoted,
            b'>' if !quoted => return start + offset + 1,
            _ => {}
        }
    }

    html.len()
}

fn heading_level(tag: &str) -> Option<u8> {
    match tag.as_bytes() {
        [b'<', b'h', level @ b'1'..=b'6', b'>' | b' ', ..] => Some(level - b'0'),
        _ => None,
    }
}
