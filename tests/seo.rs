use app::models::{Category, Media, Page, Post, SiteSettings, Status, Tag, User};
use app::support::blocks;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const SITE: &str = "http://localhost:8000";

async fn settings(change: impl FnOnce(&mut SiteSettings)) -> laravel::Result<()> {
    let mut settings = SiteSettings::load().await?;
    change(&mut settings);
    settings.save().await
}

/// The text of every element named `name` (without a namespace prefix) in an XML document...
fn texts(xml: &str, name: &str) -> Vec<String> {
    let document = roxmltree::Document::parse(xml).expect("the response is well-formed XML");

    document
        .descendants()
        .filter(|node| node.tag_name().name() == name)
        .map(|node| node.text().unwrap_or_default().to_owned())
        .collect()
}

#[laravel::test]
async fn every_public_page_has_a_title_canonical_and_open_graph(app: Application) -> laravel::Result<()> {
    let news = Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;
    let rust = Tag::factory()
        .state(|tag, _| tag.name("rust").slug("rust"))
        .create()
        .await?;
    Post::factory()
        .published()
        .has(Post::categories, &news)
        .has(Post::tags, &rust)
        .state(|post, _| post.title("Hello").slug("hello"))
        .create()
        .await?;
    Page::factory()
        .published()
        .state(|page, _| page.title("About").slug("about"))
        .create()
        .await?;

    for (path, title, canonical) in [
        ("/", "AnvilPress", SITE.to_owned()),
        ("/blog/hello", "Hello – AnvilPress", format!("{SITE}/blog/hello")),
        ("/about", "About – AnvilPress", format!("{SITE}/about")),
        ("/category/news", "News – AnvilPress", format!("{SITE}/category/news")),
        ("/tag/rust", "rust – AnvilPress", format!("{SITE}/tag/rust")),
        (
            "/search?q=hello",
            "Search results for “hello” – AnvilPress",
            format!("{SITE}/search"),
        ),
    ] {
        app.get(path)
            .await
            .assert_ok()
            .assert_head()
            .title(title)
            .link("canonical", &canonical)
            .meta("og:title", title)
            .meta("og:site_name", "AnvilPress")
            .has("og:type")
            .has("twitter:card")
            .link("alternate", &format!("{SITE}/feed"));
    }

    app.get("/search?q=hello")
        .await
        .assert_head()
        .meta("robots", "noindex, follow");
    app.get("/blog/hello").await.assert_head().missing("robots");
    app.get("/nope")
        .await
        .assert_not_found()
        .assert_head()
        .title("Page not found – AnvilPress")
        .meta("robots", "noindex, follow")
        .missing("canonical");

    Ok(())
}

