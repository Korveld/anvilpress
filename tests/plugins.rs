use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use app::models::{Activity, Page, PluginData, Post, Status};
use app::support::blocks;
use app::support::hooks::Hooks;
use app::support::plugins::runtime::Limits;
use app::support::plugins::{InstalledPlugin, Plugins};
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::Map;

const FIXTURES: &str = "tests/fixtures/plugins";

/// Builds the fixture plugins once for the whole test binary and returns where their modules are...
fn modules() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();

    BUILT.get_or_init(|| {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURES).join("target");
        let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
            .args([
                "build",
                "--release",
                "--quiet",
                "--target",
                "wasm32-unknown-unknown",
                "--manifest-path",
            ])
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURES).join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&target)
            .env_remove("RUSTFLAGS")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the fixture plugins build");

        target.join("wasm32-unknown-unknown/release")
    })
}

/// A fresh plugins folder holding `plugins`: each a fixture's manifest (or `manifest` instead) and module...
fn folder() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "anvilpress-plugins-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn install(root: &Path, slug: &str, fixture: &str, manifest: Option<&str>) {
    let directory = root.join(slug);
    std::fs::create_dir_all(&directory).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURES).join(fixture);
    match manifest {
        Some(manifest) => std::fs::write(directory.join("plugin.toml"), manifest).unwrap(),
        None => {
            std::fs::copy(source.join("plugin.toml"), directory.join("plugin.toml")).unwrap();
        }
    }
    std::fs::copy(modules().join(format!("{fixture}.wasm")), directory.join("plugin.wasm")).unwrap();
    if let Ok(entries) = std::fs::read_dir(source.join("assets")) {
        std::fs::create_dir_all(directory.join("assets")).unwrap();
        for entry in entries.flatten() {
            std::fs::copy(entry.path(), directory.join("assets").join(entry.file_name())).unwrap();
        }
    }
}

/// Loads a fixture plugin into the application's own plugins, as if it had been installed when it started, and turns
/// it on...
async fn turned_on(fixture: &str, slug: &str) -> laravel::Result<Arc<InstalledPlugin>> {
    let root = folder();
    install(&root, slug, fixture, None);
    let plugin = InstalledPlugin::load(&root.join(slug), limits(5_000, 5)).expect("the fixture loads");
    let plugin = laravel::resolve::<Plugins>()
        .await?
        .add(plugin)
        .expect("the slug is free");
    plugin.enable(Map::new()).await?;

    Ok(plugin)
}

fn document(blocks: serde_json::Value) -> serde_json::Value {
    json!({ "version": 1, "blocks": blocks })
}

fn limits(timeout_ms: u64, max_failures: u32) -> Limits {
    Limits {
        timeout: Duration::from_millis(timeout_ms),
        memory_bytes: 16 * 1024 * 1024,
        max_failures,
    }
}

fn settings(value: serde_json::Value) -> Map<String, serde_json::Value> {
    value.as_object().cloned().unwrap_or_default()
}

