use app::models::{Category, Post, Tag, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_cannot_reach_categories_or_tags(app: Application) {
    app.get("/admin/categories").await.assert_redirect_to("/admin/login");
    app.get("/admin/tags").await.assert_redirect_to("/admin/login");
}

#[laravel::test]
async fn authors_cannot_manage_categories_or_tags(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let category = Category::factory().create().await?;
    let tag = Tag::factory().create().await?;

    for list in ["/admin/categories", "/admin/tags"] {
        app.get(list).acting_as(&author).await.assert_forbidden();
    }

    app.post("/admin/categories")
        .acting_as(&author)
        .form([("name", "Sneaky")])
        .await
        .assert_forbidden();

    for (path, id) in [("categories", category.id), ("tags", tag.id)] {
        app.get(format!("/admin/{path}/{id}/edit"))
            .acting_as(&author)
            .await
            .assert_forbidden();
        app.put(format!("/admin/{path}/{id}"))
            .acting_as(&author)
            .form([("name", "Hijacked")])
            .await
            .assert_forbidden();
        app.delete(format!("/admin/{path}/{id}"))
            .acting_as(&author)
            .await
            .assert_forbidden();
    }

    assert_eq!(Category::find_or_fail(category.id).await?.name, category.name);
    assert_eq!(Tag::find_or_fail(tag.id).await?.name, tag.name);

    app.get("/admin")
        .acting_as(&author)
        .await
        .assert_dont_see_html(r#"/admin/categories""#)
        .assert_dont_see_html(r#"/admin/tags""#);

    Ok(())
}

#[laravel::test]
async fn lists_count_posts_outside_the_trash(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let news = Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;
    Category::factory()
        .state(|category, _| category.name("Guides").slug("guides"))
        .create()
        .await?;
    Post::factory().count(2).has(Post::categories, &news).create().await?;
    Post::factory()
        .has(Post::categories, &news)
        .state(|post, _| post.deleted_at(laravel::now()))
        .create()
        .await?;
    let rust = Tag::factory()
        .state(|tag, _| tag.name("rust").slug("rust"))
        .create()
        .await?;
    Post::factory().has(Post::tags, &rust).create().await?;

    app.get("/admin/categories")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_view_is("admin.terms.index")
        .assert_see_text("Add category")
        .assert_see_text_in_order(&["Guides", "guides", "0", "News", "news", "2"])
        .assert_see_html(r#"aria-current="page""#);

    app.get("/admin/tags")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_see_text("Add tag")
        .assert_see_text_in_order(&["rust", "rust", "1"]);

    app.get("/admin")
        .acting_as(&editor)
        .await
        .assert_see_html(r#"/admin/categories""#)
        .assert_see_html(r#"/admin/tags""#);

    Ok(())
}

#[laravel::test]
async fn search_reloads_only_the_results(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    Tag::factory()
        .state(|tag, _| tag.name("Release notes"))
        .create()
        .await?;
    Tag::factory().state(|tag, _| tag.name("Security")).create().await?;

    app.get("/admin/tags?search=RELEASE")
        .acting_as(&editor)
        .header("HX-Request", "true")
        .header("HX-Target", "results")
        .await
        .assert_ok()
        .assert_see_text("Release notes")
        .assert_dont_see_text("Security")
        .assert_dont_see_html("<html");

    app.get("/admin/tags?search=nothing")
        .acting_as(&editor)
        .await
        .assert_see_text("Nothing matches this search.");

    Ok(())
}

#[laravel::test]
async fn editors_add_categories_with_slugs_from_their_names(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    Category::factory()
        .state(|category, _| category.name("Old news").slug("release-notes"))
        .create()
        .await?;

    app.post("/admin/categories")
        .acting_as(&editor)
        .form([("name", "Release Notes"), ("slug", "")])
        .await
        .assert_redirect_to("/admin/categories")
        .assert_session_has("status", "Category added.");
    app.post("/admin/tags")
        .acting_as(&editor)
        .form([("name", "Web Dev"), ("slug", "  WebDev Tips ")])
        .await
        .assert_session_has("status", "Tag added.");

    let category = Category::query()
        .filter(Category::name.eq("Release Notes"))
        .first_or_fail()
        .await?;
    assert_eq!(category.slug, "release-notes-2");
    let tag = Tag::query().filter(Tag::name.eq("Web Dev")).first_or_fail().await?;
    assert_eq!(tag.slug, "webdev-tips");

    Ok(())
}

#[laravel::test]
async fn names_and_typed_slugs_must_be_free(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;
    Tag::factory()
        .state(|tag, _| tag.name("rust").slug("rust"))
        .create()
        .await?;

    app.post("/admin/categories")
        .acting_as(&editor)
        .form([("name", "NEWS")])
        .await
        .assert_invalid(&["name"]);
    app.post("/admin/categories")
        .acting_as(&editor)
        .form([("name", "Updates"), ("slug", "News")])
        .await
        .assert_invalid(&["slug"]);
    app.post("/admin/categories")
        .acting_as(&editor)
        .form([("name", ""), ("slug", "!!!")])
        .await
        .assert_invalid(&["name"]);
    app.post("/admin/tags")
        .acting_as(&editor)
        .form([("name", "Rust")])
        .await
        .assert_invalid(&["name"]);

    assert_eq!(Category::query().count().await?, 1);
    assert_eq!(Tag::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn the_edit_form_renders_and_renames(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let tag = Tag::factory()
        .state(|tag, _| tag.name("rust").slug("rust"))
        .create()
        .await?;
    Post::factory().count(3).has(Post::tags, &tag).create().await?;

    app.get(format!("/admin/tags/{}/edit", tag.id))
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_view_is("admin.terms.edit")
        .assert_see_text("Edit tag")
        .assert_see_text("3 posts use this tag.")
        .assert_see_html(r#"value="rust""#);

    app.put(format!("/admin/tags/{}", tag.id))
        .acting_as(&editor)
        .form([("name", "Rust"), ("slug", "rust")])
        .await
        .assert_valid(&["name", "slug"])
        .assert_redirect_to("/admin/tags")
        .assert_session_has("status", "Tag saved.");

    let tag = Tag::find_or_fail(tag.id).await?;
    assert_eq!(tag.name, "Rust");
    assert_eq!(tag.slug, "rust");

    Ok(())
}

#[laravel::test]
async fn renaming_cannot_take_another_terms_name_or_slug(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;
    let guides = Category::factory()
        .state(|category, _| category.name("Guides").slug("guides"))
        .create()
        .await?;

    app.put(format!("/admin/categories/{}", guides.id))
        .acting_as(&editor)
        .form([("name", "news"), ("slug", "guides")])
        .await
        .assert_invalid(&["name"]);
    app.put(format!("/admin/categories/{}", guides.id))
        .acting_as(&editor)
        .form([("name", "How-tos"), ("slug", "news")])
        .await
        .assert_invalid(&["slug"]);

    let guides = Category::find_or_fail(guides.id).await?;
    assert_eq!(guides.name, "Guides");
    assert_eq!(guides.slug, "guides");

    Ok(())
}

#[laravel::test]
async fn deleting_a_category_or_tag_keeps_its_posts(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let news = Category::factory().create().await?;
    let rust = Tag::factory().create().await?;
    let post = Post::factory()
        .has(Post::categories, &news)
        .has(Post::tags, &rust)
        .create()
        .await?;

    app.delete(format!("/admin/categories/{}", news.id))
        .acting_as(&editor)
        .await
        .assert_redirect_to("/admin/categories")
        .assert_session_has("status", "Category deleted. Its posts were kept.");
    app.delete(format!("/admin/tags/{}", rust.id))
        .acting_as(&editor)
        .await
        .assert_session_has("status", "Tag deleted. Its posts were kept.");

    app.assert_model_missing(&news).await;
    app.assert_model_missing(&rust).await;
    app.assert_model_exists(&post).await;
    app.assert_database_count("category_post", 0).await;
    app.assert_database_count("post_tag", 0).await;

    Ok(())
}

#[laravel::test]
async fn long_lists_page_with_escaped_labels(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    for n in 0..21 {
        Tag::factory()
            .state(move |tag, _| tag.name(format!("tag {n:02}")).slug(format!("tag-{n:02}")))
            .create()
            .await?;
    }

    app.get("/admin/tags")
        .acting_as(&editor)
        .await
        .assert_see_html(r#"<nav aria-label="Pagination""#)
        .assert_see_html(r#"<span class="px-3 py-1.5 text-fg-muted">« Previous</span>"#)
        .assert_see_html(r#"aria-current="page""#)
        .assert_see_text("Next »")
        .assert_dont_see_text("&laquo;");
    app.get("/admin/tags?page=2")
        .acting_as(&editor)
        .await
        .assert_see_text("tag 20")
        .assert_see_html(r#"<span class="px-3 py-1.5 text-fg-muted">Next »</span>"#);

    Ok(())
}
