use std::sync::{Arc, Mutex};

use app::actions::{posts, publishing};
use app::models::{Media, Page, Post, SiteSettings, Status, User};
use app::support::blocks;
use app::support::hooks::catalog::{
    ContentRender, Entry, HeadMeta, MediaFile, MediaUploaded, MetaTag, PageBeforeContent, PostAfterContent,
    PostDeleted, PostDraft, PostExcerpt, PostPublished, PostRestored, PostSaved, PostSaving, PostTrashed, PublicPage,
    Rendering,
};
use app::support::hooks::{Action, Filter, HookError, Hooks, Rejection, Reply};
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn hooks() -> laravel::Result<Inject<Hooks>> {
    laravel::resolve::<Hooks>().await
}

/// Records each time the action `A` is told, as `name:id`...
fn record<A: Action<Payload = Entry> + 'static>(hooks: &Hooks, told: &Arc<Mutex<Vec<String>>>) {
    let told = Arc::clone(told);
    hooks.action::<A, _, _>("test", 10, move |entry| {
        let told = Arc::clone(&told);
        async move {
            told.lock().unwrap().push(format!("{}:{}", A::NAME, entry.id));
            Ok(())
        }
    });
}

#[laravel::test]
async fn filters_run_by_priority_then_in_the_order_they_were_added() -> laravel::Result<()> {
    let hooks = Hooks::default();
    for (owner, priority, letter) in [("b", 10, "b"), ("a", 5, "a"), ("c", 10, "c"), ("z", 20, "z")] {
        hooks.filter::<PostExcerpt, _, _>(
            owner,
            priority,
            move |text, _| async move { Ok(format!("{text}{letter}")) },
        );
    }

    let context = serde_json::from_value(json!({ "id": 1 }))?;
    assert_eq!(hooks.apply::<PostExcerpt>(String::new(), &context).await?, "abcz");

    hooks.remove_owner("c");
    assert_eq!(hooks.apply::<PostExcerpt>(String::new(), &context).await?, "abz");

    Ok(())
}

#[laravel::test]
async fn failing_and_malformed_handlers_are_skipped() -> laravel::Result<()> {
    let hooks = Hooks::default();
    hooks.filter::<PostExcerpt, _, _>("fails", 1, |_, _| async { Err(HookError::from("boom")) });
    hooks.add(
        <PostExcerpt as Filter>::NAME,
        "wrong-shape",
        2,
        Arc::new(|_| Box::pin(async { Ok(Reply::Value(json!({ "not": "text" }))) })),
    )?;
    hooks.add(
        <PostExcerpt as Filter>::NAME,
        "refuses",
        3,
        Arc::new(|_| {
            Box::pin(async {
                Ok(Reply::Reject(Rejection {
                    field: "title".to_owned(),
                    message: "no".to_owned(),
                }))
            })
        }),
    )?;
    hooks.filter::<PostExcerpt, _, _>("too-long", 4, |_, _| async { Ok("x".repeat(5_000)) });
    hooks.filter::<PostExcerpt, _, _>("works", 5, |text, _| async move { Ok(format!("{text}!")) });

    let context = serde_json::from_value(json!({ "id": 1 }))?;
    assert_eq!(
        hooks.apply::<PostExcerpt>("Hello".to_owned(), &context).await?,
        "Hello!"
    );

    assert!(
        hooks
            .add(
                "post.nonexistent",
                "test",
                10,
                Arc::new(|_| Box::pin(async { Ok(Reply::Value(json!(null))) }))
            )
            .is_err()
    );

    Ok(())
}

