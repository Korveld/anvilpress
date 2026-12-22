//! The example plugins (`examples/plugins/`), built and installed as their README says: a copy of the manifest, the
//! module and the folders beside them, without a change to the core.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use app::models::{Post, PostMeta, SiteSettings, User};
use app::support::blocks::Document;
use app::support::hooks::catalog::Kind;
use app::support::plugins::runtime::Limits;
use app::support::plugins::{InstalledPlugin, Plugins, widgets};
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Map, Value};

const EXAMPLES: &str = "examples/plugins";

/// Builds the examples once for the whole test binary and returns where their modules are...
fn modules() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();

    BUILT.get_or_init(|| {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join(EXAMPLES);
        let target = examples.join("target");
        let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
            .args(["build", "--release", "--quiet", "--target", "wasm32-unknown-unknown"])
            .arg("--manifest-path")
            .arg(examples.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&target)
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the example plugins build");

        target.join("wasm32-unknown-unknown/release")
    })
}

/// Installs an example into a folder of its own and turns it on, under the limits a site has by default...
async fn turned_on(slug: &str) -> laravel::Result<Arc<InstalledPlugin>> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "anvilpress-examples-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&root);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(EXAMPLES).join(slug);
    let installed = root.join(slug);
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::copy(source.join("plugin.toml"), installed.join("plugin.toml")).unwrap();
    std::fs::copy(
        modules().join(format!("{}.wasm", slug.replace('-', "_"))),
        installed.join("plugin.wasm"),
    )
    .unwrap();
    for folder in ["assets", "admin"] {
        let Ok(files) = std::fs::read_dir(source.join(folder)) else {
            continue;
        };
        std::fs::create_dir_all(installed.join(folder)).unwrap();
        for file in files.flatten() {
            std::fs::copy(file.path(), installed.join(folder).join(file.file_name())).unwrap();
        }
    }

    let limits = Limits {
        // A second by default; more here, for a busy machine running tests in parallel...
        timeout: Duration::from_secs(5),
        memory_bytes: 32 * 1024 * 1024,
        max_failures: 5,
    };
    let plugin = InstalledPlugin::load(&installed, limits).expect("the example loads");
    let plugin = laravel::resolve::<Plugins>()
        .await?
        .add(plugin)
        .expect("the slug is free");
    plugin.enable(Map::new()).await?;

    Ok(plugin)
}

fn document(blocks: Value) -> Document {
    Document::parse(json!({ "version": 1, "blocks": blocks })).unwrap()
}

fn paragraph(words: usize) -> Value {
    json!({ "type": "paragraph", "data": { "text": "word ".repeat(words).trim_end() } })
}

async fn published(slug: &str, at: &str, content: Document) -> laravel::Result<Post> {
    let at: Timestamp = at.parse().unwrap();
    let slug = slug.to_owned();

    Post::factory()
        .published()
        .state(move |post, _| {
            post.title(slug.clone())
                .slug(slug.clone())
                .published_at(at)
                .content(content.clone())
        })
        .create()
        .await
}