#[laravel::test]
async fn posts_are_articles_with_their_cover_and_json_ld(app: Application) -> laravel::Result<()> {
    let author = User::factory().state(|user, _| user.name("Jane Doe")).create().await?;
    let cover = Media::factory()
        .state(|media, _| media.path("cover.jpg").filename("cover.jpg"))
        .create()
        .await?;
    let cover_id = cover.id;
    Post::factory()
        .published()
        .for_(Post::author, &author)
        .state(move |post, _| {
            post.title("Covered")
                .slug("covered")
                .featured_media_id(cover_id)
                .content(blocks::from_markdown("The opening line."))
        })
        .create()
        .await?;

    app.get("/blog/covered")
        .await
        .assert_head()
        .meta("og:type", "article")
        .meta("description", "The opening line.")
        .meta("og:image", &format!("{SITE}/media/cover.jpg"))
        .meta("og:image:alt", "Covered")
        .meta("twitter:card", "summary_large_image")
        .schema("BlogPosting");
    app.get("/blog/covered")
        .await
        .assert_see_html(r#""@type":"Person","name":"Jane Doe""#)
        .assert_see_html(r#""headline":"Covered""#);

    Ok(())
}

#[laravel::test]
async fn the_home_page_describes_the_site_and_its_search(app: Application) -> laravel::Result<()> {
    settings(|site| site.description = "Notes from the forge.".to_owned()).await?;

    app.get("/")
        .await
        .assert_head()
        .title("AnvilPress – Notes from the forge.")
        .meta("description", "Notes from the forge.")
        .schema("WebSite");
    app.get("/").await.assert_see_html(r#""@type":"SearchAction""#);

    Ok(())
}

#[laravel::test]
async fn later_pages_of_a_list_keep_their_number_in_the_canonical_address(app: Application) -> laravel::Result<()> {
    settings(|site| site.posts_per_page = 1).await?;
    for _ in 0..3 {
        Post::factory().published().create().await?;
    }

    app.get("/?page=2")
        .await
        .assert_head()
        .link("canonical", &format!("{SITE}?page=2"))
        .link("prev", SITE)
        .link("next", &format!("{SITE}?page=3"));
    app.get("/").await.assert_head().link("canonical", SITE).missing("prev");

    Ok(())
}

#[laravel::test]
async fn the_sitemap_lists_what_the_site_shows(app: Application) -> laravel::Result<()> {
    let news = Category::factory()
        .state(|category, _| category.slug("news"))
        .create()
        .await?;
    Category::factory()
        .state(|category, _| category.slug("empty"))
        .create()
        .await?;
    Post::factory()
        .published()
        .has(Post::categories, &news)
        .state(|post, _| post.slug("live"))
        .create()
        .await?;
    Post::factory().state(|post, _| post.slug("draft")).create().await?;
    Post::factory()
        .published()
        .state(|post, _| post.slug("binned").deleted_at(laravel::now()))
        .create()
        .await?;
    Post::factory()
        .state(|post, _| {
            post.slug("future")
                .status(Status::Published)
                .published_at(laravel::now() + 1.day())
        })
        .create()
        .await?;
    let company = Page::factory()
        .published()
        .state(|page, _| page.slug("company"))
        .create()
        .await?;
    Page::factory()
        .published()
        .for_(Page::parent, &company)
        .state(|page, _| page.slug("team"))
        .create()
        .await?;
    Page::factory().state(|page, _| page.slug("hidden")).create().await?;

    let response = app.get("/sitemap.xml").await;
    response
        .assert_ok()
        .assert_header("content-type", "application/xml; charset=utf-8");
    let urls = texts(&response.text(), "loc");

    for expected in ["", "/blog/live", "/company", "/company/team", "/category/news"] {
        assert!(urls.contains(&format!("{SITE}{expected}")), "{expected} in {urls:?}");
    }
    for missing in [
        "/blog/draft",
        "/blog/binned",
        "/blog/future",
        "/hidden",
        "/category/empty",
        "/blog",
    ] {
        assert!(!urls.contains(&format!("{SITE}{missing}")), "{missing} in {urls:?}");
    }
    assert_eq!(texts(&response.text(), "lastmod").len(), urls.len());

    Ok(())
}

#[laravel::test]
async fn with_a_page_on_the_home_page_the_sitemap_lists_the_blog(app: Application) -> laravel::Result<()> {
    let welcome = Page::factory()
        .published()
        .state(|page, _| page.slug("welcome"))
        .create()
        .await?;
    settings(|site| site.front_page_id = Some(welcome.id)).await?;

    let urls = texts(&app.get("/sitemap.xml").await.text(), "loc");

    assert!(urls.contains(&format!("{SITE}/blog")));
    assert!(!urls.contains(&format!("{SITE}/welcome")));

    Ok(())
}

#[laravel::test]
async fn the_feed_carries_the_latest_published_posts(app: Application) -> laravel::Result<()> {
    settings(|site| site.posts_per_page = 2).await?;
    for (title, days) in [("Oldest", 3), ("Middle", 2), ("Tom & <Jerry>", 1)] {
        Post::factory()
            .state(move |post, _| {
                post.title(title)
                    .status(Status::Published)
                    .published_at(laravel::now() - days.days())
                    .content(blocks::from_markdown("Some **bold** words."))
            })
            .create()
            .await?;
    }
    Post::factory().state(|post, _| post.title("A draft")).create().await?;

    let response = app.get("/feed").await;
    response
        .assert_ok()
        .assert_header("content-type", "application/rss+xml; charset=utf-8");
    let xml = response.text();

    assert_eq!(texts(&xml, "title")[1..], ["Tom & <Jerry>", "Middle"]);
    assert!(texts(&xml, "pubDate")[0].ends_with("+0000"));
    assert!(texts(&xml, "encoded").is_empty());

    settings(|site| site.feed_full_text = true).await?;
    let xml = app.get("/feed").await.text();
    assert_eq!(
        texts(&xml, "encoded")[0].trim(),
        "<p>Some <strong>bold</strong> words.</p>"
    );

    Ok(())
}

#[laravel::test]
async fn robots_txt_points_at_the_sitemap(app: Application) {
    app.get("/robots.txt")
        .await
        .assert_ok()
        .assert_header("content-type", "text/plain; charset=utf-8")
        .assert_see("Disallow: /admin/")
        .assert_see(&format!("Sitemap: {SITE}/sitemap.xml"));
}

#[laravel::test]
async fn a_site_may_discourage_search_engines(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    Post::factory()
        .published()
        .state(|post, _| post.slug("hello"))
        .create()
        .await?;

    app.put("/admin/settings/reading")
        .acting_as(&admin)
        .form([
            ("front_page", "posts"),
            ("posts_per_page", "10"),
            ("feed_full_text", "0"),
            ("feed_full_text", "1"),
            ("discourage_search_engines", "0"),
            ("discourage_search_engines", "1"),
        ])
        .await
        .assert_redirect_to("/admin/settings/reading");
    let settings = SiteSettings::load().await?;
    assert!(settings.discourage_search_engines);
    assert!(settings.feed_full_text);

    for path in ["/", "/blog/hello"] {
        app.get(path).await.assert_head().meta("robots", "noindex, nofollow");
    }
    app.get("/robots.txt")
        .await
        .assert_see("Disallow: /")
        .assert_dont_see("Sitemap:");
    app.get("/sitemap.xml").await.assert_not_found();

    app.put("/admin/settings/reading")
        .acting_as(&admin)
        .form([
            ("front_page", "posts"),
            ("posts_per_page", "10"),
            ("feed_full_text", "0"),
            ("discourage_search_engines", "0"),
        ])
        .await;
    assert!(!SiteSettings::load().await?.discourage_search_engines);

    Ok(())
}