#[laravel::test]
async fn content_render_changes_the_site_the_feed_and_the_preview(app: Application) -> laravel::Result<()> {
    let destinations = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&destinations);
    hooks()
        .await?
        .filter::<ContentRender, _, _>("test", 10, move |html, rendering: Rendering| {
            let seen = Arc::clone(&seen);
            async move {
                seen.lock().unwrap().push(format!("{:?}", rendering.destination));
                Ok(format!(
                    r#"{html}<aside class="note" onclick="alert(1)">Added</aside><script>alert(1)</script>"#
                ))
            }
        });
    let mut settings = SiteSettings::load().await?;
    settings.feed_full_text = true;
    settings.save().await?;
    let author = User::factory().create().await?;
    Post::factory()
        .published()
        .for_(Post::author, &author)
        .state(|post, _| post.slug("hello").content(blocks::from_markdown("First paragraph.")))
        .create()
        .await?;

    app.get("/blog/hello")
        .await
        .assert_ok()
        .assert_see_html(r#"<p>First paragraph.</p>"#)
        .assert_see_html(r#"<aside class="note">Added</aside>"#)
        .assert_dont_see_html("<script>alert(1)");
    app.get("/feed")
        .await
        .assert_ok()
        .assert_see_html("&lt;aside class=&quot;note&quot;&gt;Added&lt;/aside&gt;")
        .assert_dont_see("onclick");
    app.post("/admin/previews")
        .acting_as(&author)
        .json(json!({ "content": blocks::from_markdown("Draft.") }))
        .await
        .assert_ok()
        .assert_json_path("html", "<p>Draft.</p>\n<aside class=\"note\">Added</aside>");

    assert_eq!(*destinations.lock().unwrap(), ["Site", "Feed", "Preview"]);

    Ok(())
}

#[laravel::test]
async fn slots_show_cleaned_html_where_the_theme_asks_for_them(app: Application) -> laravel::Result<()> {
    let hooks = hooks().await?;
    hooks.filter::<PostAfterContent, _, _>("test", 10, |html, entry: Entry| async move {
        Ok(format!(
            r#"{html}<p class="thanks">Thanks for reading {}</p><img src="x" onerror="alert(1)">"#,
            entry.title
        ))
    });
    hooks.filter::<PageBeforeContent, _, _>("test", 10, |_, entry: Entry| async move {
        Ok(format!(
            r#"<p class="intro">{:?} at {}</p>"#,
            entry.kind,
            entry.url.unwrap_or_default()
        ))
    });
    Post::factory()
        .published()
        .state(|post, _| post.title("Hello").slug("hello"))
        .create()
        .await?;
    Page::factory()
        .state(|page, _| {
            page.title("About")
                .slug("about")
                .status(Status::Published)
                .published_at(laravel::now() - 1.day())
        })
        .create()
        .await?;

    app.get("/blog/hello")
        .await
        .assert_ok()
        .assert_see_html(r#"<p class="thanks">Thanks for reading Hello</p><img src="x">"#)
        .assert_dont_see_html("onerror");
    app.get("/about")
        .await
        .assert_ok()
        .assert_see_html(r#"<div class="content"><p class="intro">Page at http://localhost/about</p>"#);

    Ok(())
}

#[laravel::test]
async fn the_excerpt_filter_changes_lists_the_feed_and_descriptions(app: Application) -> laravel::Result<()> {
    hooks()
        .await?
        .filter::<PostExcerpt, _, _>("test", 10, |text, _| async move {
            Ok(format!("{}   — filtered", text.to_uppercase()))
        });
    Post::factory()
        .published()
        .state(|post, _| post.slug("hello").excerpt("A short summary."))
        .create()
        .await?;

    app.get("/").await.assert_ok().assert_see("A SHORT SUMMARY. — filtered");
    app.get("/feed")
        .await
        .assert_ok()
        .assert_see("A SHORT SUMMARY. — filtered");
    app.get("/blog/hello")
        .await
        .assert_ok()
        .assert_head()
        .meta("description", "A SHORT SUMMARY. — filtered");

    Ok(())
}

#[laravel::test]
async fn the_head_filter_adds_meta_tags_but_leaves_the_core_s_alone(app: Application) -> laravel::Result<()> {
    let templates = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&templates);
    let hooks = hooks().await?;
    hooks.filter::<HeadMeta, _, _>("test", 10, move |mut tags: Vec<MetaTag>, page: PublicPage| {
        let seen = Arc::clone(&seen);
        async move {
            seen.lock().unwrap().push(page.template);
            tags.push(MetaTag {
                name: "fediverse:creator".to_owned(),
                content: "@jane@example.com".to_owned(),
            });
            tags.push(MetaTag {
                name: "description".to_owned(),
                content: "Hijacked".to_owned(),
            });
            Ok(tags)
        }
    });
    hooks.filter::<HeadMeta, _, _>("bad-name", 20, |mut tags: Vec<MetaTag>, _| async move {
        tags.push(MetaTag {
            name: "\"><script>".to_owned(),
            content: "x".to_owned(),
        });
        Ok(tags)
    });
    Post::factory()
        .published()
        .state(|post, _| post.slug("hello").excerpt("The real summary."))
        .create()
        .await?;

    app.get("/blog/hello")
        .await
        .assert_ok()
        .assert_dont_see_html("<script>")
        .assert_head()
        .meta("fediverse:creator", "@jane@example.com")
        .meta("description", "The real summary.");
    app.get("/").await.assert_ok();
    app.get("/search?q=hello").await.assert_ok();

    assert_eq!(*templates.lock().unwrap(), ["single", "front-page", "search"]);

    Ok(())
}

#[laravel::test]
async fn post_saving_may_change_a_post_or_refuse_it(app: Application) -> laravel::Result<()> {
    hooks()
        .await?
        .filter::<PostSaving, _, _>("test", 10, |mut draft: PostDraft, _| async move {
            if draft.title.contains("forbidden") {
                return Err(HookError::Rejected(Rejection {
                    field: "title".to_owned(),
                    message: "That title isn't allowed here.".to_owned(),
                }));
            }
            draft.title = draft.title.trim().to_owned() + " (checked)";
            draft.excerpt = "Set by a plugin.".to_owned();
            // A plugin's document is checked like the editor's: this script is cleaned away...
            draft.content = serde_json::from_value(json!({ "version": 1, "blocks": [
            { "type": "paragraph", "data": { "text": "From the plugin<script>alert(1)</script>" } },
        ] }))
            .map_err(|error| HookError::Failed(error.to_string()))?;
            Ok(draft)
        });
    let author = User::factory().create().await?;

    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "A forbidden title")])
        .await
        .assert_invalid_messages(&[("title", "That title isn't allowed here.")]);
    app.assert_database_count("posts", 0).await;

    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "Hello")])
        .await
        .assert_redirect();

    let post = Post::query().first_or_fail().await?;
    assert_eq!(post.title, "Hello (checked)");
    assert_eq!(post.slug, "hello-checked");
    assert_eq!(post.excerpt, "Set by a plugin.");
    assert_eq!(blocks::render(&post.content), "<p>From the plugin</p>\n");

    Ok(())
}

