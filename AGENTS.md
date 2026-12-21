# AnvilPress

AnvilPress is a WordPress-style CMS built on Laravel for Rust. Pages are server-rendered MiniJinja views; Inertia + React + TypeScript is used only for the content editor. Tailwind styles both.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, auth, routing, and middleware.
- `src/routes/` — Route definitions (`web.rs`, `api.rs`, `channels.rs`).
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Application middleware (including `HandleInertiaRequests`).
- `src/models/` — Database models and factories.
- `src/config/` — Application configuration structs.
- `src/console/` — Console commands.
- `src/events/` & `src/listeners/` — Application events and listeners.
- `database/migrations/` — Database migrations.
- `resources/views/` — MiniJinja views: admin panel layouts, pages, components (macros) and htmx fragments, and the error pages that hand over to the theme.
- `themes/{slug}/` — Public site themes: `theme.toml`, `views/`, `assets/`, `screenshot.png`. `anvil` is the base theme. `docs/themes.md` is the guide for theme authors: keep it in step when templates get new data or functions.
- `resources/js/pages/` — Inertia React page components (the content editor only).
- `tests/` — Feature and direct component tests (`#[laravel::test]`).

## Commands

- Run tests: `cargo test` (filter by name, e.g. `cargo test posts`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run -- <command>` if the `laravel` CLI is not installed
- Lint Rust: `cargo clippy --all-targets`
- Format Rust: `cargo fmt`
- Check dependencies: `cargo deny check` (licenses compatible with AGPL-3.0, crates.io only, no wildcards; `deny.toml`) and `cargo audit`. A dependency under a license `deny.toml` doesn't list needs its compatibility checked before it's added there.
- Typecheck frontend: `npm run types:check`
- Lint/format frontend: `npm run check` / `npm run check:fix`
- Frontend unit tests: `npm test` (Vitest through `vp test`, jsdom; `resources/js/**/*.test.ts`, next to the code they test)
- Browser scenarios: `npm run test:browser` (Playwright, `tests/browser/*.spec.ts`, with axe accessibility checks of the public site in `site.spec.ts`; starts the app itself on port 8001 with a database of its own, `anvilpress_browser`, rebuilt and seeded each run — build the assets first with `npm run build` unless `npm run dev` is running)
- Build frontend assets: `npm run build` (or `npm run build:ssr` for SSR)
- Regenerate admin icons: `npm run icons`

## Templates: MiniJinja first, Inertia only for the editor

- Render admin pages with `view(...)` and MiniJinja templates under `resources/views/`, public pages with the active theme (below). Do not add Inertia pages or `inertia::render` calls except for the content editor. This overrides the Inertia-first examples in the framework docs and skills.
- Build reusable UI as MiniJinja macros (`attributes(attrs).merge(...)`), and share layouts through `{% extends %}`.
- Admin pages extend `admin.layouts.app` and use the components in `resources/views/admin/components/ui.html` (buttons, fields, table, badges, pagination, alerts, confirm dialog, stat cards). Show every new component on the styleguide page (`/admin/styleguide`).
- Style with the palette tokens from `resources/css/admin.css` (`bg-surface`, `text-fg-secondary`, `border-line`, `bg-accent`, `text-success`, …), never raw colours, so both themes keep working.
- The content editor (`resources/js/pages/Editor.tsx`, shared by posts and pages through its `kind` prop) is the only Inertia page. Its root view loads the same `admin.css`, so React components use the same palette tokens; shared React pieces live in `resources/js/components/`. Actions that end on a MiniJinja page (moving to the trash, deleting for good, going back to the list) use plain forms and links, since an Inertia visit can't show a server-rendered page.
- Post and page content is a block document (`support::blocks::Document`, a `jsonb` column), like Gutenberg. Read what the editor sends with `admin::editor::content` (it runs `Document::parse`, which checks and cleans every block), render it only with `hooks::render_content` (`blocks::render` through the `content.render` filter; the same for the public site, the feed and the editor preview), and use `blocks::to_plain_text` for descriptions. Text inside a block is limited HTML (`strong`, `em`, `code`, `a href`, `br`); Markdown that has no block is kept as a `classic` block and rendered by `support::markdown::render`. `blocks::from_markdown` converts Markdown into blocks.
- The editor's blocks live in `resources/js/blocks/`: `types.ts` mirrors the Rust types, `registry.ts` is where block types register (each module in `library/` registers its built-in blocks), `BlockEditor.tsx` holds the document and gives each block's `Edit` its actions (split, merge, replace, exit, remove), and `RichText.tsx` edits a block's text with `contenteditable`. Each block declares in the registry how it is made from text (`variants`), its typing shortcuts (`shortcuts`) and search words (`keywords`); the block menu (`/` and `+`, `BlockMenu.tsx`) and the block's own menu (`BlockOptions.tsx`: the handle with Turn into, move, duplicate and delete, and drag and drop) are built from those. Blocks that aren't text use `library/BlockFrame.tsx`; blocks ask for media through `MediaContext` (`media.tsx`), never the picker directly. Keep list operations in `list.ts` free of React. Every change to the blocks goes through `dispatch` in `BlockEditor.tsx`, which records it in the document's undo history (`history.ts`); never change a block's data another way, or undo will skip it. Pasting goes through `paste.ts`: HTML becomes blocks on the client, Markdown on the server (`POST /admin/block-conversions`, the same `blocks::from_markdown`). Inline formatting (`format.ts`) works on `Range`s, not `document.execCommand`, and ends with an `input` event so `RichText` normalizes the result; floating UI over the editor renders through a portal to `body`, since the editor sits inside the page's form. Keep the editor usable without a mouse and with a screen reader: every mouse action needs a key or a menu item, every control a label, and every change of the document's shape an announcement (`setAnnouncement`). `content` is exempt from `TrimStrings` and `ConvertEmptyStringsToNull` (`src/app.rs`), since spaces and empty fields are part of a document.
- Icons come from Lucide: add the name to `scripts/icons.mjs`, run `npm run icons`, then use `{{ icon("name") }}` from `admin.components.icons`.
- Use Alpine.js and htmx for interactivity. Serve partial updates by rendering a named block of the same view with `.fragment(...)` / `.fragment_if(...)` instead of creating separate fragment templates.
- Pass data to Alpine components in a `data-` attribute (auto-escaped text, JSON built in the handler) and to inline scripts with the `|js` filter; never put `tojson` inside a double-quoted attribute.
- Output is escaped by default. Mark HTML as trusted only after sanitizing it, and pass it with `with_html(Html::raw(...))` rather than `|safe` on raw user content.
- Every form posting to a `web` route includes `{{ csrf_field() }}`.
- Templates are not checked by the compiler, so every admin page needs an HTTP test that renders it (`assert_view_is`, `assert_see`).

## Public site and themes

- The public site renders only through the active theme (`support::themes`): get it with `themes::current()` and render with `theme.view(Template::…, data)`, which picks the most specific template the theme has (`single-{slug}` → `single` → `index`, as WordPress's template hierarchy). Never add public templates to `resources/views/`; only core views that no theme should change live there (error page fallbacks, `seo/` for the sitemap and the feed).
- A theme's templates name their siblings without the namespace (`{% extends "layout" %}`), and `theme_asset("site.css")` links a file from its `assets/`. Themes are found when the application starts; tests also load the fixture themes in `tests/fixtures/themes/` (`THEMES_PATHS` in `src/testing.rs`). `docs/themes.md` documents what templates receive: update it with the data.
- Pages are the web group's fallback (`site_pages::show`), so every route and every file in `public/` comes first; a new public route's first segment belongs in `RESERVED_SLUGS`, so no root page takes it.
- Lists of posts are a page of cards from `support::listings` (`latest`, `latest_where`, `Feed::of`: the cover, date, summary and categories, plus `pagination` for the theme's `parts/pagination`). Their routes sit behind `canonical_page`, which sends `?page=1` to the address without it and answers malformed page numbers with 404.
- Search (`/search`) pages through `support::search::posts`: a full-text search in the site language's PostgreSQL configuration (`text_search_config`), not the framework's `Post::search`, which only knows `english`. `Post::search_text` is the content as plain text for it, kept current by `Post`'s model hooks, so never write it by hand; the full-text index is rebuilt for the new configuration when the site's language changes.
- Menus reach templates as `menu("primary")`, the tree of the menu in that location of the theme's `theme.toml` (`support::menus`: addresses worked out at render time, items whose target the site doesn't show left out). The admin edits a menu as a flat list with depths (`resources/js/menus/tree.ts`, pure and unit-tested; `menus/editor.ts` is the Alpine component), and `actions::menus` checks and saves it.
- The `<head>` comes from the framework's `head()`: `share_site_settings` merges `support::seo::defaults` (title template `%s – {site}`, canonical, Open Graph, Twitter, the feed link, `noindex` when the site discourages search engines), and each public handler merges its own title, description, tags and JSON-LD with `head::merge`. A theme's layout renders `{{ head() }}` and never writes `<title>` or meta tags itself.
- The public site starts no session (its routes skip `StartSession` and CSRF) and passes through `public_site()` in `src/routes/web.rs`: an ETag, then `serve_cached_pages`, then `share_site_settings` (settings, theme and menus). Guests get no cookies, and their finished pages stay in the cache store under the cache's generation. Any change to what the site shows must retire them with `support::page_cache::flush`: model events do it for models (`listeners/page_cache.rs`), so call it yourself only after writes that dispatch none (bulk updates and deletes, upserts, pivot syncs).

## Hooks

- `support::hooks` is the registry of actions and filters that plugins (and the core) take part through, like WordPress's; `support::hooks::catalog` lists every hook with its value, context or payload. The catalog is a public interface under the plugin exception: describe every hook in `docs/plugins.md`, and change a name or a shape only with `hooks::API_VERSION`. Handlers exchange JSON; one that fails or returns what its hook doesn't accept is skipped and logged, never breaking the request, and what they return is checked like input from the admin (`Filter::accept`, HTML through `hooks::clean`).
- Actions come from model events (`listeners/hooks.rs`), so any new place that saves a post, a page or a file tells them without more code; a write that dispatches no events must dispatch the action itself.
- Content reaches the site, the feed and the preview through `hooks::render_content`, a post's summary through `hooks::excerpt`, a public page's extra meta tags through `hooks::head(template.kind(), id)`, and the slots around content through `hooks::content_slots` and `.with_value(hooks::SLOTS, …)`; themes show slots with `{{ hook("…") }}` (`docs/themes.md`). Saving from the editor passes `post.saving` / `page.saving` before the slug is made, and a refusal is a validation error.

## Security

- `docs/security.md` describes what AnvilPress does by default and what to set up in production; keep it in step with changes to signing in, roles, the activity log, uploads and headers. A new admin action needs a policy check, a row in `tests/permissions.rs`, CSRF (any non-`GET` web route has it), and an activity log entry (a model event or `activity::record`).
- The activity log (`support::activity`, the `activity_log` table, `/admin/activity` for admins) records who changed what. Model events write it (`listeners/activity.rs`), so saving a model needs nothing more; a write that dispatches no events (bulk updates and deletes, upserts, pivot syncs) calls `activity::record` or `activity::record_changes` itself, next to its `page_cache::flush`. Prefer saving rows one by one over a bulk write when each change should be logged (`publish_due`, `empty_trash`). An entry names the fields that changed, never their values: no content, passwords, tokens or secrets in `details`.
- Signing in (`admin::sessions::store`) checks the password with `auth.validate` and signs in with `auth.login`, not `auth.attempt`, because a user with two-factor sign-in (`support::two_factor`, TOTP) must pass the code page (`two_factor_challenges`) first. So it throttles per email and IP itself and dispatches `LoginFailed` and `LoginThrottled`, which the account lock (`support::lockout`) and the activity log listen to; keep those if you change it. Wrong two-factor codes count towards the lock too. `user:unlock {email}` lifts a lock.
- `tests/permissions.rs` holds a row for every admin route with what a guest, an author, an editor and an admin get from it (the page, `403`, or the sign-in page), with other people's things in the address; a new route fails it until it has its row. Check permissions in the input's `authorize(...)` or before reading the form, so a refused role gets `403` rather than validation errors.
- `tests/csrf.rs` walks `route:list`: every route that changes state must keep `PreventRequestForgery` (a cross-site request gets `403`), a `GET` route may only run `index`, `show`, `create` or `edit`, and every form that posts must hold `{{ csrf_field() }}`. Scripts send the token from the `csrf-token` meta tag as `X-CSRF-TOKEN`.
- Never build SQL from strings. Query with typed columns; search with the framework's `contains`, `starts_with` and `ends_with`, which escape `%`, `_` and `\`; compare names case-insensitively with `like(like::exactly(name))`. SQL written by hand (`db::raw!`, `tx.query`) is a string literal with values bound as `{value}` or `{...list}`, and names that can't be bound (a text search configuration) come from a fixed list, like `text_search_config`. `tests/sql_injection.rs` fails on hand-written SQL that isn't a literal.
- Trusted HTML has known places, and `tests/xss.rs` fails on new ones: `Html::raw` only on `blocks::render` output, directly or through `hooks::render_content` (and the two-factor QR code), `from_safe_string` only on hook output `support::hooks` cleaned, `|safe` only on the icons' fixed SVG paths, never `tojson` in a template. A block's text, its image URL (`http(s)` or a site path) and a code language are checked when saved and cleaned again when rendered; JSON in a `<script>` (JSON-LD, Inertia's page) must not contain a raw `<`.
- Every response carries a Content Security Policy, HSTS over HTTPS, a referrer policy and a permissions policy (`security_headers`, global; `CSP` and `HSTS_MAX_AGE` in `config::security`); a header a route sets itself wins. The admin's policy trusts a per-request nonce: an inline `<script>` or `<style>` in an admin view needs `nonce="{{ csp_nonce() }}"`, and `vite(..)` adds it to its tags. The public site's pages may come from the page cache, so their policy has no nonce: themes link scripts and styles from `assets/`. Nowhere `style="…"` or `on…=` handlers. Alpine is the CSP build (`@alpinejs/csp`), which evaluates no code: `x-data` names a component registered with `Alpine.data(...)`, and directives name properties or call methods (`choose('dark')`, `drop($event)`), so labels, classes and styles worked out from data are methods of the component, and data for it goes in a `data-` attribute. `tests/security_headers.rs` checks the templates, and the browser scenarios fail on any violation in the console (`tests/browser/fixtures.ts`: import `test` from there).
- Uploads are checked by their bytes, never their names (`actions::media::inspect`, the `LibraryFile` rule): the extension comes from the contents, images have a size limit read from the header and decode under `image::Limits`, and an SVG is kept only as `support::svg::sanitize` rewrote it. To accept a new type, add it there, not with `mimes(...)`. Files from the `media` disks carry the framework's `sandbox` CSP and `nosniff`; don't serve uploads another way.
- The TOTP secret and recovery codes are `Encrypted<T>` on `User`; never show the secret once setup is confirmed, and write bookkeeping such as `two_factor_last_step` with `.quietly()`.

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `inertia-frontend` — Building Inertia v3 + React + TypeScript pages, forms, shared props, and Vite Plus assets. Only for the content editor; see "Templates" above.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.
