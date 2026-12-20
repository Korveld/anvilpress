use app::models::{Post, SiteSettings, Status};
use app::support::blocks;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn post(title: &str, text: &str) -> laravel::Result<Post> {
    let (title, text) = (title.to_owned(), text.to_owned());

    Post::factory()
        .published()
        .state(move |post, _| post.title(&title).content(blocks::from_markdown(&text)))
        .create()
        .await
}

#[laravel::test]
async fn posts_are_found_by_their_title_and_text(app: Application) -> laravel::Result<()> {
    post("Forging an anvil", "Steel and fire.").await?;
    post("A quiet morning", "We talked about anvils and hammers.").await?;
    post("Unrelated", "Nothing to see here.").await?;

    app.get("/search?q=forging")
        .await
        .assert_ok()
        .assert_view_is("anvil::search")
        .assert_see("One post matches “forging”.")
        .assert_see("Forging an anvil")
        .assert_dont_see("A quiet morning");
    app.get("/search?q=hammers")
        .await
        .assert_ok()
        .assert_see("A quiet morning")
        .assert_dont_see("Forging an anvil")
        .assert_dont_see("Unrelated");
    app.get("/search?q=submarine")
        .await
        .assert_ok()
        .assert_see("No posts match “submarine”.")
        .assert_see("Try other words, or fewer of them.");

    Ok(())
}

#[laravel::test]
async fn hidden_posts_are_not_found(app: Application) -> laravel::Result<()> {
    for (title, status, offset) in [
        ("Hidden draft", Status::Draft, 0),
        ("Hidden scheduled", Status::Scheduled, 1),
        ("Hidden future", Status::Published, 1),
    ] {
        Post::factory()
            .state(move |post, _| {
                post.title(title)
                    .status(status)
                    .published_at(laravel::now() + offset.day())
            })
            .create()
            .await?;
    }
    Post::factory()
        .published()
        .state(|post, _| post.title("Hidden binned").deleted_at(laravel::now()))
        .create()
        .await?;

    app.get("/search?q=hidden")
        .await
        .assert_ok()
        .assert_see("No posts match “hidden”.")
        .assert_dont_see("Hidden draft")
        .assert_dont_see("Hidden scheduled")
        .assert_dont_see("Hidden future")
        .assert_dont_see("Hidden binned");

    Ok(())
}

#[laravel::test]
async fn the_search_text_follows_the_content(app: Application) -> laravel::Result<()> {
    let mut post = post("Changing", "The old words.").await?;
    assert_eq!(Post::find_or_fail(post.id).await?.search_text, "The old words.");

    update!(post {
        content: blocks::from_markdown("Brand new sentences.")
    })
    .await?;

    app.get("/search?q=sentences").await.assert_see("Changing");
    app.get("/search?q=old").await.assert_see("No posts match");

    Ok(())
}

#[laravel::test]
async fn blank_and_overlong_searches_show_only_the_form(app: Application) -> laravel::Result<()> {
    post("Anything", "Some text.").await?;

    app.get("/search")
        .await
        .assert_ok()
        .assert_see_html(r#"<meta name="robots" content="noindex, follow">"#)
        .assert_see_html(r#"<form class="search-form search-form-large""#)
        .assert_dont_see("Anything")
        .assert_dont_see("match");
    app.get("/search?q=++").await.assert_ok().assert_dont_see("match");
    app.get(format!("/search?q={}", "a".repeat(101)))
        .await
        .assert_ok()
        .assert_see("Search terms can be up to 100 characters long.")
        .assert_dont_see("Anything");
    app.get("/search?page=2").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn search_results_are_paginated(app: Application) -> laravel::Result<()> {
    let mut settings = SiteSettings::load().await?;
    settings.posts_per_page = 2;
    settings.save().await?;
    for number in 1..=3 {
        post(&format!("Rust note {number}"), "Text.").await?;
    }

    app.get("/search?q=rust")
        .await
        .assert_ok()
        .assert_see("3 posts match “rust”.")
        .assert_see_html(r#"href="http://localhost:8000/search?q=rust&amp;page=2" rel="next""#);
    app.get("/search?q=rust&page=2")
        .await
        .assert_ok()
        .assert_see_html("<title>Search results for “rust” – Page 2 – ")
        .assert_see_html(r#"href="http://localhost:8000/search?q=rust" rel="prev""#);
    app.get("/search?q=rust&page=3").await.assert_not_found();
    app.get("/search?q=rust&page=1")
        .await
        .assert_status(301)
        .assert_header("location", "/search?q=rust");

    Ok(())
}

#[laravel::test]
async fn the_terms_are_escaped(app: Application) {
    app.get("/search?q=%3Cscript%3Ealert(1)%3C%2Fscript%3E")
        .await
        .assert_ok()
        .assert_dont_see_html("<script>alert(1)</script>")
        .assert_see_html("&lt;script&gt;alert(1)&lt;/script&gt;");
}

#[laravel::test]
async fn every_page_has_a_search_form(app: Application) {
    app.get("/")
        .await
        .assert_see_html(
            r#"<form class="search-form" action="http://localhost:8000/search" method="get" role="search">"#,
        )
        .assert_see_html(r#"<label for="site-search" class="visually-hidden">Search the site</label>"#);
}

#[laravel::test]
async fn words_are_found_in_any_form_of_the_sites_language(app: Application) -> laravel::Result<()> {
    let admin = app::models::User::factory().admin().create().await?;
    app.put("/admin/settings")
        .acting_as(&admin)
        .form([
            ("name", "Кузница"),
            ("language", "ru"),
            ("timezone", "UTC"),
            ("date_format", "%d.%m.%Y"),
            ("time_format", "%H:%M"),
            ("week_starts_on", "1"),
        ])
        .await
        .assert_redirect_to("/admin/settings");
    post("Ремесло", "Мы спросили кузнеца о наковальнях.").await?;
    post("Про другое", "Ничего общего.").await?;

    app.get("/search?q=кузнец")
        .await
        .assert_ok()
        .assert_see("Ремесло")
        .assert_dont_see("Про другое");
    app.get("/search?q=наковальня").await.assert_see("Ремесло");
    app.get("/search?q=ремес").await.assert_see("Ремесло");

    let index: String =
        laravel::db::query!("SELECT indexdef FROM pg_indexes WHERE indexname = 'posts_search_text_fulltext'")
            .select_one()
            .await?
            .expect("the full-text index exists")
            .try_get("indexdef")?;
    assert!(index.contains("'russian'"), "{index}");

    Ok(())
}

#[test]
fn every_site_language_has_a_text_search_configuration() {
    use app::support::search::text_search_config;

    assert_eq!(text_search_config("ru"), "russian");
    assert_eq!(text_search_config("en"), "english");
    for (code, _) in app::models::LANGUAGES {
        assert!(!text_search_config(code).is_empty());
    }
    assert_eq!(text_search_config("ja"), "simple");
}
