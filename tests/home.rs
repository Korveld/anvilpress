use app::models::Post;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_home_page_lists_published_posts(app: Application) -> laravel::Result<()> {
    Post::factory()
        .published()
        .state(|post, _| post.title("Hello, AnvilPress").slug("hello-anvilpress"))
        .create()
        .await?;
    Post::factory()
        .state(|post, _| post.title("Secret draft"))
        .create()
        .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_view_is("anvil::home")
        .assert_see("Hello, AnvilPress")
        .assert_see("/blog/hello-anvilpress")
        .assert_dont_see("Secret draft");

    Ok(())
}

#[laravel::test]
async fn the_home_page_works_without_posts(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see("Nothing has been published yet.");
}
