# Plugins

AnvilPress plugins change what the CMS does without changing its code, as WordPress plugins do. A plugin is a WebAssembly module, run by [Extism](https://extism.org) in a sandbox: it sees only what AnvilPress hands it and reaches only what its manifest asks for. Three [example plugins](../examples/plugins/README.md) show the parts together: `reading-time`, the smallest, `table-of-contents` and `content-stats`.

Everything this guide describes — the manifest, the functions a plugin exports, the host functions, the hooks, the components of admin pages, the bridge to a page in a frame, and the shape of their data — is a public interface covered by the [plugin exception](../LICENSE-EXCEPTION.md), so a plugin may be under any license, a proprietary one included. They change only with a new version of the plugin API, which is now **1**.

## A plugin's folder

```
plugins/reading-time/
├── plugin.toml    the manifest
├── plugin.wasm    the module
├── assets/        styles and scripts for the site, if any
└── admin/         HTML and scripts for its own admin pages, if any
```

The folder's name is the plugin's slug: lowercase letters, digits and hyphens. AnvilPress reads `plugins/` when it starts (`PLUGINS_PATHS` lists other folders, separated by commas; the first one wins when two hold the same slug), so a new or updated plugin shows up after a restart. A plugin that can't be loaded — a broken manifest, a module that isn't WebAssembly, a newer plugin API, a hook it lists but doesn't export — is left out, logged and listed on the plugins page, and the site works without it.

## Turning plugins on

Admins manage plugins in **Plugins** (`/admin/plugins`); other roles don't see it. A new plugin is off. **Turn on** shows what the plugin may reach beyond its settings and the log, and turns it on once the admin confirms that list. A plugin that works on posts and pages as they're written — with blocks, shortcodes or hooks such as `post.saved` — sees drafts too; no permission stands for that, so the dialog says it in words. It also warns of [scripts on the site](#styles-and-scripts), which run as the site's own. What that means for a site is in [the security guide](security.md#plugins). A plugin that's on takes part from the next request, and the cached pages are cleared; **Turn off** stops it at once and keeps its settings and storage.

When a plugin is updated and its manifest asks for a permission the admin didn't confirm, it stays off after the restart and the page marks it **Needs your approval**, with the new permission flagged, until an admin turns it on again. A plugin turned off for failing too often is marked **Turned off after failing**, with its last error, and stays off after a restart until an admin turns it on.

Turning plugins on and off, and saving their settings, is recorded in the activity log. Plugins that are on are turned on again when the application starts; other running processes of the same site (a second web server, a queue worker) pick up a change when they restart.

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
content = ["read"]                        # read published posts and pages; "drafts" for list columns with entries
storage = true                            # keep values of its own
http = ["api.example.com", "*.example.org"]

[[hook]]
name = "post.after_content"

[[hook]]
name = "post.published"
priority = 20                             # lower runs earlier; 10 by default

[[setting]]
key = "words_per_minute"
label = "Words per minute"
type = "number"
default = 200
min = 50
max = 1000
```

`name`, `version` and `api` are required. Unknown fields are refused, so a misspelled permission fails loudly rather than silently.

## Settings

Each `[[setting]]` is a field of the plugin's settings form, which admins open with **Settings** on the plugins page. The plugin reads the values with `setting_get` (`settings::get` in the SDK): what an admin saved, or the field's `default`, or nothing. A plugin that's on reads new values from the next call.

| Key | |
| --- | --- |
| `key` | Lowercase letters, digits and `_`, starting with a letter; what the plugin asks `setting_get` for |
| `label`, `description` | What the form shows |
| `type` | `string` (one line), `text` (several lines), `number`, `boolean` (a checkbox) or `select` |
| `default` | The value until an admin saves another; a value of the field's type |
| `required` | The form refuses an empty value |
| `max_length` | For `string` and `text`: at most this many characters (255 and 10,000 by default) |
| `min`, `max` | For `number` |
| `options` | For `select`: `[{ value = "warm", label = "Warm" }, …]` |
| `secret` | For `string`: kept encrypted, never shown in the form again (an empty field keeps it), and never written to the activity log. Use it for API keys; it can't have a default |

The form is checked on the server against these declarations; a plugin always reads values of the types it declared. Up to 50 settings.

## Blocks

A plugin may add blocks to the editor. Each `[[block]]` is an entry of the block menu (`/` and `+`) with a form of its fields, which are declared like settings (`[[block.field]]`, without `secret`). The plugin renders the block on the server: the editor shows that rendering under the form, as the preview does, and no plugin code runs in the admin.

```toml
[[block]]
name = "contents"                         # lowercase letters, digits and _
title = "Table of contents"
description = "Links to the post's headings."
icon = "list"                             # one of the icons below; any other is a puzzle piece
keywords = ["toc", "headings"]

[[block.field]]
key = "depth"
label = "Down to heading level"
type = "select"
default = "3"
options = [{ value = "2", label = "H2" }, { value = "3", label = "H3" }, { value = "4", label = "H4" }]
```

Icons: `blocks`, `book-open`, `calendar`, `chart-bar`, `clock`, `code`, `file-text`, `gallery-horizontal`, `globe`, `heart`, `info`, `link`, `list`, `list-ordered`, `map-pin`, `megaphone`, `message-square`, `music`, `puzzle`, `quote`, `rss`, `share-2`, `star`, `table`, `tag`, `user`, `video`.

A plugin with blocks exports `render_block`. It gets `{"name", "attrs", "document", "headings", "context"}`: which of its blocks, the block's attributes (defaults filled in), the whole document (for a block that shows something of it), its [headings](#headings) and where it's rendered (as `content.render`'s context), and answers `{"html": "…"}`, cleaned like hooks' HTML. The SDK's `render_block!(|block| …)` writes the export.

When a post is saved, the attributes of blocks whose plugin is on are checked against their fields: unknown ones are dropped, missing ones take their defaults, wrong values refuse the save. A block whose plugin is off or gone is kept in the post as it is and shows nothing on the site until the plugin is back.

### Headings

AnvilPress gives every heading of a post or a page an `id`: `h-` and its words as a slug, with `-2`, `-3`… when the document has the same heading again. Blocks and shortcodes get them as `headings`, in order: `[{"id": "h-first-steps", "level": 2, "text": "First steps"}, …]`, so a table of contents links to `#h-first-steps`. `text` is plain text: escape it in your HTML. Headings inside classic blocks are there too, with their levels from 1 to 6; headings that plugins add aren't. Take ids from this list rather than working them out from the text.

The preview under a block's form in the editor holds that block alone, so `headings` is empty there.

## Shortcodes

A plugin may also handle shortcodes in classic blocks, the blocks that keep Markdown from older or imported posts. Shortcodes aren't read in any other block.

```toml
[[shortcode]]
name = "gallery"                          # lowercase letters, digits and - or _
description = "A grid of images from the media library."
```

`[gallery ids="4,5" columns=3 square]` and `[note]Some **text**[/note]` are written as in WordPress: values in double or single quotes or none, a flag without a value is `""`, and the content runs to the first closing tag. A plugin with shortcodes exports `render_shortcode`, which gets `{"name", "attrs", "content", "document", "headings", "context"}` (`content` is the Markdown between the tags as written, or `null`; shortcodes inside it aren't rendered) and answers `{"html": "…"}`. The SDK's `render_shortcode!(|shortcode| …)` writes the export.

A shortcode alone in its paragraph replaces the paragraph; one inside text stays inline. Shortcodes in code are text, `[name](url)` stays a link, and `[[name]]` writes `[name]`. A shortcode whose plugin is off, gone or failing stays text as it was written. Two plugins that are on can't handle the same shortcode: the second can't be turned on. A document renders at most 100 shortcodes.

## Admin pages

A plugin may add pages to the admin. It describes them as components and AnvilPress draws them, with the same look, dark theme and accessibility as the rest of the admin: a page of components never holds HTML, styles or scripts of the plugin. A page that needs its own, such as a chart or a drag-and-drop board, is shown [in a frame](#pages-with-your-own-scripts).

```toml
[[page]]
slug = "subscribers"                      # lowercase letters, digits and -
title = "Subscribers"
icon = "user"                             # one of the blocks' icons; a puzzle piece otherwise
menu = "plugin"                           # or "settings", "appearance", "tools"
role = "editor"                           # the least one must be: "author", "editor" or "admin" (the default)

[[page.action]]
name = "add"                              # lowercase letters, digits and _

[[page.action.field]]
key = "email"
label = "Email"
type = "string"
required = true

[[page.action]]
name = "remove"

[[page.action.field]]
key = "id"
label = "Subscriber"
type = "number"
required = true
```

The page is at `/admin/p/{plugin}/{slug}` while the plugin is on, and in the menu of everyone who may open it: under the plugin's name, after Settings, after Themes and Menus, or under Tools. Other roles get `403`, for the page and for its actions. Up to 20 pages, each with up to 50 actions; an action's fields are declared like settings, without `secret`.

### Describing a page

A plugin with pages exports `admin_page`. It gets `{"page", "user", "query"}`: the page's slug, who opened it (`{"id", "name", "role"}`) and the address's query as text (`{"status": "new", "page": "2"}`). It answers `{"components": […]}`, drawn from top to bottom:

| `type` | |
| --- | --- |
| `heading`, `text` | `text` |
| `alert` | `text`, `tone` |
| `stats` | `items`: cards of `{"label", "value", "note"}`, all text; `note` is optional |
| `table` | `columns`: headings; `rows`: lists of as many cells; `empty`: what a table without rows says; `pagination`: `{"page", "per_page", "total"}` |
| `form` | `action`: one of the page's actions, whose fields it shows; `title`; `submit`: the button's label; `values`: what the fields show at first; `hidden`: fields sent without being shown |
| `buttons` | `items`: buttons |
| `tabs` | `label`, for screen readers; `items`: `{"label", "link", "active"}` |

- A **cell** is text, `{"text", "link"}`, `{"text", "badge": tone}` or `{"buttons": […]}`.
- A **button** has a `label`, a `variant` (`primary`, `secondary`, `ghost` or `danger`) and either a `link` or an `action` with the `values` of its fields. An action may ask first: `"confirm": {"title", "message"}`.
- A **link** is `{"page": "subscribers", "query": {"status": "new"}}`, one of the plugin's own pages, or `{"admin": "/admin/posts/12/edit"}`, a page of the admin. Links lead nowhere else.
- A **tone** is `neutral`, `accent`, `success`, `warning` or `danger`.

Every text is shown as text: markup in it is escaped. `pagination` adds links with `?page=`, which keep the rest of the query; the plugin picks the rows itself, and a page has room for one such table. At most 100 components, 500 rows and 20 columns in a table, and 50 items elsewhere. Use an action in one form of a page: two forms of the same action would share what was typed and its errors.

An answer that holds anything else (an unknown component, an address outside the admin, an action or a field the manifest doesn't declare) counts as a failed call, like running out of time. The admin then shows an error in the page's place, with the reason for admins.

### Carrying out actions

A plugin whose pages have actions exports `admin_action`. AnvilPress checks who sends the form and what's in it against the manifest first, and shows the form again with its errors when something is wrong; the plugin gets `{"page", "action", "user", "data"}`, with values of the declared types in `data` and empty fields missing. Hidden fields and buttons' values come from the browser like any other, so someone may change them: check that they make sense.

It answers one of:

- `{"done": {"message": "Subscriber added.", "to": link}}`: carried out. The message is shown on the page `to` leads to, or back on the page the action came from; both are optional. `data`, any JSON, is for [a frame's scripts](#pages-with-your-own-scripts).
- `{"errors": {"email": "That address is subscribed already."}}`: refused, with messages by field.

An action that was carried out clears the cached public pages and is written to the activity log: who, which page and which action, never the data. An action that only looks something up says `read_only = true` in the manifest, and does neither.

In Rust, with the types of `anvilpress_plugin::admin`:

```rust
use anvilpress_plugin::prelude::*;

admin_page!(|request| {
    use admin::{Button, Cell, Component, Form, Page, Table};

    let subscribers: Vec<(u64, String)> = storage::get("subscribers")?.unwrap_or_default();
    let mut table = Table::new(["Email", ""]).empty("No subscribers yet.");
    for (id, email) in &subscribers {
        table = table.row([
            Cell::text(email),
            Cell::buttons([Button::action("Remove", "remove")
                .value("id", *id)
                .confirm("Remove this subscriber?", email.clone())]),
        ]);
    }

    Ok(Page::new([
        Component::text(format!("Hello, {}.", request.user.name)),
        table.into(),
        Form::new("add").title("New subscriber").submit("Add").into(),
    ]))
});

admin_action!(|request| {
    use admin::ActionReply;

    let mut subscribers: Vec<(u64, String)> = storage::get("subscribers")?.unwrap_or_default();
    if request.action == "remove" {
        subscribers.retain(|(id, _)| Some(*id) != request.data["id"].as_u64());
        storage::set("subscribers", &subscribers)?;
        return Ok(ActionReply::done("Subscriber removed."));
    }

    let email = request.data["email"].as_str().unwrap_or_default().to_owned();
    if subscribers.iter().any(|(_, known)| *known == email) {
        return Err(reject("email", "That address is subscribed already."));
    }
    let id = subscribers.iter().map(|(id, _)| id + 1).max().unwrap_or(1);
    subscribers.push((id, email));
    storage::set("subscribers", &subscribers)?;
    Ok(ActionReply::done("Subscriber added."))
});
```

### Pages with your own scripts

When components aren't enough, a page may be an HTML document of the plugin's own. It needs the permission `admin:ui`:

```toml
[permissions]
admin = ["ui"]

[[page]]
slug = "chart"
title = "Posts by month"
role = "editor"
frame = "chart.html"                      # a file in the plugin's admin/

[[page.action]]
name = "months"
read_only = true                          # changes nothing: not logged, and the cached pages stay

[[page.action.field]]
key = "year"
label = "Year"
type = "number"
required = true
```

The admin draws its menu and header as always, and shows `admin/chart.html` below them in a sandboxed frame. The document and the files next to it (scripts, styles, images, fonts) are served from `/plugin-ui/{plugin}/…` while the plugin is on. Anyone may read them, so keep no secrets there. Such a page exports no `admin_page`; its actions are carried out by `admin_action` like any other's.

The frame has an origin of its own, so its scripts reach nothing of the admin: not its page, cookies, storage or tokens. They run under this policy:

- Scripts, images and fonts come only from the site's own files (images and fonts also as `data:`). No inline `<script>` or `onclick="…"`; inline styles are fine.
- No network: `fetch`, `XMLHttpRequest`, WebSockets and submitting a form to an address are blocked. A form's `submit` event works.
- No `localStorage`, cookies, pop-ups or `alert`. Keep things in the plugin's storage, through an action.

What a page can do goes over a bridge. Copy `anvilpress-ui.js` into `admin/` from the npm package `@anvilpress/plugin-ui` or from `packages/plugin-ui/` in AnvilPress (it has no dependencies, comes with types for TypeScript, and is under MIT OR Apache-2.0):

```html
<!doctype html>
<html lang="en">
    <head>
        <meta charset="utf-8">
        <title>Posts by month</title>
        <link rel="stylesheet" href="chart.css">
        <script type="module" src="chart.js"></script>
    </head>
    <body><canvas id="chart"></canvas></body>
</html>
```

```js
// chart.js
import { connect } from './anvilpress-ui.js';

const admin = await connect();
const months = await admin.call('months', { year: 2026 });
draw(months, admin.theme.tokens['--ap-accent-primary']);
admin.onTheme((theme) => draw(months, theme.tokens['--ap-accent-primary']));
```

| | |
| --- | --- |
| `admin.call(action, data)` | Has the plugin carry out one of this page's actions, as the person who's signed in. AnvilPress checks their role and the data first. Resolves with the answer's `data`; its `message` is shown as a note, and `to` opens that page. Rejects with a `CallError`: `message`, and `errors` by field. At most 10 at once |
| `admin.navigate(link)` | Opens `{ page, query }`, one of the plugin's pages, or `{ admin: '/admin/posts' }`; anything outside the admin is ignored |
| `admin.notify(message, tone)` | Shows a note over the admin under the plugin's name, up to 300 characters; `tone` is `info`, `success`, `warning` or `danger` |
| `admin.resize(height)` | Sets the frame's height. The frame follows the page's height by itself unless you `connect({ autoResize: false })` |
| `admin.theme`, `admin.onTheme(listener)` | `{ scheme, tokens }`: `light` or `dark`, and the palette below as colours |
| `admin.page`, `admin.query` | The page's slug and its address's query |

There is nothing else: a page gets content only through its plugin's actions, with the plugin's permissions. In Rust, an action answers with data like this:

```rust
Ok(ActionReply::data(serde_json::json!([3, 5, 8])))
```

`connect` also puts the palette on the page's root element and sets its `color-scheme`, so its styles can use `var(--ap-bg-surface)` and look like the admin in both themes (`connect({ applyTheme: false })` leaves that to you): `--ap-bg-canvas`, `--ap-bg-surface`, `--ap-bg-elevated`, `--ap-border-subtle`, `--ap-border-strong`, `--ap-text-primary`, `--ap-text-secondary`, `--ap-text-muted`, `--ap-accent-brand`, `--ap-accent-primary`, `--ap-accent-hover`, `--ap-accent-subtle`, `--ap-accent-text`, `--ap-status-success`, `--ap-status-warning`, `--ap-status-danger`.

## Panels in the editor

A panel is a group of fields beside a post or a page in the editor, like a meta box in WordPress. What people fill in is the plugin's **metadata** of that post or page, saved together with it.

```toml
[[panel]]
name = "reading"                          # lowercase letters, digits and _
title = "Reading"
description = "What readers see before the text."
on = ["post"]                             # or ["page"]; both without it
role = "author"                           # the least a person must be; "author" without it

[[panel.field]]
key = "level"
label = "Level"
type = "select"
default = "easy"
options = [{ value = "easy", label = "Easy" }, { value = "deep", label = "Deep" }]
```

Fields are declared like [settings](#settings), without `secret`. A key is one value in the plugin's metadata, so it can't be in two panels. A plugin declares at most 10 panels, each with at least one field. No plugin code runs in the editor: AnvilPress draws the fields and checks them on the server when the post is saved. A wrong value refuses the save with a message on its field; so does an empty `required` field, even for a draft. An empty field with a default takes the default.

A panel is shown to those who may edit the post and have at least its `role`. Someone below the role neither sees its values nor changes them by saving.

A plugin gets its metadata as `meta`, an object by key with the defaults filled in, and never another plugin's:

- in an Entry, which is what actions, the filters around the content, `content_get` and columns with `entries` give it, and in the items of `content_list`;
- in the context of `content.render`, `post.excerpt`, `head`, and of its own blocks and shortcodes;
- in the context of `post.saving` and `page.saving`, with the values about to be saved. A filter can refuse the save because of them but not change them;
- in the rows of [its list columns](#list-columns).

`meta` is `{}` where there is no post or page (the editor's preview, a list of posts), and holds only the defaults in `post.deleted` and `page.deleted`: the values are gone by then. Saving a changed panel counts as changing the post, so `post.saved` is told even when nothing else changed; the activity log names the fields as `{plugin}.{key}`, never their values.

While a plugin is off its metadata is kept and shown nowhere, and it's back when the plugin is turned on. The same goes for a field the manifest no longer declares. Metadata is deleted with its post or page.

```rust
filter!(content_render, |html, rendering| {
    let level = rendering.meta.get("level").and_then(|level| level.as_str()).unwrap_or("easy");
    Ok(format!(r#"<p class="level">Level: {level}</p>{html}"#))
});
```

## Dashboard cards

```toml
[[card]]
name = "subscribers"                      # lowercase letters, digits and _
title = "Subscribers"
role = "editor"                           # the least a person must be; "admin" without it
```

A plugin with cards (at most 10) exports `dashboard_card`. It gets `{"card", "user"}` and answers `{"components": [...]}` with [the components of admin pages](#describing-a-page): `text`, `alert`, `stats`, `table` (up to 20 rows, without `pagination`) and `buttons` that are links; at most 10 of them. A card has no forms and no actions: link to a page that has. It's called each time someone opens the dashboard, so keep what's slow to work out in the storage.

```rust
dashboard_card!(|request| {
    use admin::{Button, Card, Component, Link, Stat};

    let count: u64 = storage::get("subscribers")?.unwrap_or_default();
    Ok(Card::new([
        Component::stats([Stat::new("Subscribers", count)]),
        Component::buttons([Button::link("See them", Link::page("subscribers"))]),
    ]))
});
```

A plugin that fails gets a card that says so, with the reason for admins; the rest of the dashboard is as usual.

## List columns

```toml
[[column]]
name = "level"                            # lowercase letters, digits and _
title = "Level"
on = ["post"]                             # or ["page"]; both without it
role = "author"                           # the least a person must be; "author" without it
entries = false                           # true: the rows come with the posts or pages themselves
```

A plugin with columns (at most 5) exports `list_column`, called once for a whole list however many rows it has. It gets `{"column", "kind", "user", "rows": [{"id", "meta"}]}` and answers `{"cells": {"12": …}}`, a cell by id: text (`"Easy"`), a badge (`{"text": "Easy", "badge": "success"}`) or a link (`{"text": "Easy", "link": {"page": "levels"}}`), as in [a table](#describing-a-page). A row without a cell stays empty. The rows are what the person sees in the list, drafts included.

With `entries = true` each row also has its `entry`, the post or page as an [Entry](#the-data) — so there's no need to call `content_get` for every row, which wouldn't find the drafts. This needs the permission `content = ["drafts"]`. Since the documents may be long, `list_column` is then called for every 20 rows.

```rust
list_column!(|request| {
    use admin::{Cell, Tone};

    Ok(request.fill(|row| Some(Cell::badge(row.meta.get("level")?.as_str()?, Tone::Neutral))))
});
```

With entries, `row.entry` is an `Option<Entry>`: `row.entry.as_ref()?.content.plain_text()`.

When a plugin fails, its column is empty and a line above the list says so.

## Styles and scripts

A plugin's files for the public site live in its `assets/` folder, served at `/plugins/{slug}/…` while the plugin is on. Name the ones pages need in the manifest:

```toml
[permissions]
site = ["scripts"]                        # only for scripts

[assets]
styles = ["contents.css"]
scripts = ["contents.js"]
```

A page links them only when the plugin showed something on it: one of its blocks or shortcodes, or a handler of `content.render` or of a place around the content. Stylesheets go in the `<head>`, scripts (with `defer`) where the theme puts `{{ hook("scripts") }}`, before `</body>`. The site's Content Security Policy allows scripts and styles from the site itself, so these work, and inline scripts and styles don't.

Scripts here aren't in a sandbox. They run as the site's own, with whatever the person looking at the page may do, so they need the permission `site = ["scripts"]`, and an admin is warned before turning the plugin on. A manifest that names scripts without it can't be loaded. Do without if you can: a block's HTML and a stylesheet are often enough. HTML files in `assets/` can't run scripts; pages with scripts of their own belong [in the admin](#pages-with-your-own-scripts).

## Permissions

A plugin may always read its own settings and write to the log. Everything else is off unless the manifest asks for it, and an admin confirms the list before turning the plugin on:

| Permission | What it allows |
| --- | --- |
| `content = ["read"]` | `content_get`, `content_list`: published posts and pages, as the site shows them |
| `content = ["drafts"]` | [List columns](#list-columns) with `entries = true`: the posts and pages in the list, drafts and the trash included. It doesn't open drafts to `content_get` or `content_list`; ask for `["read", "drafts"]` to use both |
| `storage = true` | `storage_get`, `storage_set`, `storage_delete`: values of its own, up to 1,000 keys of 1 to 191 characters, each with up to 64 KB of JSON |
| `http = ["api.example.com", "*.example.org"]` | `http_fetch` to these host names; `*.` stands for any subdomain, not the domain itself |
| `admin = ["ui"]` | Admin pages with its own HTML and scripts, [in a sandboxed frame](#pages-with-your-own-scripts) |
| `site = ["scripts"]` | [Scripts on the site's pages](#styles-and-scripts), outside any sandbox. Styles need no permission |

Hooks, blocks and shortcodes need no permission, and some of them hand a plugin drafts: `post.saving` and `post.saved` (and the same for pages) with every save, `content.render`, blocks and shortcodes in the editor's preview and when an author reads a draft through the API. `post.excerpt` and the places around the content get only what the site shows.

A plugin has no file system, no environment, no clock but `now`, and no way to write posts or pages: it changes content only through filters.

## Functions a plugin exports

For each hook in its manifest, a plugin exports a function named after it, with `_` for `.`: `content.render` → `content_render`, `post.after_content` → `post_after_content`. The function takes the hook's JSON as its input and returns JSON as its output (see [The data](#the-data)). A plugin with blocks also exports `render_block`, and one with shortcodes `render_shortcode` (see [Blocks](#blocks) and [Shortcodes](#shortcodes)). One with [dashboard cards](#dashboard-cards) exports `dashboard_card`, and one with [list columns](#list-columns) `list_column`. One with admin pages made of components exports `admin_page`, and one whose pages have actions `admin_action` (see [Admin pages](#admin-pages)).

## Host functions

AnvilPress offers these functions in the `extism:host/user` module. Each takes one JSON value and answers `{"ok": …}`, or `{"error": "…"}` when something the plugin can handle went wrong (a network failure, a full storage). Calling one without the permission it needs stops the plugin's call: the plugin is skipped as if it had failed.

| Function | Takes | Answers with |
| --- | --- | --- |
| `log` | `{"level": "debug" \| "info" \| "warn" \| "error", "message": "…"}` | `null`; the message goes to the application's log, under the plugin's slug |
| `setting_get` | `{"key": "…"}` | The setting's value, or `null` |
| `content_get` | `{"kind": "post" \| "page", "id": 12}`, or `{"kind": "post", "slug": "…"}` | An Entry, or `null` when the site doesn't show it |
| `content_list` | `{"kind": "post" \| "page", "page": 1, "per_page": 20, "order": "newest" \| "oldest", "content": false}`; only `kind` is required | `{"items": […], "total": 134}`, see [below](#listing-posts-and-pages) |
| `now` | Anything, such as `null` | `{"utc": "2026-12-21T09:30:00Z", "local": "2026-12-21T11:30:00+02:00", "timezone": "Europe/Kyiv"}`; `local` is on the site's clock |
| `storage_get` | `{"key": "…"}` | The stored value, or `null` |
| `storage_set` | `{"key": "…", "value": …}` | `null` |
| `storage_delete` | `{"key": "…"}` | `null` |
| `http_fetch` | `{"method": "GET", "url": "https://…", "headers": {…}, "body": "…"}`; only `url` is required | `{"status": 200, "headers": {…}, "body": "…"}` |

`http_fetch` sends `GET`, `HEAD`, `POST`, `PUT`, `PATCH` and `DELETE` over `http` or `https` to the allowed hosts only — never to an IP address or an address with credentials — and doesn't follow redirects: the plugin gets the `3xx` and its `Location`, and a request there is checked like any other. Request and response bodies are text of up to 1 MB, and an answer is waited for as long as the call has left, 10 seconds at most.

What `now` says goes stale on the public site: guests' pages come from the page cache, so "3 days ago" stays as it was when the page was rendered. Show a date there, and leave the counting to a script of the plugin's.

### Listing posts and pages

`content_list` gives the posts or pages the site shows, a page at a time, by the date they were published. Each item has the fields of an [Entry](#the-data) without `status` and `trashed`, and with `content` only when the request says `"content": true`. A page has up to 100 items, or up to 20 with their content; asking for more is an error the plugin can handle. `total` counts all of them.

To go through everything, ask for `"order": "oldest"`: something published in between lands at the end instead of moving the rest to the next page. The time limit covers the whole call, so a plugin with a lot to read does a part at a time, as the button of the example [`content-stats`](../examples/plugins/content-stats) does.

```rust
let latest = content::list(&content::ListRequest::new(Kind::Post).per_page(5))?;
for post in &latest.items {
    log::info(format!("{}: {}", post.published_at_local, post.title));
}
```

## Limits

Each call into a plugin runs under limits an admin sets for the whole site:

| Limit | Default | Setting |
| --- | --- | --- |
| Time for one call, host functions and waiting for a free instance included | 1 second | `PLUGIN_TIMEOUT_MS` |
| Memory of one instance | 32 MB | `PLUGIN_MEMORY_MB` |
| Calls in a row that may fail before the plugin is turned off | 5 | `PLUGIN_MAX_FAILURES` |

A module is at most 32 MB and a manifest 64 KB. A manifest declares at most 50 blocks, 50 shortcodes, 20 pages, 10 panels, 10 cards and 5 columns. What a plugin hands a host function is at most 1 MB, and a log message is cut to 1,000 characters.

An answer is read up to 4 MB. A call that runs out of time or memory, traps (a panic in Rust), asks for what it may not, or answers what its hook doesn't accept, fails: the hook goes on without it, and the instance it ran on is thrown away. When a plugin's calls fail as many times in a row as the limit allows, it is turned off and the activity log says so (`plugin.failed`). Up to four calls into the same plugin run at once.

## Writing a plugin in Rust

The SDK, `anvilpress-plugin`, writes the exports for you and wraps the host functions. It and `anvilpress-plugin-api`, the crate with the hooks' data it shares with AnvilPress, are under MIT OR Apache-2.0, so your plugin may be under any license (`LICENSE-EXCEPTION.md`). Both are on crates.io ([`anvilpress-plugin`](https://crates.io/crates/anvilpress-plugin), [`anvilpress-plugin-api`](https://crates.io/crates/anvilpress-plugin-api)); a plugin depends on the first alone. SDK 0.1 is for version 1 of the plugin API. The [example plugins](../examples/plugins/README.md) are a place to start from, under the same licenses.

```toml
# Cargo.toml
[package]
name = "reading-time"
version = "1.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
anvilpress-plugin = "0.1"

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

`render_block!(|block| …)` and `render_shortcode!(|shortcode| …)` export the renderers of the plugin's blocks and shortcodes: the handler gets the request (`block.name`, `block.attrs`, `block.document`, `block.headings`…) and returns the HTML. `admin_page!(|request| …)` and `admin_action!(|request| …)` do the same for [admin pages](#admin-pages), `dashboard_card!(|request| …)` for [dashboard cards](#dashboard-cards) and `list_column!(|request| …)` for [list columns](#list-columns).

`filter!(hook, handler)` and `action!(hook, handler)` take the hook's name with `_` for `.` — the same name as the export, so the two can't differ — and a closure or function. A filter's handler gets the value and its context with their types (`html: String`, `post: Entry`…) and returns the value; an action's handler gets the payload. Any error converts with `?` and fails the call; `reject(field, message)` refuses a `post.saving`, a `page.saving` or an admin page's action.

| Module | Host functions |
| --- | --- |
| `log::{debug, info, warn, error}` | `log`; logging never fails a handler |
| `settings::get::<T>(key)` | `setting_get` |
| `content::{post, post_by_slug, page}` | `content_get` |
| `content::list(&ListRequest)` | `content_list`; `ListRequest::new(kind)`, then `.page(n)`, `.per_page(n)`, `.oldest_first()`, `.with_content()` |
| `time::now()` | `now` |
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
| `published_at` | When it was or will be published, in UTC (`2026-02-28T23:30:00Z`), or `null` |
| `published_at_local` | The same moment on the site's clock (`2026-03-01T01:30:00+02:00`): use it for the day or month the site shows |
| `trashed` | Whether it's in the trash |
| `url` | Its public address while the site shows it, otherwise `null` |
| `content` | The block document (`{"version": 1, "blocks": [...]}`) |
| `meta` | What the plugin's own [panels](#panels-in-the-editor) hold for it, by field |

**MediaFile** — an uploaded file: `id`, `author_id`, `filename`, `url`, `mime_type`, `size` (bytes), `width` and `height` (images only).

## Actions

Actions are told once the change is committed, never for a change that was rolled back. Each comes from every place that makes the change: the editor, publishing, the scheduler, the trash, the [API](api.md).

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
| `post.saving` | `{title, slug, excerpt, content}` | `{id, author_id, parent_id, meta}`; `id` is `null` for a new post, `meta` is what the plugin's panels are about to hold | A post about to be saved, from the editor or the API; may refuse the save on `title`, `slug`, `excerpt` or `content`. `slug` is `null` when the author left it empty |
| `page.saving` | `{title, slug, content}` | `{id, author_id, parent_id, meta}` | The same for pages; may refuse on `title`, `slug` or `content` |
| `content.render` | HTML | `{destination, kind, id, meta}`; `destination` is `"site"` (also for the API's `content.rendered`), `"feed"` or `"preview"`; `kind` and `id` are `null` in the editor's preview | A post's or page's content as HTML, wherever it's shown |
| `post.excerpt` | Plain text | `{id, meta}` | A post's summary in lists, the feed and its meta description; shortened again to 160 characters |
| `head` | A list of `{name, content}` | `{template, id, meta}`; `template` is the kind of page (`front-page`, `home`, `single`, `page`, `category`, `tag`, `search`), `id` the post, page, category or tag shown | Extra `<meta>` tags on a public page. Names are letters, digits and `:._-`, up to 64; at most 50 tags. Tags the core writes from the page (the description, `robots`, Open Graph and Twitter tags) aren't replaced |
| `post.before_content`, `post.after_content` | HTML, empty at first | Entry | What the theme shows before or after a post's content (see "Places for plugins" in `docs/themes.md`) |
| `page.before_content`, `page.after_content` | HTML, empty at first | Entry | The same for pages |