#[laravel::test]
async fn a_plugin_takes_part_through_the_hooks_it_lists(app: Application) -> laravel::Result<()> {
    let http = client::fake().with("api.example.com/readers", json!({ "count": 42 }));
    let root = folder();
    install(&root, "hello", "hello", None);
    let plugins = Plugins::scan(&[root], limits(5_000, 5));
    assert!(plugins.broken().is_empty(), "{:?}", plugins.broken());
    let hello = plugins.get("hello").expect("hello is installed");
    assert!(!hello.is_enabled());

    hello.enable(settings(json!({ "greeting": "Hi" }))).await?;
    // Published as it's created: the plugin hears `post.published` and keeps the id in its storage...
    let post = Post::factory()
        .published()
        .state(|post, _| {
            post.title("Hello world")
                .slug("hello-world")
                .content(blocks::from_markdown("The text."))
        })
        .create()
        .await?;

    app.get("/blog/hello-world")
        .await
        .assert_ok()
        .assert_see_html("<p>The text.</p>\n<p class=\"hello\">Hi from a plugin</p>")
        .assert_see_html(r#"<p class="latest">Latest: Hello world; readers: 42</p>"#);
    http.assert_sent_count(1);
    let stored = PluginData::query().first_or_fail().await?;
    assert_eq!(
        (stored.plugin.as_str(), stored.key.as_str()),
        ("hello", "last_published")
    );
    assert_eq!(stored.value, json!(post.id));

    hello.update_settings(settings(json!({ "greeting": "Welcome" })));
    app::support::page_cache::flush().await?;
    app.get("/blog/hello-world")
        .await
        .assert_see_html(r#"<p class="hello">Welcome from a plugin</p>"#);

    // `post.saving` through the SDK: a refusal on a field, and a changed excerpt...
    let author = app::models::User::factory().create().await?;
    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "Forbidden")])
        .await
        .assert_invalid_messages(&[("title", "Hello doesn't allow that title.")]);
    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "Fine"), ("excerpt", "Short.")])
        .await
        .assert_redirect();
    let fine = Post::query().filter(Post::title.eq("Fine")).first_or_fail().await?;
    assert_eq!(fine.excerpt, "Short. (checked by Hello)");
    // ...which also cleared its storage for a new post...
    app.assert_database_count("plugin_data", 0).await;

    hello.disable().await?;
    assert!(!hello.is_enabled());
    app.get("/blog/hello-world")
        .await
        .assert_ok()
        .assert_dont_see("from a plugin")
        .assert_dont_see("Latest:");

    Ok(())
}

