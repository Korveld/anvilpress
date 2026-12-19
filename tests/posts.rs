use app::models::{Post, Status, User};
use app::support::blocks::Document;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

#[laravel::test]
async fn new_posts_are_drafts(_app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    let post = create!(Post {
        author: &author,
        title: "Hello",
        slug: "hello",
    })
    .await?;

    assert_eq!(post.status, Status::Draft);
    assert_eq!(post.content, Document::default());
    assert_eq!(post.published_at, None);

    Ok(())
}

#[laravel::test]
async fn only_published_posts_whose_date_has_come_are_visible(app: Application) -> laravel::Result<()> {
    let visible = Post::factory().published().create().await?;
    Post::factory().create().await?;
    Post::factory().scheduled().create().await?;
    Post::factory()
        .state(|post, _| post.status(Status::Published).published_at(laravel::now() + 1.hour()))
        .create()
        .await?;

    let posts = Post::query().filter(Post::published()).get().await?;

    assert_eq!(posts.iter().map(|post| post.id).collect::<Vec<_>>(), [visible.id]);

    app.travel(2.hours());
    assert_eq!(Post::query().filter(Post::published()).count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn a_post_loads_its_author(_app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory().for_(Post::author, &author).create().await?;

    let post = Post::query()
        .filter(Post::id.eq(post.id))
        .with(Post::author)
        .first_or_fail()
        .await?;

    assert_eq!(post.author.id, author.id);

    Ok(())
}

#[laravel::test]
async fn an_author_with_posts_cannot_be_deleted(_app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    Post::factory().for_(Post::author, &author).create().await?;

    assert!(author.clone().delete().await.is_err());
    User::find_or_fail(author.id).await?;

    Ok(())
}
