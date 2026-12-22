//! "5 min read" above a post's text: a filter, a setting, a panel in the editor and a column in the list of posts.

use std::collections::BTreeMap;

use anvilpress_plugin::Meta;
use anvilpress_plugin::prelude::*;

// The place above a post's content. Other plugins may have put something there already, so add to it...
filter!(post_before_content, |html, post| {
    if hidden(&post.meta) {
        return Ok(html);
    }
    let minutes = minutes(&post.content, words_per_minute()?);

    Ok(format!(r#"{html}<p class="reading-time">{minutes} min read</p>"#))
});

// One call for the whole list. Drafts have no cell: a plugin reads only what the site shows...
list_column!(|request| {
    use admin::{Cell, Column, Tone};

    let words_per_minute = words_per_minute()?;
    let mut cells = BTreeMap::new();
    for row in &request.rows {
        if hidden(&row.meta) {
            cells.insert(row.id, Cell::badge("Hidden", Tone::Neutral));
        } else if let Some(post) = content::post(row.id)? {
            let minutes = minutes(&post.content, words_per_minute);
            cells.insert(row.id, Cell::text(format!("{minutes} min")));
        }
    }

    Ok(Column { cells })
});

/// Whether the author ticked the box in the post's panel...
fn hidden(meta: &Meta) -> bool {
    meta.get("hidden").and_then(|hidden| hidden.as_bool()).unwrap_or(false)
}

fn words_per_minute() -> Result<f64> {
    Ok(settings::get("words_per_minute")?.unwrap_or(200.0))
}

/// Whole minutes, and never none. Punctuation on its own, such as Markdown's `##`, isn't a word...
fn minutes(document: &Document, words_per_minute: f64) -> u64 {
    let text = document.plain_text();
    let words = text
        .split_whitespace()
        .filter(|word| word.contains(char::is_alphanumeric))
        .count();

    (words as f64 / words_per_minute).ceil().max(1.0) as u64
}