#[laravel::test]
async fn a_hostile_plugin_is_cut_off_and_the_site_carries_on(app: Application) -> laravel::Result<()> {
    let root = folder();
    install(&root, "hostile", "hostile", None);
    let plugins = Plugins::scan(&[root], limits(300, 1_000));
    let hostile = plugins.get("hostile").expect("hostile is installed");
    hostile.enable(Map::new()).await?;
    Post::factory()
        .published()
        .state(|post, _| {
            post.slug("hello")
                .excerpt("The summary.")
                .content(blocks::from_markdown("The text."))
        })
        .create()
        .await?;
    Page::factory()
        .state(|page, _| {
            page.slug("about")
                .status(Status::Published)
                .published_at(laravel::now() - 1.day())
                .content(blocks::from_markdown("About us."))
        })
        .create()
        .await?;

    // An endless loop, a panic, reading content and fetching without permission: the post is shown as it is...
    let started = Instant::now();
    app.get("/blog/hello")
        .await
        .assert_ok()
        .assert_see_html("<div class=\"content\"><p>The text.</p>\n</div>")
        .assert_dont_see("read it anyway")
        .assert_dont_see("leaked");
    assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
    assert!(hostile.last_error().is_some());

    // Running out of memory in `post.excerpt`...
    app.get("/").await.assert_ok().assert_see("The summary.");
    // Answering with something that isn't JSON, and with more than the host reads...
    app.get("/about")
        .await
        .assert_ok()
        .assert_see_html("<div class=\"content\"><p>About us.</p>\n</div>");
    // Writing to a storage it doesn't have: the post is saved as the editor sent it...
    let author = app::models::User::factory().create().await?;
    app.post("/admin/posts")
        .acting_as(&author)
        .form([("title", "Saved anyway")])
        .await
        .assert_redirect();
    assert_eq!(Post::query().filter(Post::title.eq("Saved anyway")).count().await?, 1);
    app.assert_database_count("plugin_data", 0).await;

    // Still turned on, and still cut off each time...
    assert!(hostile.is_enabled());
    app::support::page_cache::flush().await?;
    app.get("/blog/hello").await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_plugin_that_keeps_failing_is_turned_off(app: Application) -> laravel::Result<()> {
    let root = folder();
    install(&root, "hostile", "hostile", None);
    let plugins = Plugins::scan(&[root], limits(200, 3));
    let hostile = plugins.get("hostile").expect("hostile is installed");
    hostile.enable(Map::new()).await?;
    Post::factory()
        .published()
        .state(|post, _| post.slug("hello"))
        .create()
        .await?;

    app.get("/blog/hello").await.assert_ok();

    assert!(!hostile.is_enabled());
    let hooks = laravel::resolve::<Hooks>().await?;
    for hook in ["content.render", "post.after_content", "post.before_content", "head"] {
        assert!(!hooks.has(hook), "{hook} still has a handler");
    }
    let entry = Activity::query()
        .filter(Activity::action.eq("plugin.failed"))
        .first_or_fail()
        .await?;
    assert_eq!(entry.details["plugin"], "hostile");
    assert_eq!(entry.details["failures"], 3);
    assert_eq!(entry.user_id, None);

    let admin = app::models::User::factory()
        .state(|user, _| user.role(app::models::Role::Admin))
        .create()
        .await?;
    app.get("/admin/activity?area=site")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Turned off a plugin that kept failing")
        .assert_see("Plugin: Hostile (hostile)")
        .assert_see("Failed calls in a row: 3");

    Ok(())
}

#[laravel::test]
async fn plugins_that_cant_be_loaded_are_reported() {
    let root = folder();
    install(&root, "hello", "hello", None);
    install(&root, "Bad_Slug", "hello", None);
    install(
        &root,
        "wrong-api",
        "hello",
        Some("name = \"Old\"\nversion = \"1\"\napi = 2\n"),
    );
    install(
        &root,
        "missing-export",
        "hello",
        Some("name = \"Missing\"\nversion = \"1\"\napi = 1\n[[hook]]\nname = \"head\"\n"),
    );
    install(&root, "not-wasm", "hello", None);
    std::fs::write(root.join("not-wasm/plugin.wasm"), "<html>not a module</html>").unwrap();
    install(&root, "no-module", "hello", None);
    std::fs::remove_file(root.join("no-module/plugin.wasm")).unwrap();
    install(&root, "no-manifest", "hello", None);
    std::fs::remove_file(root.join("no-manifest/plugin.toml")).unwrap();
    std::fs::create_dir_all(root.join(".hidden")).unwrap();

    let plugins = Plugins::scan(std::slice::from_ref(&root), limits(1_000, 5));

    let installed: Vec<String> = plugins.installed().iter().map(|plugin| plugin.slug.clone()).collect();
    assert_eq!(installed, ["hello"]);
    let mut broken: Vec<(String, String)> = plugins
        .broken()
        .iter()
        .map(|broken| {
            let folder = Path::new(&broken.folder)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            (folder, broken.error.clone())
        })
        .collect();
    broken.sort();
    let expected = [
        ("Bad_Slug", "isn't a plugin's folder name"),
        ("missing-export", "handles head but exports no function head"),
        ("no-manifest", "there is no plugin.toml"),
        ("no-module", "there is no plugin.wasm"),
        ("not-wasm", "plugin.wasm can't be loaded"),
        ("wrong-api", "version 2 of the plugin API"),
    ];
    assert_eq!(broken.len(), expected.len(), "{broken:?}");
    for ((folder, error), (expected_folder, expected_error)) in broken.iter().zip(expected) {
        assert_eq!(folder, expected_folder);
        assert!(error.contains(expected_error), "{folder}: {error}");
    }

    // The same slug in a later folder is reported, not loaded twice...
    let later = folder();
    install(&later, "hello", "hello", None);
    let plugins = Plugins::scan(&[root, later], limits(1_000, 5));
    assert_eq!(plugins.installed().len(), 1);
    assert!(
        plugins
            .broken()
            .iter()
            .any(|broken| broken.error.contains("already installed as hello"))
    );
}

#[laravel::test]
async fn each_hostile_call_fails_for_its_own_reason(_app: Application) -> laravel::Result<()> {
    let root = folder();
    install(&root, "hostile", "hostile", None);
    // Room for an answer larger than the host reads back...
    let roomy = Limits {
        memory_bytes: 64 * 1024 * 1024,
        ..limits(300, 1_000)
    };
    let plugins = Plugins::scan(&[root], roomy);
    let hostile = plugins.get("hostile").expect("hostile is installed");
    let input = json!({ "value": "", "context": {} });

    let started = Instant::now();
    let error = hostile.call("content_render", &input).await.unwrap_err();
    assert!(error.contains("timeout"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());

    for (export, expected) in [
        ("post_excerpt", "oom"),
        ("post_after_content", "unreachable"),
        ("post_before_content", "may not read content"),
        ("head", "aren't allowed"),
        ("page_after_content", "more than the host reads"),
        ("post_saving", "has no storage"),
    ] {
        let error = hostile.call(export, &input).await.unwrap_err();
        assert!(error.contains(expected), "{export}: {error}");
    }

    // Not JSON is an answer; the hook refuses it, not the call...
    assert_eq!(hostile.call("page_before_content", &input).await.unwrap(), b"not json");

    // After all that, a fresh instance still answers...
    let error = hostile.call("post_after_content", &input).await.unwrap_err();
    assert!(error.contains("unreachable"), "{error}");

    Ok(())
}

#[laravel::test]
async fn plugin_blocks_render_on_the_site_the_feed_and_the_preview(app: Application) -> laravel::Result<()> {
    turned_on("hello", "hello").await?;
    let mut settings = app::models::SiteSettings::load().await?;
    settings.feed_full_text = true;
    settings.save().await?;
    let author = app::models::User::factory().create().await?;
    let content = document(json!([
        { "type": "heading", "data": { "level": 2, "text": "One" } },
        { "type": "plugin", "data": { "plugin": "hello", "name": "greeting", "attrs": { "name": "Ann <b>B</b>", "times": 2 } } },
        { "type": "plugin", "data": { "plugin": "hello", "name": "greeting", "attrs": {} } },
        { "type": "heading", "data": { "level": 3, "text": "Two" } },
        { "type": "plugin", "data": { "plugin": "hello", "name": "headings" } },
    ]));

    app.post("/admin/posts")
        .acting_as(&author)
        .json(json!({ "title": "Blocks", "content": content }))
        .await
        .assert_redirect();
    let post = Post::query().first_or_fail().await?;
    app::actions::posts::publish(post, None).await?;

    // The plugin's HTML, cleaned: no script, no handler; defaults fill missing attributes; the whole document reaches
    // the plugin...
    let page = app.get("/blog/blocks").await;
    page.assert_ok()
        .assert_see_html(r#"<div class="greeting">Hello, Ann <b>B</b>! Hello, Ann <b>B</b>!</div>"#)
        .assert_see_html(r#"<div class="greeting">Hello, you!</div>"#)
        .assert_see_html(r#"<p class="headings">2 headings</p>"#)
        .assert_dont_see("alert(1)")
        .assert_dont_see("steal()");
    app.get("/feed")
        .await
        .assert_see_html("&lt;p class=&quot;headings&quot;&gt;2 headings&lt;/p&gt;");
    app.post("/admin/previews")
        .acting_as(&author)
        .json(json!({ "content": document(json!([{ "type": "plugin", "data": { "plugin": "hello", "name": "greeting", "attrs": { "name": "Bo" } } }])) }))
        .await
        .assert_ok()
        .assert_see_html(r#"<div class=\"greeting\">Hello, Bo!</div>"#);

    Ok(())
}

#[laravel::test]
async fn plugin_block_attributes_are_checked_against_their_fields(app: Application) -> laravel::Result<()> {
    turned_on("hello", "hello").await?;
    let author = app::models::User::factory().create().await?;
    let save = |attrs: serde_json::Value| {
        json!({ "title": "Checked", "content": document(json!([
            { "type": "plugin", "data": { "plugin": "hello", "name": "greeting", "attrs": attrs } },
        ])) })
    };

    for (attrs, message) in [
        (json!({ "times": 9 }), "Block 1: Times must be at most 3."),
        (
            json!({ "times": "two" }),
            "Block 1: Times has a value of the wrong kind.",
        ),
        (
            json!({ "name": "x".repeat(41) }),
            "Block 1: Name must be at most 40 characters.",
        ),
    ] {
        app.post("/admin/posts")
            .acting_as(&author)
            .json(save(attrs))
            .await
            .assert_status(422)
            .assert_json_path("errors.content.0", message);
    }
    app.post("/admin/posts")
        .acting_as(&author)
        .json(json!({ "title": "Unknown", "content": document(json!([
            { "type": "plugin", "data": { "plugin": "hello", "name": "fireworks" } },
        ])) }))
        .await
        .assert_status(422)
        .assert_json_path("errors.content.0", "Block 1: Hello has no block called fireworks.");
    app.assert_database_count("posts", 0).await;

    // Unknown attributes go, missing ones take their defaults...
    app.post("/admin/posts")
        .acting_as(&author)
        .json(save(json!({ "times": 2, "color": "red" })))
        .await
        .assert_redirect();
    let post = Post::query().first_or_fail().await?;
    assert_eq!(
        serde_json::to_value(&post.content)?["blocks"][0]["data"]["attrs"],
        json!({ "name": "you", "times": 2 })
    );

    Ok(())
}

#[laravel::test]
async fn a_block_whose_plugin_is_off_shows_nothing_and_is_kept(app: Application) -> laravel::Result<()> {
    let hello = turned_on("hello", "hello").await?;
    let author = app::models::User::factory().create().await?;
    let block = json!({ "type": "plugin", "data": { "plugin": "hello", "name": "greeting", "attrs": { "name": "Kept", "anything": [1, 2] } } });
    let gone = json!({ "type": "plugin", "data": { "plugin": "uninstalled", "name": "widget", "attrs": { "x": 1 } } });
    hello.disable().await?;

    app.post("/admin/posts")
        .acting_as(&author)
        .json(json!({ "title": "Off", "content": document(json!([
            block.clone(),
            { "type": "paragraph", "data": { "text": "Text." } },
            gone.clone(),
        ])) }))
        .await
        .assert_redirect();
    let post = Post::query().first_or_fail().await?;
    let saved = serde_json::to_value(&post.content)?;
    assert_eq!(saved["blocks"][0], block);
    assert_eq!(saved["blocks"][2], gone);
    app::actions::posts::publish(post, None).await?;

    app.get("/blog/off")
        .await
        .assert_ok()
        .assert_see_html("<div class=\"content\"><p>Text.</p>\n</div>")
        .assert_dont_see("greeting")
        .assert_dont_see("hello.css");

    hello.enable(Map::new()).await?;
    app.get("/blog/off")
        .await
        .assert_see_html(r#"<div class="greeting">Hello, Kept!</div>"#);

    Ok(())
}

#[laravel::test]
async fn shortcodes_render_only_in_classic_blocks(app: Application) -> laravel::Result<()> {
    turned_on("hello", "hello").await?;
    let markdown: &'static str = "Start [greet name=\"Ann\"] and [greet].\n\n\
                    [note kind=tip]Some **bold** [greet] text[/note]\n\n\
                    `[greet]` in code, [[greet]] escaped, [unknown] left, [greet](https://example.com) a link.\n\n\
                    [boom name=x] fails.\n\n\
                    ```\n[greet]\n```";
    Post::factory()
        .published()
        .state(move |post, _| {
            post.slug("shortcodes").content(
                app::support::blocks::Document::parse(document(json!([
                    { "type": "classic", "data": { "markdown": markdown } },
                    { "type": "paragraph", "data": { "text": "[greet] in a paragraph" } },
                ])))
                .unwrap(),
            )
        })
        .create()
        .await?;

    app.get("/blog/shortcodes")
        .await
        .assert_ok()
        .assert_see_html(r#"<p>Start <span class="greet">Hi, Ann</span> and <span class="greet">Hi, there</span>.</p>"#)
        // Alone in its paragraph, the note takes the paragraph's place; its content is handed over as written...
        .assert_see_html(r#"<aside class="note" data-kind="tip">Some **bold** [greet] text</aside>"#)
        .assert_dont_see_html("<p><aside")
        .assert_see_html(
            "<code>[greet]</code> in code, [greet] escaped, [unknown] left, <a href=\"https://example.com\"",
        )
        .assert_see_html("[boom name=x] fails.")
        .assert_see_html("<code>[greet]\n</code>")
        .assert_see_html("<p>[greet] in a paragraph</p>");

    Ok(())
}

#[laravel::test]
async fn shortcodes_of_a_plugin_that_is_off_stay_text(app: Application) -> laravel::Result<()> {
    let hello = turned_on("hello", "hello").await?;
    hello.disable().await?;
    Post::factory()
        .published()
        .state(|post, _| {
            post.slug("off").content(
                app::support::blocks::Document::parse(document(json!([
                    { "type": "classic", "data": { "markdown": "Say [greet name=Ann]." } },
                ])))
                .unwrap(),
            )
        })
        .create()
        .await?;

    app.get("/blog/off")
        .await
        .assert_see_html("<p>Say [greet name=Ann].</p>");

    Ok(())
}

#[laravel::test]
async fn pages_link_the_assets_of_the_plugins_they_show(app: Application) -> laravel::Result<()> {
    let hello = turned_on("hello", "hello").await?;
    Post::factory()
        .published()
        .state(|post, _| {
            post.slug("with").content(
                app::support::blocks::Document::parse(document(json!([
                    { "type": "plugin", "data": { "plugin": "hello", "name": "headings" } },
                ])))
                .unwrap(),
            )
        })
        .create()
        .await?;

    let page = app.get("/blog/with").await;
    page.assert_ok()
        .assert_see_html(r#"<link rel="stylesheet" href="http://localhost/plugins/hello/hello.css?v="#)
        .assert_see_html(r#"<script src="http://localhost/plugins/hello/hello.js?v="#);
    // A list shows no post's content, so nothing of the plugin...
    app.get("/").await.assert_ok().assert_dont_see("plugins/hello/");

    app.get("/plugins/hello/hello.css")
        .await
        .assert_ok()
        .assert_see(".greeting { font-weight: bold; }");
    for missing in [
        "/plugins/hello/plugin.toml",
        "/plugins/hello/../plugin.toml",
        "/plugins/hello/missing.css",
        "/plugins/nobody/hello.css",
    ] {
        app.get(missing).await.assert_status(404);
    }
    hello.disable().await?;
    app.get("/plugins/hello/hello.css").await.assert_status(404);

    Ok(())
}

#[laravel::test]
async fn two_plugins_cant_handle_the_same_shortcode(_app: Application) -> laravel::Result<()> {
    turned_on("hello", "hello").await?;
    let root = folder();
    install(&root, "hello-again", "hello", None);
    let installed = laravel::resolve::<Plugins>().await?;
    let again = installed
        .add(InstalledPlugin::load(&root.join("hello-again"), limits(5_000, 5)).unwrap())
        .unwrap();
    let permissions = again.manifest.permissions.list();

    let refused = app::actions::plugins::enable(&again, &permissions, &installed).await?;
    assert_eq!(
        refused.unwrap_err(),
        "Hello can't be turned on while Hello handles the shortcode [greet]."
    );
    assert!(!again.is_enabled());

    Ok(())
}
