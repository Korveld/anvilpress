use app::models::{Menu, Post, User};
use app::support::blocks;
use laravel::model::update;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_guests_second_request_comes_from_the_cache(app: Application) -> laravel::Result<()> {
    Post::factory()
        .published()
        .state(|post, _| post.title("Cached post").slug("cached"))
        .create()
        .await?;

    for path in ["/", "/blog/cached", "/feed", "/sitemap.xml", "/robots.txt"] {
        app.get(path).await.assert_ok().assert_header("x-page-cache", "miss");
        app.get(path)
            .await
            .assert_ok()
            .assert_header("x-page-cache", "hit")
            .assert_header_missing("set-cookie");
    }
    app.get("/feed")
        .await
        .assert_header("content-type", "application/rss+xml; charset=utf-8");
    app.get("/")
        .await
        .assert_see("Cached post")
        .assert_header("content-type", "text/html; charset=utf-8");

    Ok(())
}

#[laravel::test]
async fn searches_and_tracking_parameters_skip_the_cache(app: Application) -> laravel::Result<()> {
    for _ in 0..2 {
        app.get("/search?q=anvil")
            .await
            .assert_ok()
            .assert_header_missing("x-page-cache");
        app.get("/?utm_source=news")
            .await
            .assert_ok()
            .assert_header_missing("x-page-cache");
    }

    Ok(())
}

#[laravel::test]
async fn public_pages_set_no_cookies(app: Application) {
    app.get("/").await.assert_ok().assert_header_missing("set-cookie");
    app.get("/no-such-page")
        .await
        .assert_not_found()
        .assert_header_missing("set-cookie");
    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_header_present("set-cookie");
}

#[laravel::test]
async fn saving_a_post_shows_at_once(app: Application) -> laravel::Result<()> {
    let mut post = Post::factory()
        .published()
        .state(|post, _| post.title("Before").slug("changing"))
        .create()
        .await?;
    app.get("/blog/changing").await.assert_see("Before");
    app.get("/").await.assert_see("Before");

    update!(post {
        title: "After",
        content: blocks::from_markdown("New words."),
    })
    .await?;

    app.get("/blog/changing")
        .await
        .assert_header("x-page-cache", "miss")
        .assert_see("After")
        .assert_see("New words.");
    app.get("/").await.assert_see("After").assert_dont_see("Before");

    Ok(())
}

#[laravel::test]
async fn changes_in_the_admin_show_at_once(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    app.get("/").await.assert_see("AnvilPress");

    app.put("/admin/settings")
        .acting_as(&admin)
        .form([
            ("name", "Renamed"),
            ("language", "en"),
            ("timezone", "UTC"),
            ("date_format", "%Y-%m-%d"),
            ("time_format", "%H:%M"),
            ("week_starts_on", "1"),
        ])
        .await
        .assert_redirect_to("/admin/settings");
    app.get("/")
        .await
        .assert_header("x-page-cache", "miss")
        .assert_see("Renamed");

    let menu = Menu::factory().create().await?;
    app.put(format!("/admin/menus/{}", menu.id))
        .acting_as(&admin)
        .form([
            ("name", "Header"),
            ("location", "primary"),
            (
                "items",
                r#"[{"kind":"custom","url":"/about","label":"About us","depth":0}]"#,
            ),
        ])
        .await
        .assert_redirect_to(format!("/admin/menus/{}/edit", menu.id));
    app.get("/").await.assert_see("About us");

    app.post("/admin/themes/plain/activation").acting_as(&admin).await;
    app.get("/").await.assert_see("Plain index");

    Ok(())
}

#[laravel::test]
async fn signed_in_visitors_never_get_cached_pages(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    app.get("/").await.assert_header("x-page-cache", "miss");
    app.get("/").await.assert_header("x-page-cache", "hit");

    app.get("/")
        .cookie(&laravel::config().session.cookie, "a-session")
        .await
        .assert_header_missing("x-page-cache");
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_header_missing("x-page-cache");

    Ok(())
}

#[laravel::test]
async fn only_successful_pages_are_kept(app: Application) {
    app.get("/no-such-page").await.assert_not_found();
    app.get("/no-such-page")
        .await
        .assert_not_found()
        .assert_header_missing("x-page-cache");
    app.get("/?page=1").await.assert_status(301);
    app.get("/?page=1")
        .await
        .assert_status(301)
        .assert_header_missing("x-page-cache");
}

#[laravel::test]
async fn browsers_revalidate_with_an_etag(app: Application) {
    let etag = app
        .get("/")
        .await
        .assert_ok()
        .assert_header("cache-control", "no-cache")
        .header("etag")
        .expect("public pages have an ETag")
        .to_owned();

    app.get("/").header("if-none-match", &etag).await.assert_status(304);
}

#[laravel::test]
async fn admins_clear_the_cache_by_hand(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    app.get("/").await.assert_header("x-page-cache", "miss");
    app.get("/").await.assert_header("x-page-cache", "hit");

    app.get("/admin/settings")
        .acting_as(&admin)
        .await
        .assert_see("Cached pages")
        .assert_see("for up to 60 minutes")
        .assert_see_html(r#"action="http://localhost:8000/admin/cached-pages""#);
    app.delete("/admin/cached-pages")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/settings")
        .assert_session_has("status", "Cached pages cleared. Visitors get fresh pages now.");

    app.get("/").await.assert_header("x-page-cache", "miss");

    Ok(())
}

#[laravel::test]
async fn only_admins_clear_the_cache(app: Application) -> laravel::Result<()> {
    let users = [
        User::factory().editor().create().await?,
        User::factory().create().await?,
    ];
    app.get("/").await;
    app.get("/").await.assert_header("x-page-cache", "hit");

    app.delete("/admin/cached-pages")
        .await
        .assert_redirect_to("/admin/login");
    for user in &users {
        app.delete("/admin/cached-pages")
            .acting_as(user)
            .await
            .assert_forbidden();
    }

    app.get("/").await.assert_header("x-page-cache", "hit");

    Ok(())
}
