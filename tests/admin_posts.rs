use app::models::{Category, Post, Status, Tag, User};
use app::support::blocks;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

#[laravel::test]
async fn guests_cannot_reach_posts(app: Application) {
    app.get("/admin/posts").await.assert_redirect_to("/admin/login");
    app.get("/admin/posts/create").await.assert_redirect_to("/admin/login");
}

#[laravel::test]
async fn authors_see_only_their_own_posts(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    Post::factory()
        .for_(Post::author, &author)
        .state(|post, _| post.title("Mine"))
        .create()
        .await?;
    Post::factory()
        .state(|post, _| post.title("Somebody else's"))
        .create()
        .await?;

    app.get("/admin/posts?author=0")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_view_is("admin.posts.index")
        .assert_see_text("Mine")
        .assert_dont_see_text("Somebody else's")
        .assert_dont_see_text("All authors");

    Ok(())
}

#[laravel::test]
async fn editors_see_and_filter_every_post(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    Post::factory().state(|post, _| post.title("A draft")).create().await?;
    Post::factory()
        .published()
        .state(|post, _| post.title("Out in the world"))
        .create()
        .await?;

    app.get("/admin/posts")
        .acting_as(&editor)
        .await
        .assert_see_text("A draft")
        .assert_see_text("Out in the world")
        .assert_see_text("All authors");

    app.get("/admin/posts?status=published")
        .acting_as(&editor)
        .await
        .assert_see_text("Out in the world")
        .assert_dont_see_text("A draft");

    app.get("/admin/posts?search=WORLD")
        .acting_as(&editor)
        .await
        .assert_see_text("Out in the world")
        .assert_dont_see_text("A draft");

    Ok(())
}

#[laravel::test]
async fn filters_reload_only_the_results_for_htmx(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;

    app.get("/admin/posts?search=nothing")
        .acting_as(&editor)
        .header("HX-Request", "true")
        .header("HX-Target", "results")
        .await
        .assert_ok()
        .assert_see_text("No posts match these filters.")
        .assert_dont_see_html("<html");

    Ok(())
}

#[laravel::test]
async fn the_post_form_renders(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    Category::factory()
        .state(|category, _| category.name("News"))
        .create()
        .await?;

    app.get("/admin/posts/create")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Editor")
        .equals("kind", json!("post"))
        .equals("entry", json!(null))
        .equals("author", json!(author.name))
        .equals("categories.0.name", json!("News"))
        .satisfies("urls.save", |url: String| url.ends_with("/admin/posts"))
        .equals("urls.publication", json!(null));

    Ok(())
}

#[laravel::test]
async fn authors_create_drafts_with_categories_and_tags(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let news = Category::factory().create().await?;
    let rust = Tag::factory()
        .state(|tag, _| tag.name("rust").slug("rust"))
        .create()
        .await?;

    let response = app
        .post("/admin/posts")
        .acting_as(&author)
        .json(json!({
            "title": "Hello, AnvilPress",
            "slug": "",
            "content": { "version": 1, "blocks": [
                { "type": "heading", "data": { "level": 2, "text": "Hello" } },
                { "type": "paragraph", "data": { "text": "First <strong>post</strong>.<script>alert(1)</script>" } },
            ] },
            "category_ids": [news.id],
            "tag_ids": [rust.id],
            "new_tags": "Release Notes, rust",
        }))
        .await;

    let post = Post::query()
        .filter(Post::slug.eq("hello-anvilpress"))
        .with((Post::categories, Post::tags))
        .first_or_fail()
        .await?;

    response.assert_redirect_to(format!("/admin/posts/{}/edit", post.id));
    assert_eq!(post.author_id, author.id);
    assert_eq!(post.status, Status::Draft);
    assert_eq!(post.content, blocks::from_markdown("## Hello\n\nFirst **post**."));
    assert_eq!(
        post.categories.iter().map(|category| category.id).collect::<Vec<_>>(),
        [news.id]
    );

    let mut tags: Vec<_> = post.tags.iter().map(|tag| tag.slug.as_str()).collect();
    tags.sort();
    assert_eq!(tags, ["release-notes", "rust"]);

    Ok(())
}

#[laravel::test]
async fn a_post_needs_a_title(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "")])
        .await
        .assert_invalid(&["title"]);

    app.assert_database_count("posts", 0).await;

    Ok(())
}

#[laravel::test]
async fn generated_slugs_get_a_suffix_but_typed_ones_must_be_free(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    Post::factory().state(|post, _| post.slug("hello")).create().await?;

    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "Hello")])
        .await
        .assert_redirect();
    app.assert_database_has("posts", json!({ "slug": "hello-2" })).await;

    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "Another"), ("slug", "Hello")])
        .await
        .assert_invalid(&["slug"]);

    Ok(())
}