#[laravel::test]
async fn a_broken_document_from_a_handler_is_dropped(app: Application) -> laravel::Result<()> {
    hooks()
        .await?
        .filter::<PostSaving, _, _>("test", 10, |mut draft: PostDraft, _| async move {
            draft.title = String::new();
            Ok(draft)
        });
    let author = User::factory().create().await?;

    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "Kept")])
        .await
        .assert_redirect();

    assert_eq!(Post::query().first_or_fail().await?.title, "Kept");

    Ok(())
}

#[laravel::test]
async fn post_actions_are_told_once_from_every_place_that_changes_a_post(app: Application) -> laravel::Result<()> {
    let told = Arc::new(Mutex::new(Vec::new()));
    let hooks = hooks().await?;
    record::<PostSaved>(&hooks, &told);
    record::<PostPublished>(&hooks, &told);
    record::<PostTrashed>(&hooks, &told);
    record::<PostRestored>(&hooks, &told);
    record::<PostDeleted>(&hooks, &told);
    let author = User::factory().create().await?;
    let post = Post::factory().for_(Post::author, &author).create().await?;
    let id = post.id;
    let take = || std::mem::take(&mut *told.lock().unwrap());
    assert_eq!(take(), [format!("post.saved:{id}")]);

    // Published from the admin...
    app.post(format!("/admin/posts/{id}/publication"))
        .acting_as(&author)
        .form([("publish_at", "")])
        .await
        .assert_redirect();
    assert_eq!(take(), [format!("post.saved:{id}"), format!("post.published:{id}")]);

    // Editing a published post publishes nothing again...
    app.put(format!("/admin/posts/{id}"))
        .acting_as(&author)
        .form([("title", "Edited")])
        .await
        .assert_redirect();
    assert_eq!(take(), [format!("post.saved:{id}")]);

    // Trashed, restored, deleted...
    let post = posts::trash(Post::find_or_fail(id).await?).await?;
    assert_eq!(take(), [format!("post.saved:{id}"), format!("post.trashed:{id}")]);
    let post = posts::restore(post).await?;
    assert_eq!(take(), [format!("post.saved:{id}"), format!("post.restored:{id}")]);
    post.delete().await?;
    assert_eq!(take(), [format!("post.deleted:{id}")]);

    // Scheduled, then published by the scheduler when its time comes...
    let scheduled = Post::factory().scheduled().create().await?;
    take();
    let mut due = Post::find_or_fail(scheduled.id).await?;
    laravel::model::update!(due {
        published_at: laravel::now() - 1.minute()
    })
    .await?;
    take();
    assert_eq!(publishing::publish_due().await?, 1);
    let scheduled = scheduled.id;
    assert_eq!(
        take(),
        [format!("post.saved:{scheduled}"), format!("post.published:{scheduled}")]
    );

    // A change that's rolled back is never told...
    let rolled_back: laravel::Result<()> = db::transaction(async |_| {
        Post::factory().create().await?;
        Err(laravel::Error::msg("rolled back"))
    })
    .await;
    assert!(rolled_back.is_err());
    assert!(take().is_empty());

    Ok(())
}

