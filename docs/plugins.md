# Plugins

AnvilPress plugins change what the CMS does without changing its code, as WordPress plugins do. This guide grows with the plugin system: so far it describes the hooks, the points where a plugin takes part. Loading WebAssembly plugins, their manifest, permissions and SDK come next.

Hooks, their names and the shape of their data are a public interface covered by the plugin exception (`LICENSE-EXCEPTION.md`). They change only with a new version of the plugin API, which is now **1**.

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
