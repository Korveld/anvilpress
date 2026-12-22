//! The JSON API: who gets what from each route, what guests see, and that changes made through it are the admin's.

use std::sync::{Arc, Mutex};

use app::actions;
use app::models::{Activity, ApiToken, Category, Media, Menu, Page, Post, Status, Tag, TokenAccess, User};
use app::support::blocks;
use app::support::hooks::Hooks;
use app::support::hooks::catalog::{PostExcerpt, PostPublished};
use laravel::hash;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde::Deserialize;

async fn token(user: &User, access: TokenAccess) -> laravel::Result<String> {
    Ok(ApiToken::issue(user, "Deploy", access, None).await?.1)
}

async fn write(user: &User) -> laravel::Result<String> {
    token(user, TokenAccess::Write).await
}

/// The status each route answers `[guest, admin with a read-only token, author, editor, admin]` with, the last three
/// with a token that writes. The things in the addresses are published and belong to someone else; `422` is an empty
/// form from someone who may send a full one.
#[rustfmt::skip]
const TABLE: &[(&str, &str, [u16; 5])] = &[
    ("GET", "/api/v1/site", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/menus", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/posts", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/posts/by-slug/{slug}", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/posts/{id}", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/pages", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/pages/by-path/{*path}", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/pages/{id}", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/categories", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/categories/by-slug/{slug}", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/categories/{category}", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/tags", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/tags/by-slug/{slug}", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/tags/{tag}", [200, 200, 200, 200, 200]),
    ("GET", "/api/v1/me", [401, 200, 200, 200, 200]),
    ("GET", "/api/v1/media", [401, 200, 200, 200, 200]),
    ("GET", "/api/v1/media/{media}", [401, 200, 200, 200, 200]),
    ("POST", "/api/v1/posts", [401, 403, 422, 422, 422]),
    ("PATCH", "/api/v1/posts/{post}", [401, 403, 403, 200, 200]),
    ("DELETE", "/api/v1/posts/{post}", [401, 403, 403, 204, 204]),
    ("POST", "/api/v1/pages", [401, 403, 403, 422, 422]),
    ("PATCH", "/api/v1/pages/{page}", [401, 403, 403, 200, 200]),
    ("DELETE", "/api/v1/pages/{page}", [401, 403, 403, 204, 204]),
    ("POST", "/api/v1/categories", [401, 403, 403, 422, 422]),
    ("PATCH", "/api/v1/categories/{category}", [401, 403, 403, 200, 200]),
    ("DELETE", "/api/v1/categories/{category}", [401, 403, 403, 204, 204]),
    ("POST", "/api/v1/tags", [401, 403, 422, 422, 422]),
    ("PATCH", "/api/v1/tags/{tag}", [401, 403, 403, 200, 200]),
    ("DELETE", "/api/v1/tags/{tag}", [401, 403, 403, 204, 204]),
    ("POST", "/api/v1/media", [401, 403, 422, 422, 422]),
    ("DELETE", "/api/v1/media/{media}", [401, 403, 403, 204, 204]),
];

#[derive(Deserialize)]
struct Route {
    methods: Vec<String>,
    uri: String,
}

/// The route's address with fresh things in it, someone else's...
async fn address(uri: &str) -> laravel::Result<String> {
    let owner = User::factory().create().await?;
    let post = Post::factory().published().for_(Post::author, &owner).create().await?;
    let page = Page::factory().published().for_(Page::author, &owner).create().await?;
    // The factories' names repeat now and then, and a term's name must be free...
    let unique = format!("Term {}", owner.id);
    let name = unique.clone();
    let category = Category::factory()
        .state(move |category, _| category.name(name.clone()))
        .create()
        .await?;
    let tag = Tag::factory()
        .state(move |tag, _| tag.name(unique.clone()))
        .create()
        .await?;
    let media = Media::factory().for_(Media::author, &owner).create().await?;
    let (id, slug) = if uri.contains("/pages/") {
        (page.id, page.slug.clone())
    } else if uri.contains("/categories/") {
        (category.id, category.slug.clone())
    } else if uri.contains("/tags/") {
        (tag.id, tag.slug.clone())
    } else {
        (post.id, post.slug.clone())
    };

    Ok(uri
        .replace("{id}", &id.to_string())
        .replace("{slug}", &slug)
        .replace("{*path}", &slug)
        .replace("{post}", &post.id.to_string())
        .replace("{page}", &page.id.to_string())
        .replace("{category}", &category.id.to_string())
        .replace("{tag}", &tag.id.to_string())
        .replace("{media}", &media.id.to_string()))
}

fn app_without_a_limit() -> Application {
    app::testing::configure()
        .with_env("API_REQUESTS_PER_MINUTE", "10000")
        .create()
}

#[laravel::test(app = app_without_a_limit)]
async fn every_route_answers_each_role_and_token_as_the_table_says(app: Application) -> laravel::Result<()> {
    let _media = storage::fake("media")?;
    let _sizes = storage::fake("media-sizes")?;
    let admin = User::factory().admin().create().await?;
    let tokens = [
        None,
        Some(token(&admin, TokenAccess::Read).await?),
        Some(write(&User::factory().create().await?).await?),
        Some(write(&User::factory().editor().create().await?).await?),
        Some(write(&admin).await?),
    ];

    let listed = app.command("route:list --json").await;
    listed.assert_successful();
    let routes: Vec<Route> = serde_json::from_str(listed.output()).expect("route:list prints JSON");

    let mut observed = Vec::new();
    for route in routes.iter().filter(|route| route.uri.starts_with("/api/v1/")) {
        let method = route.methods.iter().find(|method| *method != "HEAD").unwrap();
        let mut row = [0; 5];
        for (column, token) in tokens.iter().enumerate() {
            let address = address(&route.uri).await?;
            let request = match method.as_str() {
                "GET" => app.get(&address),
                "POST" => app.post(&address).json(json!({})),
                "PATCH" => app.patch(&address).json(json!({})),
                "DELETE" => app.delete(&address),
                other => panic!("no test request for {other}"),
            };
            let request = match token {
                Some(token) => request.token(token),
                None => request,
            };
            let response = request.await;
            row[column] = response.status().as_u16();
            if row[column] == 401 {
                response.assert_header("www-authenticate", "Bearer");
            }
        }
        observed.push(format!("    ({method:?}, {:?}, {row:?}),", route.uri));
    }

    let expected: Vec<String> = TABLE
        .iter()
        .map(|(method, uri, row)| format!("    ({method:?}, {uri:?}, {row:?}),"))
        .collect();
    assert_eq!(
        expected,
        observed,
        "the table and the routes disagree; what the routes do now:\n{}",
        observed.join("\n")
    );

    Ok(())
}

#[laravel::test]
async fn only_the_hash_of_a_token_is_kept(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (row, token) = ApiToken::issue(&user, "Deploy", TokenAccess::Read, None).await?;

    assert!(token.starts_with("anvil_") && token.len() == 46, "{token}");
    assert!(row.hash.len() == 64 && !row.hash.contains(&token));
    assert!(token.starts_with(&row.prefix) && row.prefix.len() == 12);
    assert!(!serde_json::to_string(&row)?.contains(&row.hash));

    assert!(row.last_used_at.is_none());
    app.get("/api/v1/me")
        .token(&token)
        .await
        .assert_ok()
        .assert_json_path("name", json!(user.name))
        .assert_json_path("token", json!({ "name": "Deploy", "access": "read" }));
    assert!(ApiToken::find_or_fail(row.id).await?.last_used_at.is_some());

    Ok(())
}

#[laravel::test]
async fn a_wrong_revoked_or_expired_token_is_refused_even_where_guests_read(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let tomorrow = (laravel::now() + 1.day()).timestamp();
    let (_, expiring) = ApiToken::issue(&user, "Expiring", TokenAccess::Read, Some(tomorrow)).await?;
    let (row, revoked) = ApiToken::issue(&user, "Revoked", TokenAccess::Read, None).await?;

    app.get("/api/v1/posts").token(&expiring).await.assert_ok();
    app.get("/api/v1/posts").token(&revoked).await.assert_ok();

    row.delete().await?;
    app.travel(2.days());
    for token in [expiring.as_str(), revoked.as_str(), "anvil_nonsense"] {
        for path in ["/api/v1/posts", "/api/v1/me"] {
            app.get(path)
                .token(token)
                .await
                .assert_unauthorized()
                .assert_header("www-authenticate", "Bearer");
        }
    }

    Ok(())
}

/// Were the session accepted, another site could act through a signed-in browser: these routes check no CSRF token...
#[laravel::test]
async fn the_session_means_nothing_to_the_api(app: Application) -> laravel::Result<()> {
    let password = hash::make("correct-horse").await?;
    let admin = User::factory()
        .admin()
        .state(move |user, _| user.password(password.clone()))
        .create()
        .await?;
    let draft = Post::factory().for_(Post::author, &admin).create().await?;

    // A real sign-in: `acting_as` sets the user past the guard, on these routes too...
    let signed_in = app
        .post("/admin/login")
        .form([("email", admin.email.as_str()), ("password", "correct-horse")])
        .await;
    signed_in.assert_authenticated_as(&admin);
    app.get("/admin/posts").with_cookies_from(&signed_in).await.assert_ok();

    app.get("/api/v1/me")
        .with_cookies_from(&signed_in)
        .await
        .assert_unauthorized();
    app.get(format!("/api/v1/posts/{}", draft.id))
        .with_cookies_from(&signed_in)
        .await
        .assert_not_found();
    app.post("/api/v1/posts")
        .with_cookies_from(&signed_in)
        .json(json!({ "title": "Forged" }))
        .await
        .assert_unauthorized();
    app.assert_database_count("posts", 1).await;

    // Nor does a token open the admin...
    let token = write(&admin).await?;
    app.get("/admin/posts")
        .token(&token)
        .await
        .assert_redirect_to("/admin/login");

    Ok(())
}

#[laravel::test]
async fn guests_and_authors_see_what_they_may(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let other = User::factory().create().await?;
    let published = Post::factory()
        .published()
        .for_(Post::author, &author)
        .state(|post, _| post.slug("shown").content(blocks::from_markdown("Hello **there**.")))
        .create()
        .await?;
    let draft = Post::factory()
        .for_(Post::author, &author)
        .state(|post, _| post.slug("draft"))
        .create()
        .await?;
    let scheduled = Post::factory().for_(Post::author, &author).create().await?;
    let scheduled = actions::posts::publish(scheduled, Some((laravel::now() + 1.day()).timestamp())).await?;
    let trashed = Post::factory()
        .published()
        .for_(Post::author, &author)
        .state(|post, _| post.deleted_at(laravel::now()))
        .create()
        .await?;

    let list = |query: &str| format!("/api/v1/posts{query}");
    app.get(list("?status=any"))
        .await
        .assert_ok()
        .assert_json_path("total", json!(1))
        .assert_json_path("data.0.id", json!(published.id))
        .assert_json_path("data.0.url", json!("http://localhost/blog/shown"))
        .assert_json_path("data.0.author", json!({ "id": author.id, "name": author.name }))
        .assert_json_missing_path("data.0.content")
        .assert_json_missing_path("data.0.meta");
    app.get("/api/v1/posts/by-slug/shown")
        .await
        .assert_ok()
        .assert_json_path("content.rendered", json!("<p>Hello <strong>there</strong>.</p>\n"))
        .assert_json_path("content.blocks", serde_json::to_value(&published.content)?);

    let editor = User::factory().editor().create().await?;
    let (author, other, editor) = (
        token(&author, TokenAccess::Read).await?,
        token(&other, TokenAccess::Read).await?,
        token(&editor, TokenAccess::Read).await?,
    );
    for post in [&draft, &scheduled] {
        let address = format!("/api/v1/posts/{}", post.id);
        app.get(&address).await.assert_not_found();
        app.get(&address).token(&other).await.assert_not_found();
        app.get(&address)
            .token(&author)
            .await
            .assert_ok()
            .assert_json_path("url", json!(null));
        app.get(&address).token(&editor).await.assert_ok();
    }
    app.get(format!("/api/v1/posts/{}", trashed.id))
        .token(&editor)
        .await
        .assert_not_found();

    for (token, any) in [(&author, 3), (&other, 1), (&editor, 3)] {
        app.get(list("")).token(token).await.assert_json_path("total", json!(1));
        app.get(list("?status=any"))
            .token(token)
            .await
            .assert_json_path("total", json!(any));
    }

    Ok(())
}

#[laravel::test]
async fn lists_have_filters_and_pages(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let news = Category::factory().create().await?;
    for number in 1..=5 {
        let post = Post::factory()
            .published()
            .for_(Post::author, &author)
            .state(move |post, _| post.title(format!("Number {number}")))
            .create()
            .await?;
        if number > 3 {
            actions::posts::sync_terms(&post, &[news.id], &[], "").await?;
        }
    }

    app.get("/api/v1/posts?per_page=2&page=3")
        .await
        .assert_json_path("per_page", json!(2))
        .assert_json_path("page", json!(3))
        .assert_json_path("last_page", json!(3))
        .assert_json_missing_path("data.1");
    app.get(format!("/api/v1/posts?category={}", news.id))
        .await
        .assert_json_path("total", json!(2));
    app.get("/api/v1/posts?search=Number%204")
        .await
        .assert_json_path("total", json!(1))
        .assert_json_path("data.0.title", json!("Number 4"));
    app.get("/api/v1/posts?per_page=5000")
        .await
        .assert_json_path("per_page", json!(100));
    app.get("/api/v1/posts?per_page=100&content=true")
        .await
        .assert_json_path("per_page", json!(20))
        .assert_json_path("data.0.content.blocks.version", json!(1));
    app.get(format!("/api/v1/categories/{}", news.id))
        .await
        .assert_json_path("posts", json!(2));

    Ok(())
}

#[laravel::test]
async fn a_post_is_written_published_and_trashed_as_in_the_admin(app: Application) -> laravel::Result<()> {
    let told = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&told);
    laravel::resolve::<Hooks>()
        .await?
        .action::<PostPublished, _, _>("test", 10, move |entry| {
            seen.lock().unwrap().push(entry.title.clone());
            async { Ok(()) }
        });
    let author = User::factory().create().await?;
    let news = Category::factory().create().await?;
    let token = write(&author).await?;

    app.post("/api/v1/posts")
        .token(&token)
        .json(json!({
            "title": "From afar",
            "content": blocks::from_markdown("Hello."),
            "category_ids": [news.id],
            "status": "published",
        }))
        .await
        .assert_created()
        .assert_json_path("slug", json!("from-afar"))
        .assert_json_path("status", json!("published"))
        .assert_json_path("author.id", json!(author.id))
        .assert_json_path("categories.0.id", json!(news.id));
    assert_eq!(*told.lock().unwrap(), ["From afar"]);
    app.get("/blog/from-afar")
        .await
        .assert_ok()
        .assert_see_html("<p>Hello.</p>");

    // What isn't sent stays...
    let post = Post::query().first_or_fail().await?;
    let address = format!("/api/v1/posts/{}", post.id);
    app.patch(&address)
        .token(&token)
        .json(json!({ "title": "From nearby" }))
        .await
        .assert_ok()
        .assert_json_path("title", json!("From nearby"))
        .assert_json_path("slug", json!("from-afar"))
        .assert_json_path("status", json!("published"))
        .assert_json_path("content.rendered", json!("<p>Hello.</p>\n"))
        .assert_json_path("categories.0.id", json!(news.id));

    let tomorrow = (laravel::now() + 1.day()).timestamp();
    app.patch(&address)
        .token(&token)
        .json(json!({ "published_at": tomorrow }))
        .await
        .assert_ok()
        .assert_json_path("status", json!("scheduled"));
    app.patch(&address)
        .token(&token)
        .json(json!({ "status": "draft" }))
        .await
        .assert_ok()
        .assert_json_path("status", json!("draft"));

    app.delete(&address).token(&token).await.assert_no_content();
    assert!(Post::find_or_fail(post.id).await?.is_trashed());
    app.delete(&address).token(&token).await.assert_not_found();
    app.patch(&address)
        .token(&token)
        .json(json!({ "title": "Back" }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn wrong_fields_are_named_and_nothing_is_saved(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let token = write(&author).await?;

    let tomorrow = (laravel::now() + 1.day()).timestamp();
    for (body, field) in [
        (json!({ "title": "" }), "title"),
        (json!({ "title": "A", "category_ids": [404] }), "category_ids.0"),
        (json!({ "title": "A", "featured_media_id": 404 }), "featured_media_id"),
        (json!({ "title": "A", "status": "scheduled" }), "status"),
        (json!({ "title": "A", "published_at": tomorrow }), "published_at"),
        (
            json!({ "title": "A", "content": { "version": 1, "blocks": [{ "type": "nonsense" }] } }),
            "content",
        ),
    ] {
        let response = app.post("/api/v1/posts").token(&token).json(body.clone()).await;
        assert_eq!(response.status().as_u16(), 422, "{body}");
        response.assert_invalid(&[field]);
    }
    app.assert_database_count("posts", 0).await;

    app.get("/api/v1/nowhere")
        .await
        .assert_not_found()
        .assert_header("content-type", "application/json");

    Ok(())
}

#[laravel::test]
async fn pages_have_paths_and_keep_their_rules(app: Application) -> laravel::Result<()> {
    let token = write(&User::factory().editor().create().await?).await?;
    let create = |body: serde_json::Value| app.post("/api/v1/pages").token(&token).json(body);

    create(json!({ "title": "Company", "status": "published" }))
        .await
        .assert_created()
        .assert_json_path("path", json!("/company"));
    let company = Page::query().first_or_fail().await?;
    create(json!({ "title": "Team", "parent_id": company.id }))
        .await
        .assert_created()
        .assert_json_path("path", json!("/company/team"))
        .assert_json_path("url", json!(null));
    create(json!({ "title": "Admin", "slug": "admin" }))
        .await
        .assert_invalid(&["slug"]);

    app.get("/api/v1/pages/by-path/company/team").await.assert_not_found();
    app.get("/api/v1/pages/by-path/company/team")
        .token(&token)
        .await
        .assert_ok();
    app.get("/api/v1/pages?status=any")
        .await
        .assert_json_path("total", json!(1));
    app.get(format!("/api/v1/pages?status=any&parent={}", company.id))
        .token(&token)
        .await
        .assert_json_path("total", json!(1))
        .assert_json_path("data.0.title", json!("Team"));

    let company = format!("/api/v1/pages/{}", company.id);
    app.delete(&company).token(&token).await.assert_status(409);

    let team = Page::query().filter(Page::slug.eq("team")).first_or_fail().await?;
    app.patch(format!("/api/v1/pages/{}", team.id))
        .token(&token)
        .json(json!({ "parent_id": null, "status": "published" }))
        .await
        .assert_ok()
        .assert_json_path("path", json!("/team"))
        .assert_json_path("url", json!("http://localhost/team"));
    app.delete(&company).token(&token).await.assert_no_content();
    assert_eq!(Page::find_or_fail(team.id).await?.status, Status::Published);

    Ok(())
}

#[laravel::test]
async fn terms_are_written_with_the_admins_checks(app: Application) -> laravel::Result<()> {
    let token = write(&User::factory().editor().create().await?).await?;

    for (path, singular) in [("/api/v1/categories", "category"), ("/api/v1/tags", "tag")] {
        app.post(path)
            .token(&token)
            .json(json!({ "name": "Rust news" }))
            .await
            .assert_created()
            .assert_json_path("slug", json!("rust-news"))
            .assert_json_path("posts", json!(0));
        app.post(path)
            .token(&token)
            .json(json!({ "name": "rust NEWS" }))
            .await
            .assert_invalid_messages(&[("name", &format!("Another {singular} already has this name."))]);

        let listed = app.get(format!("{path}/by-slug/rust-news")).await;
        listed.assert_ok();
        let id = listed.json()["id"].as_u64().unwrap();
        app.patch(format!("{path}/{id}"))
            .token(&token)
            .json(json!({ "name": "Rust" }))
            .await
            .assert_ok()
            .assert_json_path("name", json!("Rust"))
            .assert_json_path("slug", json!("rust-news"));
        app.delete(format!("{path}/{id}"))
            .token(&token)
            .await
            .assert_no_content();
        app.get(format!("{path}/{id}")).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn files_are_checked_as_in_the_library(app: Application) -> laravel::Result<()> {
    let _media = storage::fake("media")?;
    let _sizes = storage::fake("media-sizes")?;
    let token = write(&User::factory().create().await?).await?;
    let pdf = &b"%PDF-1.4\n1 0 obj << >> endobj\ntrailer << >>\n%%EOF\n"[..];

    app.post("/api/v1/media")
        .token(&token)
        .attach("file", Attachment::from_data(pdf, "Price list.pdf".to_owned()))
        .await
        .assert_created()
        .assert_json_path("mime_type", json!("application/pdf"));
    app.post("/api/v1/media")
        .token(&token)
        .attach(
            "file",
            Attachment::from_data(&b"<script>alert(1)</script>"[..], "cat.jpg".to_owned()),
        )
        .await
        .assert_status(422)
        .assert_invalid(&["file"]);
    app.assert_database_count("media", 1).await;

    let file = Media::query().first_or_fail().await?;
    app.delete(format!("/api/v1/media/{}", file.id))
        .token(&token)
        .await
        .assert_no_content();
    app.assert_database_count("media", 0).await;

    Ok(())
}

#[laravel::test]
async fn the_site_and_its_menus_are_for_everyone(app: Application) -> laravel::Result<()> {
    Menu::factory().create().await?;

    app.get("/api/v1/site")
        .await
        .assert_ok()
        .assert_json_path("url", json!("http://localhost"))
        .assert_json_path("front_page_id", json!(null))
        .assert_header("cache-control", "private, no-cache");
    app.get("/api/v1/menus").await.assert_ok();

    Ok(())
}

/// The log says whose token it was and which; the token itself is nowhere in it...
#[laravel::test]
async fn the_log_names_the_token(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let (row, token) = ApiToken::issue(&admin, "Nightly import", TokenAccess::Write, None).await?;

    app.post("/api/v1/posts")
        .token(&token)
        .json(json!({ "title": "Imported" }))
        .await
        .assert_created();
    let post = Post::query().first_or_fail().await?;
    for title in ["Imported once", "Imported twice"] {
        app.patch(format!("/api/v1/posts/{}", post.id))
            .token(&token)
            .json(json!({ "title": title, "excerpt": title }))
            .await
            .assert_ok();
    }

    let entries = Activity::query()
        .filter(Activity::action.is_in(["post.created", "post.updated"]))
        .get()
        .await?;
    assert!(entries.len() >= 2);
    for entry in &entries {
        assert_eq!(entry.details["token"], json!("Nightly import"), "{}", entry.action);
        assert_eq!(entry.user_name.as_deref(), Some(admin.name.as_str()));
        assert!(!entry.details.to_string().contains(&row.prefix));
    }

    app.get("/admin/activity")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_text(&format!("{} via token “Nightly import”", admin.name))
        .assert_see_text("Created an API token");

    Ok(())
}

fn app_with_a_limit_and_origins() -> Application {
    app::testing::configure()
        .with_env("API_REQUESTS_PER_MINUTE", "2")
        .with_env(
            "CORS_ALLOWED_ORIGINS",
            "https://app.example.com, https://other.example.com/",
        )
        .create()
}

#[laravel::test(app = app_with_a_limit_and_origins)]
async fn requests_are_limited_by_token_or_address(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (first, second) = (
        token(&user, TokenAccess::Read).await?,
        token(&user, TokenAccess::Read).await?,
    );

    for expected in [200, 200, 429] {
        app.get("/api/v1/site").token(&first).await.assert_status(expected);
    }
    app.get("/api/v1/site").token(&second).await.assert_ok();
    for expected in [200, 200, 429] {
        app.get("/api/v1/site").await.assert_status(expected);
    }
    app.get("/api/v1/site").with_ip([10, 0, 0, 9]).await.assert_ok();

    Ok(())
}

#[laravel::test(app = app_with_a_limit_and_origins)]
async fn scripts_on_the_named_sites_may_call_the_api(app: Application) {
    for origin in ["https://app.example.com", "https://other.example.com"] {
        app.get("/api/v1/site")
            .header("origin", origin)
            .await
            .assert_header("access-control-allow-origin", origin);
    }
    app.get("/api/v1/site")
        .header("origin", "https://evil.example.com")
        .await
        .assert_header_missing("access-control-allow-origin");
}

#[laravel::test]
async fn without_configuration_no_other_site_may(app: Application) {
    app.get("/api/v1/site")
        .header("origin", "https://app.example.com")
        .await
        .assert_header_missing("access-control-allow-origin");
}

/// An admin is told which plugins see drafts, and one that only changes summaries isn't among them...
#[laravel::test]
async fn plugins_that_change_summaries_dont_hear_of_drafts(app: Application) -> laravel::Result<()> {
    laravel::resolve::<Hooks>()
        .await?
        .filter::<PostExcerpt, _, _>("test", 10, |_, _| async { Ok("Changed".to_owned()) });
    let author = User::factory().create().await?;
    let draft = Post::factory()
        .for_(Post::author, &author)
        .state(|post, _| post.excerpt("Not yet"))
        .create()
        .await?;
    let published = Post::factory().published().create().await?;
    let token = token(&author, TokenAccess::Read).await?;

    for (post, summary) in [(draft, "Not yet"), (published, "Changed")] {
        app.get(format!("/api/v1/posts/{}", post.id))
            .token(&token)
            .await
            .assert_ok()
            .assert_json_path("summary", json!(summary));
    }

    Ok(())
}
