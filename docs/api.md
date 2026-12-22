# The JSON API

Every AnvilPress site answers at `/api/v1`. Without a token it gives what the site shows its visitors, so a separate
front end (a headless site) or a mobile app can be built on it. With a token it does what the token's owner may do in
the admin with posts, pages, categories, tags and files.

```sh
curl https://example.com/api/v1/posts

curl https://example.com/api/v1/posts \
  -H "Authorization: Bearer anvil_…" \
  -H "Content-Type: application/json" \
  -d '{"title": "Hello", "content": {"version": 1, "blocks": [{"type": "paragraph", "data": {"text": "From the API."}}]}, "status": "published"}'
```

## Tokens

Make one in **Your profile → API tokens**. AnvilPress asks for your password, shows the token once and keeps only its
hash, so copy it right away. Send it with each request as `Authorization: Bearer {token}`.

- A token acts as you, with your role: an author's token writes the author's posts, an editor's everyone's. If your
  role changes, so does what the token may do.
- **Read only** tokens refuse everything that changes something, whatever your role.
- It expires after the time you choose, or never. Revoke it in the same place; admins see and revoke other people's on
  the user's page. A revoked or expired token gets `401` at once.
- **Changing your password doesn't revoke tokens**, and a token asks for no two-factor code. Revoke what you no longer use.
- No token manages users, settings, menus, themes, plugins or your profile.

The admin's session doesn't work here, with or without its cookies. The activity log names the token next to its
owner: “Ada via token “Mobile app””.

## Requests and answers

Send JSON (`Content-Type: application/json`), except for files. Dates are UTC, such as `2026-12-22T09:30:00Z`.

A list is one page of entries, 20 at a time unless `per_page` asks for another number, up to 100:

```json
{ "data": [], "page": 1, "per_page": 20, "total": 0, "last_page": 1 }
```

Filters go in the address: `?search=rust&page=2`. One with a value that makes no sense is ignored.

| Status | When |
| --- | --- |
| `200` | Here it is |
| `201` | Created; the answer is the new entry |
| `204` | Deleted; no body |
| `401` | A token is needed, or the one sent is wrong, revoked or expired (`WWW-Authenticate: Bearer`) |
| `403` | The token only reads, or its owner's role may not do this |
| `404` | There's no such thing, or you may not see it |
| `409` | The page has subpages, so it can't go to the trash |
| `422` | Some fields are wrong; `errors` lists the messages by field, and nothing was saved |
| `429` | Too many requests; `Retry-After` says how many seconds to wait |

## Endpoints

| | Guests | Token |
| --- | --- | --- |
| `GET /site` | yes | |
| `GET /menus` | yes | |
| `GET /posts`, `/posts/{id}`, `/posts/by-slug/{slug}` | published | and your drafts; editors see everyone's |
| `POST /posts`, `PATCH /posts/{id}`, `DELETE /posts/{id}` | | your own; editors change everyone's |
| `GET /pages`, `/pages/{id}`, `/pages/by-path/{path}` | published | editors see drafts |
| `POST /pages`, `PATCH /pages/{id}`, `DELETE /pages/{id}` | | editors |
| `GET /categories`, `/categories/{id}`, `/categories/by-slug/{slug}` | yes | |
| `POST /categories`, `PATCH /categories/{id}`, `DELETE /categories/{id}` | | editors |
| `GET /tags`, `/tags/{id}`, `/tags/by-slug/{slug}` | yes | |
| `POST /tags` | | everyone |
| `PATCH /tags/{id}`, `DELETE /tags/{id}` | | editors |
| `GET /media`, `/media/{id}`, `POST /media` | | everyone |
| `DELETE /media/{id}` | | your own; editors delete everyone's |
| `GET /me` | | whose token it is, and what it may do |

What editors may do, admins may too.

### Posts

Filters: `status` (`published`, the default, `draft`, `scheduled` or `any`), `author`, `category` and `tag` (ids),
`search`, `order` (`newest` or `oldest`), `content=true` to get each post's content (then up to 20 a page).

```json
{
  "id": 12,
  "status": "published",
  "title": "Hello",
  "slug": "hello",
  "url": "https://example.com/blog/hello",
  "excerpt": "",
  "summary": "From the API.",
  "author": { "id": 1, "name": "Ada" },
  "categories": [{ "id": 3, "name": "News", "slug": "news" }],
  "tags": [],
  "featured_media": null,
  "published_at": "2026-12-22T09:30:00Z",
  "created_at": "2026-12-22T09:30:00Z",
  "updated_at": "2026-12-22T09:30:00Z",
  "content": {
    "blocks": { "version": 1, "blocks": [{ "type": "paragraph", "data": { "text": "From the API." } }] },
    "rendered": "<p>From the API.</p>\n"
  }
}
```

`url` is `null` while the site doesn't show the post. `excerpt` is what its author wrote; `summary` is what lists on
the site show, the start of the content when there's no excerpt. `content.rendered` is the HTML the site shows,
cleaned and with plugins' blocks and shortcodes in it.

`meta` holds what plugins' panels keep for the post, by plugin and field. Only those who may edit the post get it, and
only the panels their role sees in the editor.

To write, send any of `title` (required for a new post), `slug` (made from the title when empty), `content` (the
document from `content.blocks`), `excerpt`, `category_ids`, `tag_ids`, `featured_media_id` and `meta`. With `PATCH`,
what you leave out stays as it is, and `null` clears it. The same checks and plugins run as in the editor.

A new post is a draft. `"status": "published"` publishes it, and `published_at` sets the date: one to come schedules
the post. `"status": "draft"` takes it off the site.

`DELETE` moves the post to the trash. The API doesn't show the trash; restore posts in the admin.

### Pages

Filters: `status`, `parent` (an id), `search`, `content=true`. They come sorted by `path`.

As posts, without `excerpt`, `summary`, `categories`, `tags` and `featured_media`, and with `path` (such as
`/company/team`) and `parent_id`. A page is on the site only when every page above it is, so a published one may have
no `url`. Write `parent_id` to move it.

### Categories and tags

`{ "id": 3, "name": "News", "slug": "news", "url": "https://example.com/category/news", "posts": 4 }`, where `posts`
counts the published ones. Filter: `search`. Write `name` and `slug`. `DELETE` is for good; the posts stay.

### Files

Filters: `folder` (an id) and `search`. Upload one file at a time as a form, with `folder_id` if it belongs in a folder:

```sh
curl https://example.com/api/v1/media -H "Authorization: Bearer anvil_…" -F file=@photo.jpg
```

The library's checks apply: JPEG, PNG, GIF, WebP, PDF and SVG, up to 10 MB. `medium_url` and `thumb_url` are resized
copies, made shortly after the upload; until then they give the file itself. `DELETE` is for good.

### Menus

By the active theme's location, as the site shows them: `{ "primary": [{ "label": "About", "url": "https://example.com/about", "children": [] }] }`.

## Limits

120 requests a minute for each token, and for each address without one (`API_REQUESTS_PER_MINUTE` in `.env`).
`X-RateLimit-Remaining` says how many are left.

## Scripts on other sites

A browser lets a script on another site read the API only if you name that site in `.env`:

```sh
CORS_ALLOWED_ORIGINS=https://app.example.com,https://www.example.com
```

No site is named by default. Servers, command-line tools and mobile apps don't need this. Never put a token in a
script that visitors download: anyone can read it there. Published content needs none.
