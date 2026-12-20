use app::models::{Category, Post, Status, Tag, User};
use app::support::blocks;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

#[laravel::test]
async fn a_published_post_is_shown_by_its_slug(app: Application) -> laravel::Result<()> {
    let author = User::factory().state(|user, _| user.name("Jane Doe")).create().await?;
    let news = Category::factory()
        .state(|category, _| category.name("News"))
        .create()
        .await?;
    let rust = Tag::factory().state(|tag, _| tag.name("rust")).create().await?;
    Post::factory()
        .published()
        .for_(Post::author, &author)
        .has(Post::categories, &news)
        .has(Post::tags, &rust)
        .state(|post, _| {
            post.title("Hello, AnvilPress")
                .slug("hello-anvilpress")
                .content(blocks::from_markdown("First paragraph.\n\nSecond paragraph."))
        })
        .create()
        .await?;

    app.get("/blog/hello-anvilpress")
        .await
        .assert_ok()
        .assert_view_is("anvil::single")
        .assert_see_html("<title>Hello, AnvilPress - ")
        .assert_see_html("<h1>Hello, AnvilPress</h1>")
        .assert_see("Jane Doe")
        .assert_see_html("<p>First paragraph.</p>")
        .assert_see_html("<p>Second paragraph.</p>")
        .assert_see("News")
        .assert_see("#rust");

    Ok(())
}

#[laravel::test]
async fn drafts_and_scheduled_posts_are_not_found(app: Application) -> laravel::Result<()> {
    Post::factory().state(|post, _| post.slug("draft")).create().await?;
    Post::factory()
        .scheduled()
        .state(|post, _| post.slug("scheduled"))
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

    for slug in ["draft", "scheduled", "future", "missing"] {
        app.get(format!("/blog/{slug}")).await.assert_status(404);
    }

    Ok(())
}

#[laravel::test]
async fn markdown_is_rendered_and_sanitized(app: Application) -> laravel::Result<()> {
    Post::factory()
        .published()
        .state(|post, _| {
            post.title("<script>alert(1)</script>")
                .slug("xss")
                .content(blocks::from_markdown("Some **bold** text.\n\n<script>alert(2)</script>\n\n<img src=x onerror=alert(3)>\n\n[click](javascript:alert(4))"))
        })
        .create()
        .await?;

    app.get("/blog/xss")
        .await
        .assert_ok()
        .assert_see_html("<strong>bold</strong>")
        .assert_see_html("&lt;script&gt;alert(1)&lt;/script&gt;")
        .assert_dont_see_html("<script>alert(1)</script>")
        .assert_dont_see_html("alert(2)")
        .assert_dont_see_html("onerror")
        .assert_dont_see_html("javascript:");

    Ok(())
}