#[laravel::test]
async fn authors_cannot_touch_other_peoples_posts(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory().create().await?;
    let id = post.id;

    app.get(format!("/admin/posts/{id}/edit"))
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.put(format!("/admin/posts/{id}"))
        .acting_as(&author)
        .form([("title", "Hijacked")])
        .await
        .assert_forbidden();
    app.post(format!("/admin/posts/{id}/publication"))
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.delete(format!("/admin/posts/{id}"))
        .acting_as(&author)
        .await
        .assert_forbidden();

    assert_eq!(Post::find_or_fail(id).await?.title, post.title);

    Ok(())
}

#[laravel::test]
async fn editors_update_anyones_post(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let tag = Tag::factory().create().await?;
    let post = Post::factory().has(Post::tags, &tag).create().await?;

    app.get(format!("/admin/posts/{}/edit", post.id))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Editor")
        .equals("entry.id", json!(post.id))
        .equals("entry.tag_ids", json!([tag.id]))
        .equals("entry.deleted_at", json!(null))
        .missing("entry.author_id")
        .satisfies("urls.trash", |url: String| {
            url.ends_with(&format!("/admin/posts/{}", post.id))
        })
        .satisfies("urls.block_conversions", |url: String| {
            url.ends_with("/admin/block-conversions")
        });

    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&editor)
        .form([("title", "Renamed"), ("slug", "renamed")])
        .await
        .assert_redirect_to(format!("/admin/posts/{}/edit", post.id))
        .assert_session_has("status", "Post saved.");

    let post = Post::find_or_fail(post.id).await?;
    assert_eq!(post.title, "Renamed");
    assert_eq!(post.slug, "renamed");
    assert_eq!(post.tags().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn keeping_the_same_slug_is_not_a_conflict(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory()
        .for_(Post::author, &author)
        .state(|post, _| post.slug("mine"))
        .create()
        .await?;

    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&author)
        .form([("title", "Still mine"), ("slug", "mine")])
        .await
        .assert_valid(&["slug", "title"])
        .assert_session_has("status", "Post saved.");

    Ok(())
}

#[laravel::test]
async fn authors_publish_schedule_and_unpublish_their_posts(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory().for_(Post::author, &author).create().await?;
    let publication = format!("/admin/posts/{}/publication", post.id);

    app.post(&publication)
        .acting_as(&author)
        .form([("publish_at", "")])
        .await
        .assert_session_has("status", "Post published.");
    let published = Post::find_or_fail(post.id).await?;
    assert_eq!(published.status, Status::Published);
    assert!(published.published_at.is_some());

    app.get(format!("/admin/posts/{}/edit", post.id))
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("entry.status", json!("published"));

    app.delete(&publication).acting_as(&author).await.assert_redirect();
    assert_eq!(Post::find_or_fail(post.id).await?.status, Status::Draft);

    let tomorrow = (laravel::now() + 1.day()).format("%Y-%m-%dT%H:%M");
    app.post(&publication)
        .acting_as(&author)
        .form([("publish_at", tomorrow.as_str())])
        .await
        .assert_session_has("status", "Post scheduled.");
    assert_eq!(Post::find_or_fail(post.id).await?.status, Status::Scheduled);

    app.get(format!("/admin/posts/{}/edit", post.id))
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("entry.status", json!("scheduled"));

    Ok(())
}

#[laravel::test]
async fn a_publication_date_must_be_valid(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory().for_(Post::author, &author).create().await?;

    app.post(format!("/admin/posts/{}/publication", post.id))
        .acting_as(&author)
        .form([("publish_at", "tomorrow")])
        .await
        .assert_invalid(&["publish_at"]);

    assert_eq!(Post::find_or_fail(post.id).await?.status, Status::Draft);

    Ok(())
}

#[laravel::test]
async fn deleting_a_post_moves_it_to_the_trash(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory()
        .published()
        .for_(Post::author, &author)
        .state(|post, _| post.title("Old news").slug("old-news"))
        .create()
        .await?;

    app.delete(format!("/admin/posts/{}", post.id))
        .acting_as(&author)
        .await
        .assert_redirect_to("/admin/posts")
        .assert_session_has("status", "Post moved to the trash.");

    assert!(Post::find_or_fail(post.id).await?.is_trashed());
    app.get("/blog/old-news").await.assert_status(404);
    app.get("/admin/posts")
        .acting_as(&author)
        .await
        .assert_dont_see_text("Old news");
    app.get("/admin/posts?trashed=true")
        .acting_as(&author)
        .await
        .assert_see_text("Old news")
        .assert_see_text("deleted for good after 30 days");

    Ok(())
}