#[laravel::test]
async fn reading_time_is_on_posts_and_in_their_list(app: Application) -> laravel::Result<()> {
    let plugin = turned_on("reading-time").await?;
    let editor = User::factory().editor().create().await?;
    let post = published("long", "2026-03-01T10:00:00Z", document(json!([paragraph(900)]))).await?;
    let quiet = published("quiet", "2026-03-02T10:00:00Z", document(json!([paragraph(10)]))).await?;
    Post::factory()
        .state(|post, _| post.title("A draft").content(document(json!([paragraph(2_000)]))))
        .create()
        .await?;

    app.get("/blog/long")
        .await
        .assert_ok()
        .assert_see_html(r#"<div class="content"><p class="reading-time">5 min read</p>"#)
        .assert_see_html("/plugins/reading-time/reading-time.css");
    app.get("/blog/quiet").await.assert_see("1 min read");

    // The author hides it in the post's panel...
    app.put(format!("/admin/posts/{}", quiet.id))
        .acting_as(&editor)
        .json(json!({
            "title": "Quiet", "slug": "quiet", "content": quiet.content, "excerpt": quiet.excerpt,
            "meta": { "reading-time": { "hidden": true } },
        }))
        .await
        .assert_redirect();
    assert_eq!(PostMeta::query().first_or_fail().await?.value, json!(true));
    app.get("/blog/quiet").await.assert_ok().assert_dont_see("min read");

    // The setting changes what the site and the list show, where drafts have their time too...
    plugin.update_settings(json!({ "words_per_minute": 300 }).as_object().cloned().unwrap());
    app::support::page_cache::flush().await?;
    app.get("/blog/long").await.assert_see("3 min read");
    let list = app.get("/admin/posts").acting_as(&editor).await;
    list.assert_ok()
        .assert_see("Reading time")
        .assert_see("3 min")
        .assert_see("Hidden")
        .assert_see("7 min");
    // ...however long the list: the rows come twenty at a time.
    let ids = Post::factory()
        .count(45)
        .state(|post, _| post.content(document(json!([paragraph(900)]))))
        .create()
        .await?
        .into_iter()
        .map(|post| post.id)
        .collect::<Vec<_>>();
    let columns = serde_json::to_value(widgets::columns(&editor, Kind::Post, &ids).await?)?;
    let cells = columns[0]["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 45);
    assert!(cells.iter().all(|cell| cell.to_string().contains("3 min")), "{columns}");
    assert!(plugin.last_error().is_none(), "{:?}", plugin.last_error());

    plugin.disable().await?;
    app.get(format!("/blog/{}", post.slug))
        .await
        .assert_ok()
        .assert_dont_see("min read");

    Ok(())
}

#[laravel::test]
async fn a_table_of_contents_links_to_every_heading(app: Application) -> laravel::Result<()> {
    let plugin = turned_on("table-of-contents").await?;
    let heading = |level: u8, text: &str| json!({ "type": "heading", "data": { "level": level, "text": text } });
    let blocks = json!([
        { "type": "plugin", "data": { "plugin": "table-of-contents", "name": "contents", "attrs": {} } },
        heading(2, "Setup"),
        heading(3, "On a <em>Mac</em> &amp; more"),
        heading(4, "Too deep"),
        heading(2, "Setup"),
        { "type": "classic", "data": { "markdown":
            "## Из Markdown\n\n### Using `<b>`\n\n[toc title='In \"short\"' depth=2]\n\nNot in code: `[toc]`"
        } },
    ]);
    published("guide", "2026-03-01T10:00:00Z", document(blocks.clone())).await?;

    let page = app.get("/blog/guide").await;
    page.assert_ok()
        .assert_see_html(concat!(
            r#"<nav class="toc" aria-label="Contents"><p class="toc-title">Contents</p><ul>"#,
            r##"<li><a href="#h-setup" rel="noopener noreferrer">Setup</a>"##,
            r##"<ul><li><a href="#h-on-a-mac-more" rel="noopener noreferrer">On a Mac &amp; more</a></li></ul></li>"##,
            r##"<li><a href="#h-setup-2" rel="noopener noreferrer">Setup</a></li>"##,
            r##"<li><a href="#h-из-markdown" rel="noopener noreferrer">Из Markdown</a>"##,
            r##"<ul><li><a href="#h-using-b" rel="noopener noreferrer">Using &lt;b&gt;</a></li></ul></li></ul></nav>"##,
        ))
        .assert_see_html(r#"<nav class="toc" aria-label="In &quot;short&quot;">"#)
        .assert_see_html("<code>[toc]</code>")
        .assert_see_html("/plugins/table-of-contents/table-of-contents.css");
    // Every link leads to one heading...
    let html = page.text();
    for id in ["h-setup", "h-on-a-mac-more", "h-setup-2", "h-из-markdown", "h-using-b"] {
        assert_eq!(html.matches(&format!(r#" id="{id}""#)).count(), 1, "{id}");
    }
    assert_eq!(html.matches("#h-using-b").count(), 1, "[toc depth=2] leaves it out");

    // A feed has no page to jump around, and the editor shows the block without the post...
    let mut settings = SiteSettings::load().await?;
    settings.feed_full_text = true;
    settings.save().await?;
    app.get("/feed").await.assert_ok().assert_dont_see("toc-title");
    let author = User::factory().create().await?;
    let preview = async |blocks: Value| {
        app.post("/admin/previews")
            .acting_as(&author)
            .json(json!({ "content": { "version": 1, "blocks": blocks } }))
            .await
            .json()["html"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert!(preview(json!([blocks[0]])).await.contains("will be listed here"));
    assert!(preview(blocks).await.contains(r##"href="#h-setup-2""##));
    assert!(plugin.last_error().is_none(), "{:?}", plugin.last_error());

    Ok(())
}

#[laravel::test]
async fn content_stats_count_posts_by_month(app: Application) -> laravel::Result<()> {
    // Published before the plugin was there...
    let old = published("old", "2025-11-05T10:00:00Z", document(json!([paragraph(40)]))).await?;
    let plugin = turned_on("content-stats").await?;
    let editor = User::factory().editor().create().await?;
    let author = User::factory().create().await?;
    let months = "/admin/p/content-stats/months";
    app.get(months)
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_see("No published posts counted yet.");
    app.get(months).acting_as(&author).await.assert_forbidden();

    // ...these are counted as they're saved, drafts left out.
    let first = published("first", "2026-02-10T10:00:00Z", document(json!([paragraph(100)]))).await?;
    published("second", "2026-02-20T10:00:00Z", document(json!([paragraph(51)]))).await?;
    Post::factory().create().await?;
    app.get(months)
        .acting_as(&editor)
        .await
        .assert_see("2026-02")
        .assert_see("151")
        .assert_see("75")
        .assert_dont_see("2025-11");

    // The button counts everything the site shows, a hundred posts at a time...
    let count = async |batch: u32| {
        app.post(format!("{months}/count"))
            .acting_as(&editor)
            .form([("count[batch]", batch.to_string())])
            .await
    };
    count(1)
        .await
        .assert_redirect()
        .assert_session_has("status", "Counted all posts: 3.");
    app.get(months)
        .acting_as(&editor)
        .await
        .assert_see("2025-11")
        .assert_see("Count all posts");

    // A goal, checked by the manifest and by the plugin...
    let set_goal = async |goal: &str| {
        app.post(format!("{months}/set_goal"))
            .acting_as(&editor)
            .form([("set_goal[goal]", goal)])
            .await
    };
    set_goal("2.5")
        .await
        .assert_invalid_messages(&[("set_goal.goal", "The goal is a whole number.")]);
    set_goal("2").await.assert_redirect();
    app.get(months)
        .acting_as(&editor)
        .await
        .assert_see("Met")
        .assert_see("1 short");

    // The chart's page asks for a year, the latest by default...
    let year = async |data: Value| {
        app.post("/admin/p/content-stats/chart/year")
            .acting_as(&editor)
            .json(json!({ "year": data }))
            .await
            .json()["data"]
            .clone()
    };
    let latest = year(json!({})).await;
    assert_eq!(latest["years"], json!([2026, 2025]));
    assert_eq!((&latest["year"], &latest["goal"]), (&json!(2026), &json!(2)));
    assert_eq!(latest["months"].as_array().unwrap().len(), 12);
    assert_eq!(latest["months"][1], json!({ "posts": 2, "words": 151 }));
    assert_eq!(
        year(json!({ "year": 2025 })).await["months"][10],
        json!({ "posts": 1, "words": 40 })
    );
    app.get("/admin/p/content-stats/chart")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_see_html("/plugin-ui/content-stats/chart.html");
    app.get("/plugin-ui/content-stats/chart.js").await.assert_ok();

    // A post that moves to another year, and one that's deleted, move the numbers...
    let mut old = Post::find_or_fail(old.id).await?;
    let moved: Timestamp = "2026-02-28T10:00:00Z".parse().unwrap();
    update!(old {
        published_at: Some(moved)
    })
    .await?;
    Post::find_or_fail(first.id).await?.delete().await?;
    let latest = year(json!({})).await;
    assert_eq!(latest["years"], json!([2026]));
    assert_eq!(latest["months"][1], json!({ "posts": 2, "words": 91 }));

    // Counting again drops what's gone, and goes on past the first hundred...
    let gone = Post::factory().published().count(110).create().await?;
    count(1)
        .await
        .assert_redirect_contains("/admin/p/content-stats/months?batch=2");
    app.get(format!("{months}?batch=2"))
        .acting_as(&editor)
        .await
        .assert_see("Count the next posts");
    count(2)
        .await
        .assert_redirect()
        .assert_session_has("status", "Counted all posts: 112.");
    Post::query()
        .filter(Post::id.is_in(gone.iter().map(|post| post.id).collect::<Vec<_>>()))
        .delete()
        .await?;
    count(1).await.assert_redirect();
    let latest = year(json!({ "year": 2026 })).await;
    assert_eq!(latest["months"][1], json!({ "posts": 2, "words": 91 }));

    // The card knows what month it is on the site's clock...
    let now = laravel::now().timestamp();
    Post::factory()
        .published()
        .state(move |post, _| post.published_at(now))
        .create()
        .await?;

    app.get("/admin")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_see("Content stats")
        .assert_see("Posts this month")
        .assert_see("The goal is 2");
    set_goal("").await.assert_redirect();
    app.get("/admin")
        .acting_as(&editor)
        .await
        .assert_dont_see("The goal is");
    assert!(plugin.last_error().is_none(), "{:?}", plugin.last_error());

    Ok(())
}

/// Plugins copy the bridge's client; the example's copy is the one the package has...
#[test]
fn the_example_uses_the_current_bridge() {
    assert_eq!(
        std::fs::read_to_string("packages/plugin-ui/anvilpress-ui.js").unwrap(),
        std::fs::read_to_string("examples/plugins/content-stats/admin/anvilpress-ui.js").unwrap(),
        "copy packages/plugin-ui/anvilpress-ui.js to the example"
    );
}

/// A month is the site's: the first minutes of March in Kyiv are still February in UTC...
#[laravel::test]
async fn content_stats_count_in_the_sites_time_zone(app: Application) -> laravel::Result<()> {
    let mut site = SiteSettings::load().await?;
    site.timezone = "Europe/Kyiv".to_owned();
    site.save().await?;
    let plugin = turned_on("content-stats").await?;
    let editor = User::factory().editor().create().await?;
    published("late", "2026-02-28T23:30:00Z", document(json!([paragraph(5)]))).await?;

    let months = "/admin/p/content-stats/months";
    app.post(format!("{months}/count"))
        .acting_as(&editor)
        .form([("count[batch]", "1")])
        .await
        .assert_redirect();
    app.get(months)
        .acting_as(&editor)
        .await
        .assert_see("2026-03")
        .assert_dont_see("2026-02");
    assert!(plugin.last_error().is_none(), "{:?}", plugin.last_error());

    Ok(())
}
