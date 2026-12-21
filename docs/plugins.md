# Plugins

AnvilPress plugins change what the CMS does without changing its code, as WordPress plugins do. A plugin is a WebAssembly module, run by [Extism](https://extism.org) in a sandbox: it sees only what AnvilPress hands it and reaches only what its manifest asks for. This guide grows with the plugin system; the admin page for plugins comes next.

The manifest, the host functions, the hooks and the shape of their data are a public interface covered by the plugin exception (`LICENSE-EXCEPTION.md`). They change only with a new version of the plugin API, which is now **1**.

## A plugin's folder

```
plugins/reading-time/
├── plugin.toml    the manifest
└── plugin.wasm    the module
```

The folder's name is the plugin's slug: lowercase letters, digits and hyphens. AnvilPress reads `plugins/` when it starts (`PLUGINS_PATHS` lists other folders, separated by commas; the first one wins when two hold the same slug). A plugin that can't be loaded — a broken manifest, a module that isn't WebAssembly, a newer plugin API, a hook it lists but doesn't export — is left out and logged, and the site works without it. Installed plugins start turned off.

## `plugin.toml`

```toml
name = "Reading time"
version = "1.0.0"
api = 1                                   # the plugin API it was written for
description = "Shows how long a post takes to read."
author = "Jane Doe"
license = "MIT"
homepage = "https://example.com/reading-time"

[permissions]
content = ["read"]                        # read published posts and pages
storage = true                            # keep values of its own
http = ["api.example.com", "*.example.org"]

[[hook]]
name = "post.after_content"

[[hook]]
name = "post.published"
priority = 20                             # lower runs earlier; 10 by default
```

`name`, `version` and `api` are required. Unknown fields are refused, so a misspelled permission fails loudly rather than silently.

## Permissions

A plugin may always read its own settings and write to the log. Everything else is off unless the manifest asks for it, and an admin confirms the list before turning the plugin on:

| Permission | What it allows |
| --- | --- |
| `content = ["read"]` | `content_get`: published posts and pages, as the site shows them |
| `storage = true` | `storage_get`, `storage_set`, `storage_delete`: values of its own, up to 1,000 keys of up to 64 KB of JSON each |
| `http = ["api.example.com", "*.example.org"]` | `http_fetch` to these host names; `*.` stands for any subdomain, not the domain itself |

A plugin has no file system, no environment, no clock beyond what the host functions give, and no way to write posts or pages: it changes content only through filters.

## Functions a plugin exports

For each hook in its manifest, a plugin exports a function named after it, with `_` for `.`: `content.render` → `content_render`, `post.after_content` → `post_after_content`. The function takes the hook's JSON as its input and returns JSON as its output (see [The data](#the-data)).

## Host functions

AnvilPress offers these functions in the `extism:host/user` module. Each takes one JSON value and answers `{"ok": …}`, or `{"error": "…"}` when something the plugin can handle went wrong (a network failure, a full storage). Calling one without the permission it needs stops the plugin's call: the plugin is skipped as if it had failed.

| Function | Takes | Answers with |
| --- | --- | --- |
| `log` | `{"level": "debug" \| "info" \| "warn" \| "error", "message": "…"}` | `null`; the message goes to the application's log, under the plugin's slug |
| `setting_get` | `{"key": "…"}` | The setting's value, or `null` |
| `content_get` | `{"kind": "post" \| "page", "id": 12}`, or `{"kind": "post", "slug": "…"}` | An Entry, or `null` when the site doesn't show it |
| `storage_get` | `{"key": "…"}` | The stored value, or `null` |
| `storage_set` | `{"key": "…", "value": …}` | `null` |
| `storage_delete` | `{"key": "…"}` | `null` |
| `http_fetch` | `{"method": "GET", "url": "https://…", "headers": {…}, "body": "…"}`; only `url` is required | `{"status": 200, "headers": {…}, "body": "…"}` |

`http_fetch` sends `GET`, `HEAD`, `POST`, `PUT`, `PATCH` and `DELETE` over `http` or `https` to the allowed hosts only — never to an IP address or an address with credentials — and doesn't follow redirects: the plugin gets the `3xx` and its `Location`, and a request there is checked like any other. Request and response bodies are text of up to 1 MB.

## Limits

Each call into a plugin runs under limits an admin sets for the whole site:

| Limit | Default | Setting |
| --- | --- | --- |
| Time for one call, host functions included | 1 second | `PLUGIN_TIMEOUT_MS` |
| Memory of one instance | 32 MB | `PLUGIN_MEMORY_MB` |
| Calls in a row that may fail before the plugin is turned off | 5 | `PLUGIN_MAX_FAILURES` |

An answer is read up to 4 MB. A call that runs out of time or memory, traps (a panic in Rust), asks for what it may not, or answers what its hook doesn't accept, fails: the hook goes on without it, and the instance it ran on is thrown away. When a plugin's calls fail as many times in a row as the limit allows, it is turned off and the activity log says so (`plugin.failed`). Up to four calls into the same plugin run at once.

## Writing a plugin in Rust

The SDK, `anvilpress-plugin`, writes the exports for you and wraps the host functions. It and `anvilpress-plugin-api`, the crate with the hooks' data it shares with AnvilPress, are under MIT OR Apache-2.0, so your plugin may be under any license (`LICENSE-EXCEPTION.md`). Until they are on crates.io, depend on them from a checkout of AnvilPress by path.

```toml
# Cargo.toml
[package]
name = "reading-time"
version = "1.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
anvilpress-plugin = { path = "../anvilpress/crates/anvilpress-plugin" }

# A smaller module loads and compiles faster...
[profile.release]
opt-level = "s"
lto = true
codegen-units = 1
strip = true
```

```rust
// src/lib.rs
use anvilpress_plugin::prelude::*;

// `post.after_content`: HTML after a post's content, starting empty...
filter!(post_after_content, |html, post| {
    let words_per_minute: u64 = settings::get("words_per_minute")?.unwrap_or(200);
    let words = post.content.plain_text().split_whitespace().count() as u64;
    let minutes = words.div_ceil(words_per_minute).max(1);

    Ok(format!(r#"{html}<p class="reading-time">{minutes} min read</p>"#))
});

// `post.saving`: refuse a save, or change what's saved...
filter!(post_saving, |mut draft, _saving| {
    if draft.title.trim().is_empty() {
        return Err(reject("title", "A post needs a title."));
    }
    draft.title = draft.title.trim().to_owned();
    Ok(draft)
});

// `post.published`: something happened; nothing to return...
action!(post_published, |post| {
    storage::set("last_published", &post.id)?;
    log::info(format!("“{}” was published", post.title));
    Ok(())
});
```

`filter!(hook, handler)` and `action!(hook, handler)` take the hook's name with `_` for `.` — the same name as the export, so the two can't differ — and a closure or function. A filter's handler gets the value and its context with their types (`html: String`, `post: Entry`…) and returns the value; an action's handler gets the payload. Any error converts with `?` and fails the call; `reject(field, message)` refuses a `post.saving` or `page.saving`.

| Module | Host functions |
| --- | --- |
| `log::{debug, info, warn, error}` | `log`; logging never fails a handler |
| `settings::get::<T>(key)` | `setting_get` |
| `content::{post, post_by_slug, page}` | `content_get` |
| `storage::{get::<T>, set, delete}` | `storage_get`, `storage_set`, `storage_delete` |
| `http::{get, fetch}` | `http_fetch`; `response.json::<T>()` reads the body |

Build for WebAssembly and install the module next to the manifest:

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
mkdir -p ../anvilpress/plugins/reading-time
cp plugin.toml ../anvilpress/plugins/reading-time/
cp target/wasm32-unknown-unknown/release/reading_time.wasm ../anvilpress/plugins/reading-time/plugin.wasm
```

### Other languages

A plugin is any WebAssembly module Extism can run: [Extism's PDKs](https://extism.org/docs/concepts/pdk) exist for Go, JavaScript, C, Zig, AssemblyScript and more. Export a function per hook that reads its input as JSON and sets its output as JSON, and call the host functions in `extism:host/user` with JSON text, as the sections below describe. Don't use the PDK's own HTTP: AnvilPress doesn't offer it; use `http_fetch`.

## Actions and filters

An **action** tells a plugin that something happened: a post was published, a file uploaded. Whatever the plugin does, the core carries on.

A **filter** passes a value through every plugin that subscribed to it: each gets the value and returns it, changed or not, and the next one gets what the previous one returned. A filter also has a **context**, which tells the plugin where the value comes from and which it can't change.

Plugins run in order of priority (lower first, 10 by default), then in the order they were turned on. A plugin that fails, takes too long or returns a value of the wrong shape is skipped and logged: the page is shown, the post is saved, and the next plugin gets the value as it was.

Everything a plugin returns is checked as if a person had typed it into the admin:

- HTML is sanitized: no scripts, styles, frames or event handlers; links and images only to safe addresses. Classes, ids, `aria-label` and `aria-hidden` stay.
- A document of blocks is checked and cleaned like one from the editor.
- Titles, slugs and plain text keep the core's length limits.

## The data

Plugins exchange JSON with the core. A filter's handler receives `{"value": …, "context": …}` and answers `{"value": …}`; a filter that guards a save may answer `{"reject": {"field": "title", "message": "…"}}` instead, which the editor shows on that field. An action's handler receives `{"payload": …}`.

**Entry** — a post or a page:

| Field | |
| --- | --- |
| `kind` | `"post"` or `"page"` |
| `id`, `author_id` | |
| `parent_id` | A page's parent; `null` for posts and top-level pages |
| `title`, `slug` | |
| `excerpt` | A post's excerpt as written; `null` for pages |
| `status` | `"draft"`, `"scheduled"` or `"published"` |
| `published_at` | When it was or will be published, or `null` |
| `trashed` | Whether it's in the trash |
| `url` | Its public address while the site shows it, otherwise `null` |
| `content` | The block document (`{"version": 1, "blocks": [...]}`) |

**MediaFile** — an uploaded file: `id`, `author_id`, `filename`, `url`, `mime_type`, `size` (bytes), `width` and `height` (images only).

## Actions

Actions are told once the change is committed, never for a change that was rolled back. Each comes from every place that makes the change: the editor, publishing, the scheduler, the trash.

| Action | Payload | When |
| --- | --- | --- |
| `post.saved` | Entry | A post was created or changed in any way, publishing and the trash included |
| `post.published` | Entry | A post appeared on the site: published now, or its scheduled time came. Not again when a published post is edited |
| `post.trashed` | Entry | A post went into the trash |
| `post.restored` | Entry | A post came back from the trash, as a draft |
| `post.deleted` | Entry | A post was deleted for good; the payload is the post as it was |
| `page.saved`, `page.published`, `page.trashed`, `page.restored`, `page.deleted` | Entry | The same for pages |
| `media.uploaded` | MediaFile | A file was added to the media library |

## Filters

| Filter | Value | Context | What it changes |
| --- | --- | --- | --- |
| `post.saving` | `{title, slug, excerpt, content}` | `{id, author_id, parent_id}`; `id` is `null` for a new post | A post about to be saved from the editor; may refuse the save on `title`, `slug`, `excerpt` or `content`. `slug` is `null` when the author left it empty |
| `page.saving` | `{title, slug, content}` | `{id, author_id, parent_id}` | The same for pages; may refuse on `title`, `slug` or `content` |
| `content.render` | HTML | `{destination, kind, id}`; `destination` is `"site"`, `"feed"` or `"preview"`; `kind` and `id` are `null` in the editor's preview | A post's or page's content as HTML, wherever it's shown |
| `post.excerpt` | Plain text | `{id}` | A post's summary in lists, the feed and its meta description; shortened again to 160 characters |
| `head` | A list of `{name, content}` | `{template, id}`; `template` is the kind of page (`front-page`, `home`, `single`, `page`, `category`, `tag`, `search`), `id` the post, page, category or tag shown | Extra `<meta>` tags on a public page. Names are letters, digits and `:._-`, up to 64; at most 50 tags. Tags the core writes from the page (the description, `robots`, Open Graph and Twitter tags) aren't replaced |
| `post.before_content`, `post.after_content` | HTML, empty at first | Entry | What the theme shows before or after a post's content (see "Places for plugins" in `docs/themes.md`) |
| `page.before_content`, `page.after_content` | HTML, empty at first | Entry | The same for pages |