#[laravel::test]
async fn trashed_posts_can_be_restored_as_drafts(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory()
        .published()
        .for_(Post::author, &author)
        .state(|post, _| post.deleted_at(laravel::now()))
        .create()
        .await?;

    app.get(format!("/admin/posts/{}/edit", post.id))
        .acting_as(&author)
        .await
        .assert_inertia()
        .satisfies("entry.deleted_at", |deleted_at: Option<String>| deleted_at.is_some())
        .equals("trash_days", json!(30));

    app.post(format!("/admin/posts/{}/restoration", post.id))
        .acting_as(&author)
        .await
        .assert_session_has("status", "Post restored as a draft.");

    let post = Post::find_or_fail(post.id).await?;
    assert!(!post.is_trashed());
    assert_eq!(post.status, Status::Draft);

    Ok(())
}

#[laravel::test]
async fn trashed_posts_cannot_be_edited_or_published(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory()
        .for_(Post::author, &author)
        .state(|post, _| post.title("Binned").deleted_at(laravel::now()))
        .create()
        .await?;

    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&author)
        .form([("title", "Changed")])
        .await
        .assert_session_has("error", "Restore the post before editing it.");
    app.post(format!("/admin/posts/{}/publication", post.id))
        .acting_as(&author)
        .await
        .assert_session_has("error", "Restore the post before publishing it.");

    let post = Post::find_or_fail(post.id).await?;
    assert_eq!(post.title, "Binned");
    assert_eq!(post.status, Status::Draft);

    Ok(())
}

#[laravel::test]
async fn only_trashed_posts_can_be_deleted_for_good(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let live = Post::factory().for_(Post::author, &author).create().await?;
    let binned = Post::factory()
        .for_(Post::author, &author)
        .state(|post, _| post.deleted_at(laravel::now()))
        .create()
        .await?;

    app.delete(format!("/admin/trash/{}", live.id))
        .acting_as(&author)
        .await
        .assert_session_has("error", "Move the post to the trash first.");
    app.assert_model_exists(&live).await;

    app.delete(format!("/admin/trash/{}", binned.id))
        .acting_as(&author)
        .await
        .assert_session_has("status", "Post deleted for good.");
    app.assert_model_missing(&binned).await;

    Ok(())
}

#[laravel::test]
async fn authors_cannot_bin_other_peoples_posts(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let post = Post::factory()
        .state(|post, _| post.deleted_at(laravel::now()))
        .create()
        .await?;

    app.post(format!("/admin/posts/{}/restoration", post.id))
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.delete(format!("/admin/trash/{}", post.id))
        .acting_as(&author)
        .await
        .assert_forbidden();

    app.assert_model_exists(&post).await;

    Ok(())
}

#[laravel::test]
async fn the_excerpt_is_saved_and_describes_the_post(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "With an excerpt"), ("excerpt", "A short summary.")])
        .await
        .assert_redirect();

    let post = Post::query()
        .filter(Post::slug.eq("with-an-excerpt"))
        .first_or_fail()
        .await?;
    assert_eq!(post.excerpt, "A short summary.");

    app.post(format!("/admin/posts/{}/publication", post.id))
        .acting_as(&author)
        .await
        .assert_redirect();
    app.get("/blog/with-an-excerpt")
        .await
        .assert_see_html(r#"<meta name="description" content="A short summary.">"#);

    Ok(())
}

#[laravel::test]
async fn content_must_be_a_valid_document(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    for content in [
        json!("Plain text is not a document."),
        json!({ "version": 1, "blocks": [{ "type": "heading", "data": { "level": 1, "text": "Too big" } }] }),
        json!({ "version": 1, "blocks": [{ "type": "video", "data": {} }] }),
    ] {
        app.post("/admin/posts")
            .acting_as(&author)
            .json(json!({ "title": "Broken", "content": content }))
            .await
            .assert_invalid(&["content"]);
    }

    app.post("/admin/posts")
        .acting_as(&author)
        .json(json!({ "title": "Broken", "content": {
            "version": 1,
            "blocks": [{ "type": "paragraph", "data": { "text": "fine" } }, { "type": "heading", "data": { "level": 5, "text": "x" } }]
        } }))
        .await
        .assert_invalid_messages(&[("content", "Block 2: A heading's level must be 2, 3 or 4.")]);

    app.assert_database_count("posts", 0).await;

    Ok(())
}

#[laravel::test]
async fn documents_keep_their_spaces_and_empty_fields(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let content = json!({ "version": 1, "blocks": [
        { "type": "paragraph", "data": { "text": "" } },
        { "type": "paragraph", "data": { "text": " spaced <em>text</em> " } },
        { "type": "quote", "data": { "text": "Words", "citation": "" } },
        { "type": "code", "data": { "code": "    indented\n", "language": "" } },
    ] });

    app.post("/admin/posts")
        .acting_as(&author)
        .json(json!({ "title": "  Spaced  ", "content": content }))
        .await
        .assert_redirect();

    let post = Post::query().first_or_fail().await?;
    assert_eq!(post.title, "Spaced");
    assert_eq!(serde_json::to_value(&post.content)?, content);

    Ok(())
}
