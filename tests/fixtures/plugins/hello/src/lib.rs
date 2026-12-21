//! A well-behaved plugin written with the SDK that uses every host function: it greets readers below each post's
//! content (with the greeting from its settings), remembers the last post published in its storage, shows that
//! post's title and a number fetched from `api.example.com` after a post's content, and refuses posts titled
//! "Forbidden".

use anvilpress_plugin::prelude::*;

filter!(content_render, |html, _rendering| {
    let greeting: String = settings::get("greeting")?.unwrap_or_else(|| "Hello".to_owned());

    Ok(format!(r#"{html}<p class="hello">{greeting} from a plugin</p>"#))
});

action!(post_published, |post| {
    storage::set("last_published", &post.id)?;
    log::info(format!("post {} was published", post.id));

    Ok(())
});

filter!(post_after_content, |html, _post| {
    let title = match storage::get::<u64>("last_published")? {
        Some(id) => content::post(id)?.map_or_else(|| "nothing".to_owned(), |post| post.title),
        None => "nothing".to_owned(),
    };
    let readers: serde_json::Value = http::get("https://api.example.com/readers")?.json()?;

    Ok(format!(
        r#"{html}<p class="latest">Latest: {title}; readers: {}</p>"#,
        readers["count"]
    ))
});

filter!(post_saving, |mut draft, saving| {
    if draft.title.trim() == "Forbidden" {
        return Err(reject("title", "Hello doesn't allow that title."));
    }
    if saving.id.is_none() {
        storage::delete("last_published")?;
    }
    draft.excerpt = format!("{} (checked by Hello)", draft.excerpt.trim());

    Ok(draft)
});

// Blocks: a greeting (its name goes in unescaped, so the host's cleaning is what keeps the page safe), and a count of
// the document's headings, which needs the whole document...
render_block!(|block| match block.name.as_str() {
    "greeting" => {
        let name = block.attrs["name"].as_str().unwrap_or_default();
        let times = block.attrs.get("times").and_then(|times| times.as_u64()).unwrap_or(1) as usize;
        Ok(format!(
            r#"<div class="greeting" onclick="steal()">{}<script>alert(1)</script></div>"#,
            format!("Hello, {name}! ").repeat(times).trim_end()
        ))
    }
    "headings" => {
        let count = block
            .document
            .blocks
            .iter()
            .filter(|block| matches!(block, anvilpress_plugin::Block::Heading(_)))
            .count();
        Ok(format!(r#"<p class="headings">{count} headings</p>"#))
    }
    other => Err(Error::msg(format!("Hello has no block {other}"))),
});

// Shortcodes: `[greet name=…]`, `[note]…[/note]` with its content, and `[boom]`, which always fails...
render_shortcode!(|shortcode| match shortcode.name.as_str() {
    "greet" => Ok(format!(
        r#"<span class="greet">Hi, {}</span>"#,
        shortcode.attrs.get("name").map_or("there", String::as_str)
    )),
    "note" => Ok(format!(
        r#"<aside class="note" data-kind="{}">{}</aside>"#,
        shortcode.attrs.get("kind").map_or("", String::as_str),
        shortcode.content.unwrap_or_default()
    )),
    _ => Err(Error::msg("boom")),
});
