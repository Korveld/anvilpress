//! A well-behaved plugin written with the SDK that uses every host function: it greets readers below each post's
//! content (with the greeting from its settings), remembers the last post published in its storage, shows that
//! post's title and a number fetched from `api.example.com` after a post's content, and refuses posts titled
//! "Forbidden".

use anvilpress_plugin::prelude::*;

/// The line from the plugin's panel, as HTML...
fn line(meta: &anvilpress_plugin::Meta) -> String {
    match meta.get("line").and_then(|line| line.as_str()) {
        Some(line) => format!(r#"<p class="line">{line}</p>"#),
        None => String::new(),
    }
}

filter!(content_render, |html, rendering| {
    let greeting: String = settings::get("greeting")?.unwrap_or_else(|| "Hello".to_owned());

    Ok(format!(
        r#"{html}<p class="hello">{greeting} from a plugin</p>{}"#,
        line(&rendering.meta)
    ))
});

action!(post_published, |post| {
    storage::set("last_published", &post.id)?;
    if post.meta.contains_key("line") {
        storage::set("published_meta", &post.meta)?;
    }
    log::info(format!("post {} was published", post.id));

    Ok(())
});

filter!(post_after_content, |html, _post| {
    let title = match storage::get::<u64>("last_published")? {
        Some(id) => content::post(id)?.map_or_else(
            || "nothing".to_owned(),
            |post| match post.meta.get("line").and_then(|line| line.as_str()) {
                Some(line) => format!("{} ({line})", post.title),
                None => post.title,
            },
        ),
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
    if saving.meta.get("line").is_some_and(|line| line == "Forbidden") {
        return Err(reject("title", "Hello doesn't allow that line."));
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
        let mood = block.context.meta.get("mood").and_then(|mood| mood.as_str());
        let mood = mood
            .map(|mood| format!(r#"<p class="mood">{mood}</p>"#))
            .unwrap_or_default();
        Ok(format!(r#"<p class="headings">{count} headings</p>{mood}"#))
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

// Admin pages: notes kept in the storage, with every component, and three pages that only say who opened them...
#[derive(serde::Serialize, serde::Deserialize)]
struct Note {
    id: u64,
    text: String,
    kind: String,
    urgent: bool,
}

fn notes() -> Result<Vec<Note>> {
    Ok(storage::get("notes")?.unwrap_or_default())
}

const PER_PAGE: u32 = 2;

admin_page!(|request| {
    use admin::{Button, Cell, Component, Form, Link, Page, Stat, Tab, Table, Tone, Variant};

    if request.page != "notes" {
        return Ok(Page::new([Component::text(format!(
            "{} opened {} as {:?}",
            request.user.name, request.page, request.user.role
        ))]));
    }

    let kind = request.query.get("kind").cloned().unwrap_or_default();
    let all = notes()?;
    let found: Vec<&Note> = all.iter().filter(|note| kind.is_empty() || note.kind == kind).collect();
    let page = request.page_number();
    let mut table = Table::new(["Note", "Kind", "Urgent", ""])
        .empty("No notes yet.")
        .paginate(page, PER_PAGE, found.len() as u64);
    for note in found
        .iter()
        .skip((page as usize - 1) * PER_PAGE as usize)
        .take(PER_PAGE as usize)
    {
        table = table.row([
            Cell::text(&note.text),
            Cell::link(&note.kind, Link::page("notes").query("kind", &note.kind)),
            Cell::badge(
                if note.urgent { "Yes" } else { "No" },
                if note.urgent { Tone::Danger } else { Tone::Neutral },
            ),
            Cell::buttons([Button::action("Delete", "delete")
                .value("id", note.id)
                .variant(Variant::Danger)
                .confirm("Delete this note?", note.text.clone())]),
        ]);
    }

    Ok(Page::new([
        Component::heading(format!("Notes for {}", request.user.name)),
        Component::alert("Everyone who writes here sees them.", Tone::Warning),
        Component::stats([Stat::new("Notes", all.len()).note("Of every kind")]),
        Component::tabs(
            "Kinds",
            [
                Tab::new("All", Link::page("notes"), kind.is_empty()),
                Tab::new("Tasks", Link::page("notes").query("kind", "task"), kind == "task"),
            ],
        ),
        table.into(),
        Form::new("add")
            .title("New note")
            .submit("Add the note")
            .value("stars", 3)
            .hidden("source", "form & page")
            .into(),
        Component::buttons([
            Button::link("Your posts", Link::admin("/admin/posts?status=draft")),
            Button::action("Delete the first", "delete").value("id", 1),
        ]),
    ]))
});

admin_action!(|request| {
    use admin::{ActionReply, Link};

    let mut notes = notes()?;
    match request.action.as_str() {
        "add" => {
            let text = request.data["text"].as_str().unwrap_or_default().to_owned();
            match text.as_str() {
                "Forbidden" => return Err(reject("text", "Hello doesn't allow that note.")),
                "Lost" => return Err(reject("source", "Hello lost the source.")),
                "Broken" => return Err(Error::msg("the notebook burned")),
                _ => {}
            }
            notes.push(Note {
                id: notes.iter().map(|note| note.id).max().unwrap_or(0) + 1,
                text,
                kind: request.data["kind"].as_str().unwrap_or_default().to_owned(),
                urgent: request.data["urgent"] == true,
            });
            storage::set("notes", &notes)?;
            Ok(ActionReply::done("Note added."))
        }
        "count" => {
            let kind = request.data.get("kind").and_then(|kind| kind.as_str());
            let count = notes
                .iter()
                .filter(|note| kind.is_none_or(|kind| note.kind == kind))
                .count();
            Ok(ActionReply::data(
                serde_json::json!({ "notes": count, "for": request.user.name }),
            ))
        }
        // What's published, as the host lists it, and the time...
        "library" => {
            let mut answer = serde_json::json!({ "now": time::now()? });
            for (kind, name) in [(Kind::Post, "posts"), (Kind::Page, "pages")] {
                let mut list = content::ListRequest::new(kind);
                if let Some(per_page) = request.data.get("per_page").and_then(|number| number.as_u64()) {
                    list = list.per_page(per_page as u32).page(2).oldest_first();
                }
                if request.data["content"] == true {
                    list = list.with_content();
                }
                answer[name] = match content::list(&list) {
                    Ok(listing) => serde_json::to_value(listing)?,
                    Err(error) => error.to_string().into(),
                };
            }
            Ok(ActionReply::data(answer))
        }
        "clear" => {
            if notes.is_empty() {
                return Err(Error::msg("the notebook burned"));
            }
            storage::set("notes", &Vec::<Note>::new())?;
            Ok(ActionReply::done("Notes cleared.").to(Link::page("notes")))
        }
        _ => {
            let before = notes.len();
            notes.retain(|note| Some(note.id) != request.data["id"].as_u64());
            if notes.len() == before {
                return Err(reject("id", "That note is gone already."));
            }
            storage::set("notes", &notes)?;
            Ok(ActionReply::done("Note deleted.").to(Link::page("notes").query("kind", "task & idea")))
        }
    }
});

dashboard_card!(|request| {
    use admin::{Button, Card, Cell, Component, Link, Stat, Table, Tone};

    if request.card != "notes" {
        return Ok(Card::new([Component::text(format!("Kept by {}", request.user.name))]));
    }
    let notes = notes()?;
    let mut table = Table::new(["Note", "Kind"]).empty("Nobody wrote anything.");
    for note in &notes {
        table = table.row([Cell::text(&note.text), Cell::badge(&note.kind, Tone::Accent)]);
    }

    Ok(Card::new([
        Component::text(format!("For {}", request.user.name)),
        Component::stats([Stat::new("Notes kept", notes.len()).note("By everyone")]),
        table.into(),
        Component::buttons([Button::link("All notes", Link::page("notes"))]),
    ]))
});

// Columns: the mood as a badge that says how many rows came with the call, or the desk's note as a link...
list_column!(|request| {
    use admin::{Cell, Link, Tone};

    let rows = request.rows.len();
    Ok(request.fill(|row| {
        if request.column == "internal" {
            let note = row.meta.get("internal")?.as_str()?;
            return Some(Cell::link(note, Link::page("notes").query("id", row.id)));
        }
        let mood = row.meta.get("mood")?.as_str()?;
        Some(Cell::badge(format!("{mood} of {rows}"), Tone::Success))
    }))
});
