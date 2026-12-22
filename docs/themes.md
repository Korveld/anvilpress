# Themes

A theme decides how the public site looks. It is a folder of [MiniJinja](https://docs.rs/minijinja) templates and static files; installing one is copying the folder, and switching between installed themes takes a click in the admin panel, with no restart and no build step. The core decides *what* a page shows (which posts, which page, the menus, the metadata); the theme decides *how* it looks.

AnvilPress ships with **Anvil** (`themes/anvil/`), a minimal blog in the AnvilPress style. Reading it alongside this guide is the quickest way to learn how themes work.

- [Installing and switching themes](#installing-and-switching-themes)
- [The theme folder](#the-theme-folder)
- [`theme.toml`](#themetoml)
- [Choosing a template: the hierarchy](#choosing-a-template-the-hierarchy)
- [Layouts and partials](#layouts-and-partials)
- [The `<head>`](#the-head)
- [What templates receive](#what-templates-receive)
- [Functions and filters](#functions-and-filters)
- [Menus](#menus)
- [Static files](#static-files)
- [Error pages](#error-pages)
- [Overriding a theme without editing it](#overriding-a-theme-without-editing-it)
- [Themes and the page cache](#themes-and-the-page-cache)
- [Checklist for a new theme](#checklist-for-a-new-theme)

## Installing and switching themes

1. Copy the theme's folder into `themes/`, so its manifest is at `themes/{slug}/theme.toml`.
2. Restart the application. Themes are found when it starts.
3. Open **Themes** in the admin panel (admins only) and press **Activate** on the theme's card.

The active theme is a site setting, read on every request, so activating a theme changes the site at once. If the active theme's folder disappears, the site falls back to Anvil, and if Anvil is gone too, to any installed theme.

A folder that isn't a usable theme (an invalid slug, a missing or broken `theme.toml`, no `views/index.html`) is skipped: the site keeps working, the reason is logged as a warning when the application starts, and the Themes page lists the folder with its error.

`THEMES_PATHS` in `.env` sets the folders themes are installed in, comma-separated and relative to the application (`themes` by default). When two folders hold a theme with the same slug, the first one wins.

## The theme folder

```text
themes/my-theme/
├── theme.toml          the manifest (required)
├── screenshot.png      the picture on the theme's card in the admin, 1200×900 (optional)
├── views/              templates
│   ├── index.html      the template of last resort (required)
│   ├── layout.html     a layout the other templates extend (a convention, not a rule)
│   ├── single.html     a post
│   ├── page.html       a page
│   ├── archive.html    a category or tag
│   ├── search.html     search results
│   ├── 404.html        a missing page
│   └── parts/…         partials
└── assets/             static files, served at /themes/my-theme/…
    ├── site.css
    └── fonts/…
```

The folder's name is the theme's **slug**: lowercase letters, digits and hyphens (`my-theme`). Only `theme.toml` and `views/index.html` are required.

## `theme.toml`

```toml
name = "My Theme"                 # required
version = "1.0.0"                 # required
author = "Jane Doe"
license = "MIT"
description = "A quiet theme for long reads."

# Places in the templates that show a menu; admins choose which menu goes where.
[[menus]]
location = "primary"
name = "Header menu"

[[menus]]
location = "footer"
name = "Footer links"
```

A menu location is a slug of lowercase letters, digits, hyphens and underscores, listed once. Unknown keys are ignored, so a manifest written for a later version of AnvilPress still loads.

## Choosing a template: the hierarchy

As in WordPress, every page looks for the most specific template the theme has and falls back to more general ones, ending at `index.html`:

| Page | Templates, most specific first |
| --- | --- |
| Home page, latest posts | `front-page` → `home` → `index` |
| Home page, a page chosen in Settings → Reading | `front-page` → `page-{slug}` → `page` → `index` |
| The blog at `/blog` (when the home page shows a page) | `home` → `index` |
| Post `/blog/{slug}` | `single-{slug}` → `single` → `index` |
| Page `/company/team` | `page-{slug}` → `page` → `index` |
| Category `/category/{slug}` | `category-{slug}` → `category` → `archive` → `index` |
| Tag `/tag/{slug}` | `tag-{slug}` → `tag` → `archive` → `index` |
| Search `/search?q=…` | `search` → `index` |
| Missing page | `404` → `index` |
| Server error | `500` (no fallback; see [Error pages](#error-pages)) |

A template named `views/single-hello-world.html` is used only for the post with the slug `hello-world`. For a page, the slug is the page's own slug, not its path: `page-team.html` serves `/company/team`.

Because `index.html` may receive any page's data, write it defensively: test for what's there (`{% if post %}`, `{% if posts %}`, `{% if status %}`) before using it.

## Layouts and partials

Templates share markup with `{% extends %}`, `{% include %}` and macros, as in Jinja. Inside a theme, name the other templates **without** the theme's slug: `{% extends "layout" %}`, `{% include "parts.post-card" %}`. Dots stand for folders, so `parts.post-card` is `views/parts/post-card.html`. Names without a slug always mean the same theme, so a theme keeps working when its folder is renamed.

Included templates see the variables of the template that includes them, including loop variables, which is how Anvil renders a list of posts:

```html
{%- for post in posts %}
    <li>{% include "parts.post-card" %}</li>
{%- endfor %}
```

## The `<head>`

The core writes the page's `<head>` metadata: the `<title>` (`{title} – {site name}`), the description, the canonical address, Open Graph and Twitter tags, the RSS link, `robots` rules and JSON-LD. A layout renders it with `head()`, after the `charset` and `viewport` tags:

```html
<head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    {{ head() }}
    <link rel="stylesheet" href="{{ theme_asset("site.css") }}">
</head>
```

Don't write your own `<title>` or `<meta name="description">`: search engines would see two of them. Add your own stylesheets, scripts, fonts and other tags after `head()`.

## What templates receive

### On every page

| Variable | What it holds |
| --- | --- |
| `site` | The site's settings: `name`, `description`, `language` (for `<html lang>`), `timezone`, `date_format`, `time_format`, `week_starts_on` (0 = Sunday … 6 = Saturday), `posts_per_page` |
| `theme` | The active theme's manifest: `slug`, `name`, `version`, `author`, `license`, `description`, `menus` |
| `current_path` | The path being shown, such as `/about/team`, for marking the current link |

### Lists of posts

The home page, the blog, categories, tags and search results receive:

| Variable | What it holds |
| --- | --- |
| `posts` | A page of post cards: `title`, `slug`, `published_at`, `summary` (plain text), `featured` (`url`, `width`, `height`, or none), `categories` (`name`, `slug`) |
| `pagination` | `current`, `last`, `previous` and `next` (addresses or none), and `pages`: numbered links (`number`, `url`, `is_current`) with gaps (`number` is none) |

The address of the first page never carries `?page=1`, so link to `pagination.pages[…].url` and `pagination.previous`/`next` rather than building addresses yourself. Show the pagination only when `pagination.last > 1`.

Archives also receive `term` (the category or tag: `name`, `slug`) and `taxonomy` (`"category"` or `"tag"`). The search page receives `search` (`terms`, and `too_long` when the terms are over the limit), `total`, `max_terms`, and `posts` as none until someone searches.

### A post

| Variable | What it holds |
| --- | --- |
| `post` | `title`, `slug`, `published_at`, `updated_at`, `excerpt`, `author.name`, `categories` and `tags` (`name`, `slug`) |
| `body` | The content as sanitized HTML: output it as `{{ body }}` |
| `featured` | The cover image (`url`, `width`, `height`), or none |
| `description` | The summary used for the meta description |
| `canonical_url` | The post's address, for share links |

### A page

| Variable | What it holds |
| --- | --- |
| `page` | `title`, `slug`, `published_at`, `updated_at` |
| `body` | The content as sanitized HTML |
| `breadcrumbs` | The pages above this one, from the top: `title`, `url` |
| `children` | The published pages under this one, by title: `title`, `url` |
| `description` | The summary used for the meta description |

### Content blocks

`body` is the post's or page's block document rendered by the core, the same HTML the editor's preview shows. Plugins' blocks and shortcodes add their own markup, styled by their own stylesheets. Style these elements: paragraphs, `h2`–`h4` (each with an `id` such as `h-first-steps`, which links and tables of contents lead to: give them a `scroll-margin-top` if your header stays in place), `ul` and `ol` (nested), `blockquote` with an optional `cite`, `pre > code` (with a `language-…` class when the author chose one), `hr`, `figure > img` with an optional `figcaption`, and tables (from older posts). Inline text may hold `strong`, `em`, `code`, `a` and `br`.

## Functions and filters

| Name | What it does |
| --- | --- |
| `theme_asset("site.css")` | The address of a file in the theme's `assets/`, with its modification time as `?v=…`, so browsers fetch it again after an edit |
| `menu("primary")` | The menu in a location of `theme.toml`, as a tree; an empty list when the location has no menu (see [Menus](#menus)) |
| `theme_template("404", "index")` | The first of the theme's templates that exists, as a name to `include`, or none |
| `url("/about")` | An absolute address on the site |
| `route("blog::show", post.slug)` | The address of a core route: `home::show`, `blog::index`, `blog::show`, `category_archives::show`, `tag_archives::show`, `search::index`, `feeds::show` |
| `head()` | The page's `<head>` metadata (see [The `<head>`](#the-head)) |
| `date(format, tz=…)` | Formats a date with strftime directives: `post.published_at\|date(site.date_format, tz=site.timezone)` |
| `hook("post.after_content")` | What plugins put in a place of the page, as sanitized HTML; nothing when no plugin uses it (see [Places for plugins](#places-for-plugins)) |

Everything is escaped as HTML unless the core marks it as trusted (`body`, `head()` and `hook(..)`). Don't use `|safe` on anything else.

## Places for plugins

Plugins add things around a post's or a page's content, such as a reading time or share links, in the places a theme offers with `hook(..)`. The core sanitizes what they return, as it does `body`. A theme that leaves a place out simply doesn't show what plugins put there.

| Place | Where it belongs |
| --- | --- |
| `hook("post.before_content")` | In `single`, just before `{{ body }}` |
| `hook("post.after_content")` | In `single`, just after `{{ body }}` |
| `hook("page.before_content")` | In `page`, just before `{{ body }}` |
| `hook("page.after_content")` | In `page`, just after `{{ body }}` |
| `hook("scripts")` | In the layout, just before `</body>`: plugins' scripts |

```jinja
<div class="content">{{ hook("post.before_content") }}{{ body }}{{ hook("post.after_content") }}</div>
```

Plugins' scripts go where the layout puts `{{ hook("scripts") }}`, just before `</body>`; their stylesheets come with `{{ head() }}`. A page links them only when a plugin showed something on it.

Plugins may also add `<meta>` tags, which `{{ head() }}` renders with the rest.

## Menus

Declare the places your templates show menus in `theme.toml`, then render each place with `menu(location)`. Each link has:

| Field | What it holds |
| --- | --- |
| `label` | The text to show |
| `url` | The address, worked out when the page renders, so links follow renamed pages and posts |
| `current` | The link leads to the page being shown, or to a page above it (for highlighting the section) |
| `is_page` | The link leads exactly to the page being shown: give it `aria-current="page"` |
| `children` | The links under it, up to three levels in all |

Links whose target the site doesn't show (a draft, something in the trash or deleted, a page under an unpublished page) are left out with the links under them. A recursive partial renders any depth:

```html
{#- parts/menu-item.html -#}
<li{% if link.current %} class="is-current"{% endif %}>
    <a href="{{ link.url }}"{% if link.is_page %} aria-current="page"{% endif %}>{{ link.label }}</a>
    {%- if link.children %}
        <ul>{% for link in link.children %}{% include "parts.menu-item" %}{% endfor %}</ul>
    {%- endif %}
</li>
```

```html
{#- in the layout -#}
{%- set primary = menu("primary") %}
{%- if primary %}
<nav aria-label="Main">
    <ul>{% for link in primary %}{% include "parts.menu-item" %}{% endfor %}</ul>
</nav>
{%- endif %}
```

## Static files

Files in `assets/` are served at `/themes/{slug}/{path}`: `themes/my-theme/assets/css/site.css` is `/themes/my-theme/css/site.css`. Nothing outside `assets/` is served (not `views/`, `theme.toml` or `screenshot.png`), and neither are files or folders whose names start with a dot.

Link them with `theme_asset(..)`: addresses with its `?v=` are cached by browsers for a year, others for five minutes. Inside a stylesheet, use paths relative to the stylesheet (`url(fonts/inter.woff2)`).

Themes are plain files with no build step: write CSS and JavaScript that browsers run as they are. If you'd rather use a build tool, commit its output to `assets/`.

## Scripts, styles and the Content Security Policy

Public pages carry a Content Security Policy that runs scripts and loads styles, fonts and frames only from the site itself (`script-src 'self'`, `style-src 'self'`). Pages come from the page cache, the same for every guest, so the policy can't trust a per-request nonce, and `csp_nonce()` doesn't help on the public site. Images may come from anywhere over HTTPS and as `data:` addresses. So:

- Put scripts and styles in `assets/` and link them with `theme_asset(..)`. An inline `<script>` or `<style>` doesn't run.
- No `style="…"` attributes and no `onclick="…"` or other `on…` handlers: browsers ignore them. Use classes, and add listeners from a script file.
- Fonts, scripts and styles from other sites (a font service, a CDN) are refused; copy them into `assets/`.

Browsers report what the policy blocks in the developer console. A site owner can send the policy as report-only (`CSP=report-only`) while trying a new theme.

## Error pages

A missing page renders the theme's `404.html`, or its `index.html`, with `status` (`404`) and `message`. The `<head>` already says `noindex`. A server error renders the theme's `500.html` when it has one, with the same variables; otherwise the core shows a plain page of its own. Keep `500.html` simple: it renders when something has already failed, so avoid anything that might fail again.

## Overriding a theme without editing it

To change one template of someone else's theme and keep the theme updatable, put your version in the application at `resources/views/vendor/{slug}/`, with the same path as in the theme's `views/`. For example, `resources/views/vendor/anvil/single.html` replaces Anvil's `views/single.html`, and `resources/views/vendor/anvil/parts/post-card.html` replaces one partial. Every other template still comes from the theme.

## Themes and the page cache

Visitors who aren't signed in get pages from the page cache: the finished HTML is kept and served to every guest until something on the site changes. So a template must render the same page for every guest. Anything that should differ between visitors (a greeting, the time of day) belongs in JavaScript that runs in the browser.

After editing a theme's files on a live site, clear the cached pages in **Settings → General → Cached pages**. Saving anything in the admin clears them by itself.

## Checklist for a new theme

- `theme.toml` with a `name` and a `version`, and `views/index.html` that copes with any page's data.
- A layout with `<html lang="{{ site.language }}">`, `{{ head() }}`, a skip link to the content, and the `header`, `nav`, `main` and `footer` landmarks.
- Templates for the pages you care about: `single`, `page`, `archive`, `search`, `404`.
- Styles for every content block, both colour schemes if you support them, and a visible focus outline.
- No inline scripts, styles or `on…` handlers: the console shows no Content Security Policy errors.
- The places for plugins around `{{ body }}` in `single` and `page`, and `{{ hook("scripts") }}` before `</body>` in the layout.
- `screenshot.png` at 1200×900.
- Try it: activate it, then visit the home page, a post, a nested page, a category, a tag, a search, a missing page and a page of a list after the first.
