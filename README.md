# AnvilPress

[![CI](https://github.com/Korveld/anvilpress/actions/workflows/ci.yml/badge.svg)](https://github.com/Korveld/anvilpress/actions/workflows/ci.yml)

**AnvilPress** is a WordPress-style content management system written in Rust on top of [Laravel for Rust](https://laravel.com/rust/docs). The name comes from the anvil that sites are forged on and the press that publishes them.

> ⚠️ AnvilPress is in early development and is not ready for production use.

## Why

WordPress is convenient, but its usual weak spots (vulnerable plugins, XSS, SQL injection, a poorly protected admin panel) show up on site after site. AnvilPress keeps the familiar WordPress model of posts, pages, categories, media, themes and plugins, and makes **security the default behavior** rather than something you bolt on with plugins.

## Features

What works today:

- **Content**: posts and hierarchical pages, categories and tags, scheduled publishing, a trash.
- **Admin panel**: content management, a media library with folders, users and roles (admin / editor / author), site settings, a light and a dark theme.
- **Block editor**: our own block editor for posts and pages (paragraphs, headings, lists, quotes, code, images), usable with the keyboard and a screen reader, with no third-party editor engine.
- **Themes**: a theme is a folder of MiniJinja templates and static files, picked by a WordPress-style template hierarchy and switched from the admin panel without a restart. The base theme, Anvil, is a minimal, accessible blog. See [Themes](#themes).
- **Public site**: pages at the paths of their slugs (`/company/team`), category and tag archives, pagination, a home page that shows the latest posts or a chosen page, and menus built in the admin.
- **Search**: published posts, matched in the site's language (PostgreSQL stems the words, so “smith” finds “smiths”).
- **SEO**: titles, descriptions, canonical addresses, Open Graph and Twitter tags, JSON-LD, `sitemap.xml`, an RSS feed and `robots.txt`.
- **Speed**: guests' pages come from a page cache that any change in the admin clears at once; the public site sets no cookies.
- **Plugins**: sandboxed WebAssembly modules that change content, react to events, and add blocks, shortcodes, admin pages, editor panels, dashboard cards and list columns, each reaching only what an admin agreed to. See [Plugins](#plugins).
- **API**: a JSON API for headless sites, scripts and apps, with personal tokens that can be limited to reading. See [API](#api).
- **Security**: an account lock against password guessing, optional two-factor sign-in with an authenticator app, an activity log of who changed what, a strict Content Security Policy and other security headers, uploads checked by their contents with SVGs cleaned, and every admin route tested against every role. See [Security](#security).

Planned:

- **Deployment**: a single binary, a Docker image, migrations on startup and a health-check endpoint.
- **WordPress migration**: WXR import and redirects from old WordPress URLs.

## Themes

A theme lives in `themes/{slug}/`: a `theme.toml` manifest, MiniJinja templates in `views/`, static files in `assets/` and a `screenshot.png`. Copy a theme's folder there, restart the app, and activate it under **Themes** in the admin panel. Themes need no build step.

[docs/themes.md](docs/themes.md) explains how to write one: the template hierarchy, the data each template receives, menus, static files, error pages and overriding a theme's templates without editing them.

## Plugins

A plugin lives in `plugins/{slug}/`: a `plugin.toml` manifest and a `plugin.wasm` module, plus styles, scripts and admin pages if it has any. Copy a plugin's folder there, restart the app, and turn it on under **Plugins** in the admin panel, which first shows what the plugin may reach. It runs in a sandbox with limits on time and memory; one that fails is skipped, and turned off if it keeps failing.

[docs/plugins.md](docs/plugins.md) explains how to write one, in Rust with the SDK or in any language Extism has a PDK for. [examples/plugins](examples/plugins/README.md) has three to start from: a reading time, a table of contents and publishing statistics. Plugins and themes may be under any license, thanks to an exception to the AGPL ([LICENSE-EXCEPTION.md](LICENSE-EXCEPTION.md)).

## API

`/api/v1` gives published posts, pages, categories, tags and menus as JSON to anyone, with the content as blocks and as HTML. With a token from **Your profile → API tokens**, it also does what the token's owner may do in the admin: write, publish and trash posts and pages, manage categories and tags, and upload files.

```sh
curl https://example.com/api/v1/posts
```

[docs/api.md](docs/api.md) describes the endpoints, tokens, limits, and how to let scripts on other sites use the API.

## Installing

The image [`korveld/anvilpress`](https://hub.docker.com/r/korveld/anvilpress) runs on any server with Docker, on amd64 and arm64. [docs/docker.md](docs/docker.md) has the steps:

- **Coolify**: paste [`docker/coolify.yaml`](docker/coolify.yaml), set the domain and deploy.
- **Docker Compose**: [`docker/compose.yaml`](docker/compose.yaml) comes with PostgreSQL and HTTPS from Caddy.

Until 0.1.0 is released, use the tag `edge`, the development branch: `latest` comes with the release.

## Security

AnvilPress closes WordPress's usual holes by default rather than with plugins:

- **Signing in**: passwords of at least 12 characters, bcrypt, a per-account lock after repeated failures, and optional TOTP two-factor sign-in with recovery codes.
- **Roles**: authors, editors and admins, with a test that checks every admin route against every role.
- **Activity log**: who changed what and when, including sign-ins and failures, without ever storing values or secrets.
- **Input and output**: escaped templates, block content limited to a few inline tags and cleaned again when shown, CSRF protection on every change, and queries that never build SQL from text.
- **Uploads**: types from the file's contents, never its name; SVGs rewritten to plain drawing; files served in a sandbox.
- **Headers**: a Content Security Policy (with a per-request nonce in the admin, and only the site's own files on the public site), HSTS over HTTPS, and referrer, permissions and opener policies.
- **Plugins**: a WebAssembly sandbox without files, environment or network beyond the hosts an admin agreed to.
- **API**: personal tokens stored as hashes, the same role checks as in the admin, and no use of the admin's session.
- **Dependencies**: `cargo audit`, `npm audit` and `cargo deny` in CI, and Dependabot.

[docs/security.md](docs/security.md) describes what AnvilPress does and what to set up on a production server: HTTPS, `APP_KEY`, HSTS, proxies and two-factor sign-in for admins. To report a vulnerability, see [SECURITY.md](SECURITY.md).

## Stack

| Layer | Technology |
| --- | --- |
| Backend | Rust, [Laravel for Rust](https://laravel.com/rust/docs) |
| Database | PostgreSQL |
| Templates | MiniJinja |
| Admin panel | MiniJinja + Alpine.js / htmx; the content editor is an Inertia + React page |
| Plugins | WebAssembly via [Extism](https://extism.org) |

## Roadmap

| Stage | Scope | Status |
| --- | --- | --- |
| 0 | Setup: project scaffold, Docker, CI | ✅ Done (v0.0.1) |
| 1 | Core: users, roles, posts, pages, taxonomies | ✅ Done (v0.0.2) |
| 2 | Admin panel and media | ✅ Done (v0.0.3) |
| 3 | Block editor | ✅ Done (v0.0.4) |
| 4 | Public site and themes | ✅ Done (v0.0.5) |
| 5 | Security hardening | ✅ Done (v0.0.6) |
| 6 | Extensibility: hooks, plugins, REST API | ✅ Done (v0.0.7) |
| 7 | Deployment | ⏳ Planned |

## Branches and versions

- `main` holds the latest finished version; each one is tagged (`v0.0.1`, …).
- Development happens in version branches: `0.0.1`, `0.0.2`, and so on.

## Development

### Requirements

- [Rust](https://rustup.rs) via rustup: the toolchain version is pinned in `rust-toolchain.toml` and installed automatically
- [Node.js](https://nodejs.org) 22.18+ or 24.11+
- [Docker](https://docs.docker.com/get-docker/) with Compose, for PostgreSQL (or your own PostgreSQL 18 server)
- [Laravel CLI](https://laravel.com/rust/docs/installation#installing-the-laravel-cli) (optional; without it, use `cargo run -- <command>` instead of `laravel <command>`)

### Getting started

```shell
git clone https://github.com/Korveld/anvilpress.git
cd anvilpress
git switch 0.1.0    # the current development branch

npm run setup       # .env, PostgreSQL in Docker, npm packages, APP_KEY, migrations
laravel user:create # the first admin account (there is no public registration)
laravel dev         # app, queue worker and Vite
```

`npm run setup` is safe to run again: it keeps an existing `.env` and `APP_KEY` and only applies new migrations. To use your own PostgreSQL instead of Docker, copy `.env.example` to `.env`, point `DATABASE_URL` at your server and run `npm run setup -- --no-docker`.

The app runs at <http://127.0.0.1:8000>. It rebuilds and restarts when Rust code or `.env` changes, and Vite hot-reloads the frontend.

If port 5432 is taken, set `FORWARD_DB_PORT` in `.env` and update the port in `DATABASE_URL` to match. Stop the database with `docker compose stop`; `docker compose down -v` also deletes its data.

### Commands

| Task | Command |
| --- | --- |
| Set up a fresh checkout | `npm run setup` |
| Start the app, queue worker and Vite | `laravel dev` (or `npm run dev`) |
| Start or stop the database | `docker compose up -d --wait` / `docker compose stop` |
| Run tests | `cargo test` (filter by name: `cargo test posts`) |
| Run frontend unit tests | `npm test` |
| Run browser tests | `npm run test:browser` (Playwright, with accessibility checks by axe; build assets first with `npm run build`) |
| Lint Rust | `cargo clippy --all-targets -- -D warnings` |
| Format Rust | `cargo fmt` (check only: `cargo fmt --check`) |
| Typecheck frontend | `npm run types:check` |
| Lint and format frontend | `npm run check` (fix: `npm run check:fix`) |
| Build frontend assets | `npm run build` |
| Run migrations | `laravel migrate` (rebuild from scratch: `laravel migrate:fresh`) |
| Seed the database | `laravel db:seed` |
| List routes or commands | `laravel route:list`, `laravel list` |

Tests need the database container running. They use numbered copies of the database (`anvilpress_1`, `anvilpress_2`, …) and roll back every change, so your development data in `anvilpress` is not touched. Tests read `.env.testing` if it exists, otherwise `.env`.

Browser tests start the app themselves on port 8001 with a database of their own, `anvilpress_browser`, rebuilt and seeded on every run. Locally they run in your installed Google Chrome, so it needs to be installed; CI installs Chromium instead.

Before opening a pull request, make sure `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run check` and `npm test` pass. If you add or update a Rust dependency, run `cargo deny check` too ([cargo-deny](https://github.com/EmbarkStudios/cargo-deny): licenses compatible with the AGPL, crates only from crates.io).

To report a vulnerability, see [SECURITY.md](SECURITY.md).

## License

AnvilPress is free and open-source software licensed under the [GNU Affero General Public License v3.0 or later](LICENSE) (AGPL-3.0-or-later).

In short: you can use, study, modify and share AnvilPress freely. If you run a modified version of AnvilPress as a network service, you must offer its source code to the users of that service.

Plugins and themes that use only AnvilPress's public extension interfaces are covered by an [additional permission](LICENSE-EXCEPTION.md): their authors may license them however they like, including commercially.
