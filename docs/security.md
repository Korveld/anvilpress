# Security

What AnvilPress does to keep a site safe without any setup, what you need to set up on a production server, and what
the Content Security Policy means for themes. To report a vulnerability, see [SECURITY.md](../SECURITY.md).

## What AnvilPress does by default

### Signing in

- Passwords are at least 12 characters and at most 72 bytes (bcrypt ignores anything longer, so AnvilPress refuses
  it rather than cut it silently). They are stored as bcrypt hashes with cost 12 (`BCRYPT_ROUNDS`).
- Guessing is slowed twice: 5 attempts a minute for one email from one address, and an account lock after 10 failed
  sign-ins within an hour from anywhere. A locked account allows one attempt every 6 minutes until an hour passes
  without failures, and the right password doesn't get in during the lock either. The message is the same whether
  the email exists or not. `laravel user:unlock {email}` lifts a lock early.
- Two-factor sign-in with an authenticator app (TOTP) is available to every user in **Profile → Two-factor
  sign-in**, with one-time recovery codes. A code is never accepted twice, and wrong codes count towards the account
  lock. An admin can turn it off for a user who lost their phone. It is optional: AnvilPress doesn't force it on any
  role yet.
- Signing in starts a new session. Changing a password signs the user out everywhere else; a password an admin sets
  signs the user out everywhere.
- Sessions end after 120 minutes without activity (`SESSION_LIFETIME`); "Remember me" lasts 30 days.

### Roles

Authors write and publish their own posts and upload files; editors manage everyone's posts, pages, categories, tags
and media folders; admins also manage users, settings, themes and menus, and read the activity log. An admin can't
demote or delete themselves, so a site always keeps an admin. Every admin route is tested against every role.

### The activity log

**Activity** in the admin (admins only) shows who changed what and when: content, media, menus, users, settings and
themes, sign-ins, failed sign-ins and locks, with the address and browser they came from. It names the fields that
changed, never their values, so no content, passwords or codes end up in it. Entries are kept for 90 days. What was
done through the [API](api.md) names the token as well as its owner.

### API tokens

A token for the [API](api.md) acts with its owner's role, and may be limited to reading. Making one takes the password.
AnvilPress shows it once and stores only its SHA-256 hash. The API ignores the session's cookies, so another site can't
use it through a signed-in browser, and without a token it gives only what the site shows. Tokens can't manage users,
settings, menus, themes, plugins or profiles.

A token asks for no two-factor code and keeps working after its owner changes their password. If an account may have
been broken into, revoke its tokens too: its owner does it in their profile, an admin on the user's page. Deleting the
user deletes them.

### Requests from other sites

Every form and script request that changes something carries a CSRF token, and a request from another site gets
`403`. Session cookies are `HttpOnly` and `SameSite=Lax`, and `Secure` when `APP_URL` starts with `https://`. Signing
out is a `POST`, and no `GET` request changes anything.

### What people write