#[laravel::test]
async fn an_upload_is_told_with_its_address(_app: Application) -> laravel::Result<()> {
    let told = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&told);
    hooks()
        .await?
        .action::<MediaUploaded, _, _>("test", 10, move |file: MediaFile| {
            let seen = Arc::clone(&seen);
            async move {
                seen.lock().unwrap().push((file.filename, file.url));
                Ok(())
            }
        });

    let media = Media::factory()
        .state(|media, _| media.filename("photo.jpg").path("photo.jpg"))
        .create()
        .await?;

    let url = media.url().await?;
    assert_eq!(*told.lock().unwrap(), [("photo.jpg".to_owned(), url)]);

    Ok(())
}

/// Plugins get documents as `anvilpress_plugin_api::Document`; it must read and write every block exactly as the
/// core's own type does...
#[laravel::test]
async fn the_plugin_api_s_document_has_the_core_s_shape() -> laravel::Result<()> {
    let core = blocks::Document::parse(json!({ "version": 1, "blocks": [
        { "type": "paragraph", "data": { "text": "Some <strong>bold</strong> text." } },
        { "type": "heading", "data": { "level": 3, "text": "Title" } },
        { "type": "list", "data": { "ordered": true, "items": [{ "text": "one", "items": [{ "text": "nested" }] }, { "text": "two" }] } },
        { "type": "quote", "data": { "text": "Said", "citation": "Someone" } },
        { "type": "code", "data": { "code": "fn main() {}", "language": "rust" } },
        { "type": "separator", "data": {} },
        { "type": "image", "data": { "media_id": 4, "url": "/media/a.png", "alt": "A", "caption": "C", "width": 10, "height": 20 } },
        { "type": "image", "data": { "media_id": null, "url": "https://example.com/b.png", "alt": "", "caption": "" } },
        { "type": "classic", "data": { "markdown": "| a |\n| - |\n| 1 |" } },
        { "type": "plugin", "data": { "plugin": "toc", "name": "contents", "attrs": { "depth": 3, "title": "On this page" } } },
    ] }))
    .expect("a valid document");

    let api = app::support::hooks::catalog::document(&core)?;
    assert_eq!(serde_json::to_value(&api)?, serde_json::to_value(&core)?);
    assert_eq!(app::support::hooks::catalog::checked_document(&api).unwrap(), core);

    Ok(())
}
