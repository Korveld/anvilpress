use app::actions::publishing;
use app::models::{Post, Role, User};
use app::seeders;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

#[laravel::test]
async fn the_demo_content_shows_on_the_site(app: Application) -> laravel::Result<()> {
    app.seed(seeders::database).await;

    let admin = User::query()
        .filter(User::email.eq("admin@example.com"))
        .first_or_fail()
        .await?;
    assert_eq!(admin.role, Role::Admin);
    assert_eq!(Post::query().filter(Post::published()).count().await?, 6);

    app.get("/blog/hello-anvilpress").await.assert_ok();
    app.get("/")
        .await
        .assert_see_html(r#"<a href="http://localhost:8000/about">About</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/about/team">Team</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/category/news">News</a>"#);
    app.get("/blog/draft").await.assert_status(404);
    app.get("/blog/coming-soon").await.assert_status(404);

    app.travel(3.minutes());
    publishing::publish_due().await?;

    app.get("/blog/coming-soon").await.assert_ok();

    Ok(())
}
