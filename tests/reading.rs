use app::models::{Category, Page, Post, SiteSettings, User};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn reading(front_page_id: Option<u64>, posts_per_page: u64) -> laravel::Result<()> {
    SiteSettings {
        front_page_id,
        posts_per_page,
        ..SiteSettings::load().await?
    }
    .save()
    .await
}

/// Published posts titled `Post 1` (the oldest) to `Post {count}`, a day apart...
async fn posts(count: u64, category: Option<&Category>) -> laravel::Result<()> {
    for number in 1..=count {
        let factory = Post::factory().state(move |post, _| {
            post.title(format!("Post {number}"))
                .slug(format!("post-{number}"))
                .status(app::models::Status::Published)
                .published_at(laravel::now() - (100 - number as i64).days())
        });
        match category {
            Some(category) => factory.has(Post::categories, category).create().await?,
            None => factory.create().await?,
        };
    }

    Ok(())
}

#[laravel::test]
async fn the_home_page_lists_posts_a_page_at_a_time(app: Application) -> laravel::Result<()> {
    reading(None, 2).await?;
    posts(5, None).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see_in_order(&["Post 5", "Post 4"])
        .assert_dont_see("Post 3")
        .assert_see_html(r#"<nav class="pagination" aria-label="Pagination">"#)
        .assert_see_html(
            r#"<a href="http://localhost:8000" aria-current="page"><span class="visually-hidden">Page </span>1</a>"#,
        )
        .assert_see_html(r#"href="http://localhost:8000?page=2" rel="next""#)
        .assert_dont_see_html(r#"rel="prev""#);
    app.get("/?page=2")
        .await
        .assert_ok()
        .assert_see_html("<title>AnvilPress – Page 2</title>")
        .assert_see_in_order(&["Post 3", "Post 2"])
        .assert_see_html(r#"href="http://localhost:8000" rel="prev""#)
        .assert_see_html(r#"href="http://localhost:8000?page=3" rel="next""#);
    app.get("/?page=3")
        .await
        .assert_ok()
        .assert_see("Post 1")
        .assert_dont_see_html(r#"rel="next""#);

    Ok(())
}

#[laravel::test]
async fn page_numbers_have_one_address(app: Application) -> laravel::Result<()> {
    reading(None, 2).await?;
    posts(3, None).await?;

    app.get("/?page=1")
        .await
        .assert_status(301)
        .assert_header("location", "/");
    app.get("/?ref=menu&page=1")
        .await
        .assert_status(301)
        .assert_header("location", "/?ref=menu");
    for query in [
        "page=3",
        "page=0",
        "page=02",
        "page=two",
        "page=",
        "page=2&page=1",
        "page=99999999999",
    ] {
        app.get(format!("/?{query}")).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn archives_are_paginated_too(app: Application) -> laravel::Result<()> {
    reading(None, 2).await?;
    let news = Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;
    posts(3, Some(&news)).await?;

    app.get("/category/news?page=2")
        .await
        .assert_ok()
        .assert_see_html("<title>News – Page 2 – ")
        .assert_see("Post 1")
        .assert_dont_see("Post 3")
        .assert_see_html(r#"href="http://localhost:8000/category/news" rel="prev""#);
    app.get("/category/news?page=3").await.assert_not_found();
    app.get("/category/news?page=1")
        .await
        .assert_status(301)
        .assert_header("location", "/category/news");

    Ok(())
}

#[laravel::test]
async fn short_lists_have_no_pagination(app: Application) -> laravel::Result<()> {
    posts(3, None).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("Post 3")
        .assert_see("Post 1")
        .assert_dont_see_html("pagination");

    Ok(())
}

#[laravel::test]
async fn the_posts_live_on_the_home_page_unless_a_page_is_chosen(app: Application) -> laravel::Result<()> {
    app.get("/blog")
        .await
        .assert_status(301)
        .assert_header("location", "http://localhost:8000");
    app.get("/blog?page=2")
        .await
        .assert_status(301)
        .assert_header("location", "http://localhost:8000?page=2");

    Ok(())
}

#[laravel::test]
async fn a_page_can_be_the_home_page(app: Application) -> laravel::Result<()> {
    let welcome = Page::factory()
        .published()
        .state(|page, _| page.title("Welcome").slug("welcome"))
        .create()
        .await?;
    reading(Some(welcome.id), 2).await?;
    posts(3, None).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_view_is("anvil::page")
        .assert_see_html("<h1>Welcome</h1>")
        .assert_dont_see("Post 3");
    app.get("/?page=2").await.assert_not_found();
    app.get("/welcome")
        .await
        .assert_status(301)
        .assert_header("location", "/");
    app.get("/blog")
        .await
        .assert_ok()
        .assert_view_is("anvil::home")
        .assert_see_in_order(&["Post 3", "Post 2"])
        .assert_see_html(r#"href="http://localhost:8000/blog?page=2" rel="next""#);
    app.get("/blog?page=2").await.assert_ok().assert_see("Post 1");
    app.get("/blog?page=1")
        .await
        .assert_status(301)
        .assert_header("location", "/blog");

    Ok(())
}

#[laravel::test]
async fn an_unpublished_home_page_falls_back_to_the_posts(app: Application) -> laravel::Result<()> {
    let draft = Page::factory()
        .state(|page, _| page.title("Draft home").slug("draft-home"))
        .create()
        .await?;
    reading(Some(draft.id), 10).await?;
    posts(1, None).await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_view_is("anvil::home")
        .assert_see("Post 1")
        .assert_dont_see("Draft home");
    app.get("/blog").await.assert_status(301);

    Ok(())
}

#[laravel::test]
async fn only_admins_change_the_reading_settings(app: Application) -> laravel::Result<()> {
    app.get("/admin/settings/reading")
        .await
        .assert_redirect_to("/admin/login");

    for user in [
        User::factory().editor().create().await?,
        User::factory().create().await?,
    ] {
        app.get("/admin/settings/reading")
            .acting_as(&user)
            .await
            .assert_forbidden();
        app.put("/admin/settings/reading")
            .acting_as(&user)
            .form([("front_page", "posts"), ("posts_per_page", "3")])
            .await
            .assert_forbidden();
    }

    assert_eq!(SiteSettings::load().await?.posts_per_page, 10);

    Ok(())
}

#[laravel::test]
async fn admins_choose_what_the_home_page_shows(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let welcome = Page::factory()
        .published()
        .state(|page, _| page.title("Welcome"))
        .create()
        .await?;
    Page::factory()
        .state(|page, _| page.title("Unpublished page"))
        .create()
        .await?;

    app.get("/admin/settings/reading")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.settings.reading")
        .assert_see_html(r#"aria-label="Settings sections""#)
        .assert_see("Your latest posts")
        .assert_see("Welcome")
        .assert_dont_see("Unpublished page");

    let id = welcome.id.to_string();
    app.put("/admin/settings/reading")
        .acting_as(&admin)
        .form([
            ("front_page", "page"),
            ("front_page_id", id.as_str()),
            ("posts_per_page", "5"),
        ])
        .await
        .assert_redirect_to("/admin/settings/reading")
        .assert_session_has("status", "Settings saved.");

    let settings = SiteSettings::load().await?;
    assert_eq!(settings.front_page_id, Some(welcome.id));
    assert_eq!(settings.posts_per_page, 5);

    app.put("/admin/settings/reading")
        .acting_as(&admin)
        .form([
            ("front_page", "posts"),
            ("front_page_id", id.as_str()),
            ("posts_per_page", "5"),
        ])
        .await
        .assert_redirect_to("/admin/settings/reading");

    assert_eq!(SiteSettings::load().await?.front_page_id, None);

    Ok(())
}

#[laravel::test]
async fn the_reading_settings_are_checked(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let draft = Page::factory().create().await?;
    let draft_id = draft.id.to_string();

    for (form, field) in [
        (vec![("front_page", "page"), ("posts_per_page", "10")], "front_page_id"),
        (
            vec![
                ("front_page", "page"),
                ("front_page_id", draft_id.as_str()),
                ("posts_per_page", "10"),
            ],
            "front_page_id",
        ),
        (vec![("front_page", "posts"), ("posts_per_page", "0")], "posts_per_page"),
        (
            vec![("front_page", "posts"), ("posts_per_page", "101")],
            "posts_per_page",
        ),
        (
            vec![("front_page", "everything"), ("posts_per_page", "10")],
            "front_page",
        ),
    ] {
        app.put("/admin/settings/reading")
            .acting_as(&admin)
            .form(form)
            .await
            .assert_invalid(&[field]);
    }

    Ok(())
}