Templates escape everything they print. Post and page content is a document of blocks whose text may hold only
`strong`, `em`, `code`, links and line breaks; it is checked when saved and cleaned again when shown. Links may be
`http`, `https`, `mailto` or addresses on the site, never `javascript:` or `data:`. Content imported as Markdown is
cleaned with [ammonia](https://github.com/rust-ammonia/ammonia). Queries bind every value; nothing builds SQL from
text.

### Uploaded files

A file's type comes from its contents, never its name, and its name keeps only letters, digits, `-` and `_`: a file
called `shell.php.png` is stored as `shell-php.png`, and a PNG called `page.html` as `page.png`. The library takes
JPEG, PNG, GIF, WebP, PDF and SVG files up to 10 MB, and images up to 12000 pixels on a side; larger pictures are
refused before anything decodes them.

An SVG can carry scripts, so AnvilPress rewrites it on upload, keeping only drawing: no scripts, event handlers,
embedded HTML, images, animation or links to other files, and no DTD. The cleaned file is what gets stored.

Files are served with their own type, `X-Content-Type-Options: nosniff` and `Content-Security-Policy: sandbox;
default-src 'none'`, so even a file opened by its address runs nothing.

### Security headers

Every response carries:

| Header | Value |
| --- | --- |
| `Content-Security-Policy` | see [below](#the-content-security-policy) |
| `Strict-Transport-Security` | `max-age=31536000`, over HTTPS only |
| `Referrer-Policy` | `strict-origin-when-cross-origin` |
| `Permissions-Policy` | `camera=(), microphone=(), geolocation=()` |
| `Cross-Origin-Opener-Policy` | `same-origin` |
| `X-Frame-Options` | `SAMEORIGIN` |
| `X-Content-Type-Options` | `nosniff` |

### The public site

Visitors who aren't signed in get no cookies and no session, and the site has no forms that change anything, so
there is nothing to steal or forge. Their pages come from the page cache.

### Plugins

A plugin runs in a sandbox: no files, no environment, no network beyond the hosts its manifest names, and limits on
time and memory. What else it reaches is a list an admin confirms before turning it on, and again when an update asks
for more ([the plugins guide](plugins.md#permissions) describes each permission).

One thing isn't a permission: **a plugin that works on posts as they're written sees drafts.** Hooks such as
`post.saved` hand it every post that's saved, published or not, and its blocks and shortcodes get the text for the
editor's preview. The dialog that turns such a plugin on says so. A plugin that also has a permission such as
`http:api.example.com` could send that text there, so turn on only plugins you trust with what you haven't published
yet.

### Dependencies

CI checks the Rust and npm dependencies for known vulnerabilities on every push and once a week (`cargo audit`,
`npm audit`), and that every Rust dependency's license is compatible with the AGPL (`cargo deny`). Dependabot opens
updates weekly.

## Setting up a production server

- **Serve the site over HTTPS only**, and set `APP_URL` to its `https://` address. That makes cookies `Secure` and
  turns on HSTS.
- **`APP_ENV=production` and `APP_DEBUG=false`.** Debug pages show your code, settings and the request to anyone who
  causes an error. In production, AnvilPress answers only requests for the host in `APP_URL`.
- **`APP_KEY`**: generate it once with `laravel key:generate` and keep it secret and backed up. It signs and encrypts
  cookies and encrypts two-factor secrets and recovery codes: lose it and everyone has to set up two-factor sign-in
  again; leak it and someone can forge sessions. To replace it, move the old key to `APP_PREVIOUS_KEYS` first.
- **HSTS**: `HSTS_MAX_AGE` (in seconds, a year by default) is how long browsers refuse plain HTTP after a visit. Start
  lower, such as `300`, until you are sure HTTPS works everywhere on the domain; `0` makes browsers forget.
- **Behind a reverse proxy or load balancer** that terminates TLS, list its addresses with
  `middleware.trust_proxies([...])` in `src/app.rs`. Until you do, AnvilPress sees plain HTTP from the proxy: no HSTS,
  and the proxy's address instead of the visitor's in the activity log and the sign-in limits.
- **Don't let the web server run anything from `storage/`.** Uploads live in `storage/app/media`; let AnvilPress serve
  them, or, if the proxy serves them itself, send the same `nosniff` and `sandbox` headers and never pass them to PHP
  or CGI.
- **Turn on two-factor sign-in** for every admin and editor account, and keep the recovery codes somewhere safe.
- **`CORS_ALLOWED_ORIGINS`** names the sites whose scripts may read the API; leave it empty unless you have one.
- **Watch Activity** for sign-in failures and locks, and for changes nobody remembers making.
- **Back up** the database and `storage/app` together.

## The Content Security Policy

A Content Security Policy tells the browser what a page may load and run. If something gets onto a page that
shouldn't be there, such as a script in a comment that slipped past every other check, the browser refuses to run it.
AnvilPress sends two policies:

- **The admin** runs only scripts and styles that carry a random value made for that one request (a nonce), and what
  those scripts load. Images may come from anywhere over HTTPS, since posts may show them by address.
- **The public site** runs scripts and styles only from the site's own files: `script-src 'self'`, `style-src
  'self'`. Guests' pages come from the page cache, the same for everyone, so a nonce in them would be no secret.
  Images may come from anywhere over HTTPS and as `data:` addresses.

Both forbid plugins (`object-src 'none'`), framing by other sites (`frame-ancestors 'self'`), changing the page's base
address and sending forms to other sites. Neither allows `eval` or inline `style="…"` and `onclick="…"` attributes.

A plugin's own page in the admin (the permission `admin:ui`) gets a third, stricter policy. It is shown in a sandboxed
frame without an origin, so its scripts can't read the admin's page, cookies or tokens, and `connect-src 'none'` keeps
them off the network. It asks the admin for things over a small bridge, which checks every message; the plugin's
actions are sent by the admin itself, with the signed-in person's role checked as for any form. The frame's policy is
sent whatever `CSP` says, but it's the admin's own policy that stops a frame from opening another site: keep `CSP=on`
if you use such plugins.

For theme authors this means: scripts and styles go in the theme's `assets/` and are linked with `theme_asset(..)`;
no inline `<script>`, `<style>`, `style="…"` or `on…` handlers, and no fonts or scripts from other sites. The
[themes guide](themes.md#scripts-styles-and-the-content-security-policy) has the details.

`CSP` sets how the policy applies:

| `CSP` | Means |
| --- | --- |
| `on` (default) | Browsers enforce the policy. |
| `report-only` | Browsers only report in the developer console what the policy would block. Use it to try a new theme on a live site. |
| `off` | No policy, for when a proxy in front of AnvilPress sends its own. |
