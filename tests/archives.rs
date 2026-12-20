use app::models::{Category, Media, Post, Status, Tag};
use app::support::blocks;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

#[laravel::test]
async fn a_category_lists_its_published_posts(app: Application) -> laravel::Result<()> {
    let news = Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;
    let other = Category::factory().create().await?;
    Post::factory()
        .published()
        .has(Post::categories, &news)
        .state(|post, _| post.title("Fresh news").slug("fresh-news"))
        .create()
        .await?;
    Post::factory()
        .published()
        .has(Post::categories, &other)
        .state(|post, _| post.title("Elsewhere"))
        .create()
        .await?;
    for (title, status, offset) in [
        ("Draft news", Status::Draft, 0),
        ("Scheduled news", Status::Scheduled, 1),
        ("Future news", Status::Published, 1),
    ] {
        Post::factory()
            .has(Post::categories, &news)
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
        .has(Post::categories, &news)
        .state(|post, _| post.title("Binned news").deleted_at(laravel::now()))
        .create()
        .await?;

    app.get("/category/news")
        .await
        .assert_ok()
        .assert_view_is("anvil::archive")
        .assert_see_html("<title>News - ")
        .assert_see("Category")
        .assert_see("Fresh news")
        .assert_see_html("/blog/fresh-news")
        .assert_dont_see("Elsewhere")
        .assert_dont_see("Draft news")
        .assert_dont_see("Scheduled news")
        .assert_dont_see("Future news")
        .assert_dont_see("Binned news");

    Ok(())
}

#[laravel::test]
async fn a_tag_lists_its_published_posts(app: Application) -> laravel::Result<()> {
    let rust = Tag::factory()
        .state(|tag, _| tag.name("rust").slug("rust"))
        .create()
        .await?;
    Post::factory()
        .published()
        .has(Post::tags, &rust)
        .state(|post, _| post.title("Tagged post"))
        .create()
        .await?;
    Post::factory()
        .has(Post::tags, &rust)
        .state(|post, _| post.title("Tagged draft"))
        .create()
        .await?;
    Post::factory()
        .published()
        .state(|post, _| post.title("Untagged post"))
        .create()
        .await?;

    app.get("/tag/rust")
        .await
        .assert_ok()
        .assert_view_is("anvil::archive")
        .assert_see("Tag")
        .assert_see("Tagged post")
        .assert_dont_see("Tagged draft")
        .assert_dont_see("Untagged post");

    Ok(())
}

#[laravel::test]
async fn archives_without_posts_say_so(app: Application) -> laravel::Result<()> {
    Category::factory()
        .state(|category, _| category.slug("empty"))
        .create()
        .await?;
    Tag::factory().state(|tag, _| tag.slug("quiet")).create().await?;

    app.get("/category/empty")
        .await
        .assert_ok()
        .assert_see("No posts in this category yet.");
    app.get("/tag/quiet")
        .await
        .assert_ok()
        .assert_see("No posts in this tag yet.");

    Ok(())
}

#[laravel::test]
async fn unknown_categories_and_tags_are_not_found(app: Application) {
    app.get("/category/missing")
        .await
        .assert_not_found()
        .assert_see("Page not found");
    app.get("/tag/missing").await.assert_not_found();
}

#[laravel::test]
async fn post_cards_show_the_cover_date_summary_and_categories(app: Application) -> laravel::Result<()> {
    let news = Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;
    let cover = Media::factory()
        .state(|media, _| media.path("cover.jpg").filename("cover.jpg"))
        .create()
        .await?;
    let cover_id = cover.id;
    Post::factory()
        .published()
        .has(Post::categories, &news)
        .state(move |post, _| {
            post.title("With a cover")
                .featured_media_id(cover_id)
                .content(blocks::from_markdown("The first words of the post."))
        })
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see_html(
            r#"<img src="http://localhost:8000/media/cover.jpg" alt="" width="800" height="600" loading="lazy">"#,
        )
        .assert_see("The first words of the post.")
        .assert_see_html(r#"<a href="http://localhost:8000/category/news">News</a>"#)
        .assert_see_html("<time datetime=");

    Ok(())
}

#[laravel::test]
async fn a_post_links_its_categories_and_tags(app: Application) -> laravel::Result<()> {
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
        .state(|post, _| post.slug("linked"))
        .create()
        .await?;

    app.get("/blog/linked")
        .await
        .assert_ok()
        .assert_see_html(r#"<a href="http://localhost:8000/category/news">News</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/tag/rust">#rust</a>"#);

    Ok(())
}

#[laravel::test]
async fn the_base_theme_is_accessible(app: Application) -> laravel::Result<()> {
    app.get("/")
        .await
        .assert_ok()
        .assert_see_html(r#"<html lang="en">"#)
        .assert_see_html(r##"<a class="skip-link" href="#content">Skip to content</a>"##)
        .assert_see_html(r#"<header class="site-header">"#)
        .assert_see_html(r#"<main id="content""#)
        .assert_see_html(r#"<footer class="site-footer">"#)
        .assert_see_html(r#"aria-current="page""#);

    Ok(())
}
