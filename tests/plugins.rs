use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use app::models::{Activity, ApiToken, Page, PluginData, Post, PostMeta, Status, TokenAccess, User};
use app::support::blocks;
use app::support::hooks::Hooks;
use app::support::hooks::catalog::PostSaved;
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
    for folder in ["assets", "admin"] {
        copy_folder(&source.join(folder), &directory.join(folder));
    }
}

fn copy_folder(from: &Path, to: &Path) {
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    std::fs::create_dir_all(to).unwrap();
    for entry in entries.flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Loads a fixture plugin into the application's own plugins, as if it had been installed when it started, and turns
/// it on...
async fn turned_on(fixture: &str, slug: &str) -> laravel::Result<Arc<InstalledPlugin>> {
    turned_on_within(fixture, slug, limits(5_000, 5)).await
}

async fn turned_on_within(fixture: &str, slug: &str, limits: Limits) -> laravel::Result<Arc<InstalledPlugin>> {
    let root = folder();
    install(&root, slug, fixture, None);
    let plugin = InstalledPlugin::load(&root.join(slug), limits).expect("the fixture loads");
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
        ("list_content", "may not read content"),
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

/// Four calls that never return take every instance; the fifth waits for one, and its wait is part of its time...
#[laravel::test]
async fn waiting_for_a_free_instance_is_part_of_the_time_limit(_app: Application) -> laravel::Result<()> {
    let root = folder();
    install(&root, "hostile", "hostile", None);
    let plugins = Plugins::scan(&[root], limits(1_000, 1_000));
    let hostile = plugins.get("hostile").expect("hostile is installed");
    let input = json!({ "value": "", "context": {} });
    let endless = || hostile.call("content_render", &input);
    // An instance is made ready when it's first needed, which isn't the plugin's time: have all four...
    let _ = tokio::join!(endless(), endless(), endless(), endless());
    let late = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let started = Instant::now();
        let result = endless().await;

        (result, started.elapsed())
    };

    let (first, second, third, fourth, (fifth, took)) = tokio::join!(endless(), endless(), endless(), endless(), late);

    for result in [first, second, third, fourth, fifth] {
        assert!(result.is_err());
    }
    // Nearly two limits if the call got a whole one after the wait...
    assert!(took < Duration::from_millis(1_400), "{took:?}");

    Ok(())
}

/// Two calls that never return, the second half a limit behind: the first running out of time isn't its end...
#[laravel::test]
async fn a_call_out_of_time_leaves_the_others_running(_app: Application) -> laravel::Result<()> {
    let root = folder();
    install(&root, "hostile", "hostile", None);
    let plugins = Plugins::scan(&[root], limits(1_000, 1_000));
    let hostile = plugins.get("hostile").expect("hostile is installed");
    let input = json!({ "value": "", "context": {} });
    let later = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let started = Instant::now();
        let result = hostile.call("content_render", &input).await;

        (result, started.elapsed())
    };

    let (first, (second, took)) = tokio::join!(hostile.call("content_render", &input), later);

    assert_eq!(first.unwrap_err(), "timeout");
    assert_eq!(second.unwrap_err(), "timeout");
    assert!(took > Duration::from_millis(900), "{took:?}");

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
    // Opened by itself, a page among them runs nothing as the site...
    app.get("/plugins/hello/hello.js").await.assert_ok().assert_header(
        "content-security-policy",
        "sandbox; default-src 'none'; style-src 'unsafe-inline'",
    );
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

    // Its scripts run as the site's own, and an admin is told so before turning it on...
    app.get("/admin/plugins")
        .acting_as(&User::factory().admin().create().await?)
        .await
        .assert_ok()
        .assert_see_text("Run its scripts on the site's pages")
        .assert_see_text("Its scripts on the site aren't in a sandbox.")
        .assert_see_html(r#"name="permissions[]" value="site:scripts""#);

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

async fn page_actions_logged() -> laravel::Result<u64> {
    Activity::query()
        .filter(Activity::action.eq("plugin.action"))
        .count()
        .await
}

#[laravel::test]
async fn plugins_pages_are_in_the_menu_for_those_who_may_open_them(app: Application) -> laravel::Result<()> {
    let hello = turned_on("hello", "hello").await?;
    let author = User::factory().create().await?;
    let editor = User::factory().editor().create().await?;
    let admin = User::factory().admin().create().await?;

    for (user, pages) in [
        (&author, vec!["notes", "checks"]),
        (&editor, vec!["notes", "look", "checks"]),
        (&admin, vec!["notes", "look", "checks", "limits"]),
    ] {
        let dashboard = app.get("/admin").acting_as(user).await;
        for page in ["notes", "look", "checks", "limits"] {
            let link = format!(r#"/admin/p/hello/{page}""#);
            let allowed = pages.contains(&page);
            assert_eq!(dashboard.text().contains(&link), allowed, "{:?} {page}", user.role);

            let response = app.get(format!("/admin/p/hello/{page}")).acting_as(user).await;
            if allowed {
                response.assert_ok().assert_view_is("admin.plugins.page");
            } else {
                response.assert_forbidden();
            }
        }
    }

    // Each in its place: after Menus, after Settings, then "Tools" and the plugin's own group...
    app.get("/admin/p/hello/look")
        .acting_as(&admin)
        .await
        .assert_see_in_order(&[
            "Menus",
            "Greeting look",
            "Plugins",
            "Settings",
            "Greeting limits",
            "Styleguide",
            "Tools",
            "Greeting checks",
            "Hello",
            "Notes",
        ])
        .assert_see(&format!("{} opened look as Admin", admin.name));

    app.get("/admin/p/hello/missing")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.post("/admin/p/hello/notes/missing")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.post("/admin/p/hello/limits/missing")
        .acting_as(&author)
        .await
        .assert_forbidden();

    hello.disable().await?;
    app.get("/admin/p/hello/notes")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.post("/admin/p/hello/notes/add")
        .acting_as(&admin)
        .form([("add[text]", "Too late")])
        .await
        .assert_not_found();
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_dont_see_html("/admin/p/hello");

    Ok(())
}

#[laravel::test]
async fn a_plugins_page_shows_its_components_and_carries_out_its_actions(app: Application) -> laravel::Result<()> {
    let hello = turned_on("hello", "hello").await?;
    let author = User::factory().create().await?;
    const NOTES: &str = "/admin/p/hello/notes";

    app.get(NOTES)
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_see(&format!("Notes for {}", author.name))
        .assert_see("Everyone who writes here sees them.")
        .assert_see("Of every kind")
        .assert_see("No notes yet.")
        .assert_see("New note")
        .assert_see_html(r#"name="add[text]""#)
        .assert_see_html(r#"<option value="idea" selected>Idea</option>"#)
        .assert_see_html(r#"value="3""#)
        .assert_see_html(r#"<input type="hidden" name="add[source]" value="form &amp; page">"#)
        .assert_dont_see("Source")
        .assert_see_html(r#"/admin/posts?status=draft""#);

    // The form is checked against the manifest before the plugin sees it...
    app.post("/admin/p/hello/notes/add")
        .acting_as(&author)
        .form([("add[text]", ""), ("add[kind]", "secret"), ("add[stars]", "9")])
        .await
        .assert_redirect()
        .assert_invalid_messages(&[
            ("add.text", "Text is required."),
            ("add.kind", "Choose one of the options for Kind."),
            ("add.stars", "Stars must be at most 5."),
        ]);
    // ...and the plugin may refuse a field itself...
    app.post("/admin/p/hello/notes/add")
        .acting_as(&author)
        .form([("add[text]", "Forbidden"), ("add[kind]", "task")])
        .await
        .assert_invalid_messages(&[("add.text", "Hello doesn't allow that note.")]);
    app.assert_database_count("plugin_data", 0).await;
    assert_eq!(page_actions_logged().await?, 0);

    let hostile = r#"<script>alert(1)</script><b onclick="x">"#;
    for (text, kind, urgent) in [("One", "idea", "0"), (hostile, "task", "1"), ("Three", "task", "0")] {
        app.post("/admin/p/hello/notes/add")
            .acting_as(&author)
            .header("referer", "http://localhost/admin/p/hello/notes?kind=task")
            .form([("add[text]", text), ("add[kind]", kind), ("add[urgent]", urgent)])
            .await
            .assert_redirect_to("/admin/p/hello/notes?kind=task")
            .assert_session_has("status", "Note added.");
    }

    // Two on a page, the links keep the query, and text stays text...
    app.get("/admin/p/hello/notes?kind=task")
        .acting_as(&author)
        .await
        .assert_see(hostile)
        .assert_dont_see_html("<script>alert(1)")
        .assert_dont_see_html("<b onclick")
        .assert_see("Delete this note?")
        .assert_see_html(r#"<input type="hidden" name="delete[id]" value="2">"#)
        .assert_dont_see_html("page=2");
    app.get("/admin/p/hello/notes?page=2")
        .acting_as(&author)
        .await
        .assert_see("Three")
        .assert_dont_see("alert(1)")
        .assert_see_html(r#"aria-current="page""#);

    app.post("/admin/p/hello/notes/delete")
        .acting_as(&author)
        .form([("delete[id]", "1")])
        .await
        .assert_redirect_to("/admin/p/hello/notes?kind=task%20%26%20idea")
        .assert_session_has("status", "Note deleted.");

    // The log names the action, never what was sent...
    let entries = Activity::query()
        .filter(Activity::action.eq("plugin.action"))
        .order_by(Activity::id)
        .get()
        .await?;
    assert_eq!(entries.len(), 4);
    assert_eq!(entries[3].user_id, Some(author.id));
    assert_eq!(
        entries[3].details,
        json!({ "plugin": "hello", "page": "notes", "action": "delete" })
    );
    let admin = User::factory().admin().create().await?;
    app.get("/admin/activity?area=site")
        .acting_as(&admin)
        .await
        .assert_see("Used a plugin's page")
        .assert_see("Page: notes, action: delete");

    assert!(hello.is_enabled() && hello.last_error().is_none());

    Ok(())
}

/// Errors of buttons, hidden fields and the plugin itself have no control to sit under, so the page says them...
#[laravel::test]
async fn errors_without_a_control_are_shown_at_the_top(app: Application) -> laravel::Result<()> {
    turned_on("hello", "hello").await?;
    let author = User::factory().create().await?;

    for (action, form, message) in [
        ("delete", [("delete[id]", "7")], "That note is gone already."),
        ("add", [("add[text]", "Lost")], "Hello lost the source."),
        (
            "add",
            [("add[text]", "Broken")],
            "Hello couldn't do that: something went wrong in the plugin.",
        ),
    ] {
        let page = app
            .post(format!("/admin/p/hello/notes/{action}"))
            .acting_as(&author)
            .header("referer", "http://localhost/admin/p/hello/notes")
            .form(form)
            .follow_redirects()
            .await;
        page.assert_ok()
            .assert_view_is("admin.plugins.page")
            .assert_see(message)
            .assert_dont_see("the notebook burned");
        if action == "add" {
            page.assert_see_html(&format!(r#"value="{}""#, form[0].1));
        }
    }

    // One that has a control is shown once, under it...
    let page = app
        .post("/admin/p/hello/notes/add")
        .acting_as(&author)
        .header("referer", "http://localhost/admin/p/hello/notes")
        .form([("add[text]", "Forbidden")])
        .follow_redirects()
        .await
        .text();
    assert_eq!(page.matches("allow that note.").count(), 1, "{page}");

    Ok(())
}

#[laravel::test]
async fn a_page_the_plugin_cant_describe_is_an_error_inside_the_admin(app: Application) -> laravel::Result<()> {
    let hostile = turned_on_within("hostile", "hostile", limits(300, 1_000)).await?;
    let author = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;

    for (page, reason) in [
        ("loop", "timeout"),
        ("html", "unknown variant `html`"),
        ("outside", "isn't an address in the admin"),
        ("script", "isn't an address in the admin"),
        ("undeclared", "declares no action"),
        ("fields", "has no field"),
        ("uneven", "a row of 2 cells in a table of 1 columns"),
        ("nothing", "answered with something else"),
    ] {
        app.get(format!("/admin/p/hostile/{page}"))
            .acting_as(&admin)
            .await
            .assert_status(502)
            .assert_view_is("admin.plugins.page")
            .assert_see("Hostile couldn't show this page")
            .assert_see(reason)
            .assert_see("Dashboard")
            .assert_dont_see_html("<script>alert");
    }
    // Why is for those who manage plugins...
    app.get("/admin/p/hostile/uneven")
        .acting_as(&author)
        .await
        .assert_status(502)
        .assert_see("Hostile couldn't show this page")
        .assert_dont_see("a row of 2 cells");

    // An action can't send anyone out of the admin either...
    for to in ["away", "panic"] {
        app.post("/admin/p/hostile/fields/go")
            .acting_as(&author)
            .header("referer", "http://localhost/admin/p/hostile/fields")
            .form([("go[to]", to)])
            .await
            .assert_redirect_to("/admin/p/hostile/fields")
            .assert_invalid(&["go"]);
    }
    assert_eq!(page_actions_logged().await?, 0);
    assert!(hostile.is_enabled());

    Ok(())
}

#[laravel::test]
async fn a_plugin_turned_off_by_its_failing_action_leads_back_to_the_dashboard(
    app: Application,
) -> laravel::Result<()> {
    let hostile = turned_on_within("hostile", "hostile", limits(2_000, 1)).await?;
    let author = User::factory().create().await?;

    app.post("/admin/p/hostile/fields/go")
        .acting_as(&author)
        .form([("go[to]", "panic")])
        .await
        .assert_redirect_to("/admin")
        .assert_session_has("error", "Hostile kept failing and was turned off.");
    assert!(!hostile.is_enabled());

    Ok(())
}

#[laravel::test]
async fn a_page_of_the_plugins_own_scripts_is_a_sandboxed_frame(app: Application) -> laravel::Result<()> {
    let hello = turned_on("hello", "hello").await?;
    let author = User::factory().create().await?;

    app.get("/admin/p/hello/chart")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_view_is("admin.plugins.page")
        .assert_see_html(r#"/plugin-ui/hello/chart/index.html""#)
        .assert_see_html(r#"sandbox="allow-scripts allow-forms""#)
        .assert_dont_see_html("allow-same-origin")
        .assert_see_html(r#"data-page="chart""#);

    // The files need nobody signed in, and stay in the sandbox when opened by themselves...
    for (file, kind) in [("index.html", "text/html"), ("bars.svg", "image/svg+xml")] {
        let response = app.get(format!("/plugin-ui/hello/chart/{file}")).await;
        response
            .assert_ok()
            .assert_header("access-control-allow-origin", "*")
            .assert_header("cache-control", "no-cache")
            .assert_header("x-content-type-options", "nosniff")
            .assert_header_missing("set-cookie");
        assert!(response.header("content-type").unwrap().starts_with(kind));
        let policy = response.header("content-security-policy").unwrap();
        let directives: Vec<&str> = policy.split("; ").collect();
        for directive in [
            "sandbox allow-scripts allow-forms",
            "default-src 'none'",
            "script-src 'self'",
            "connect-src 'none'",
            "form-action 'none'",
            "frame-ancestors 'self'",
        ] {
            assert!(
                directives.contains(&directive),
                "{file}: {directive} is missing from {policy}"
            );
        }
    }

    for path in [
        "chart/missing.html",
        "plugin.toml",
        "../plugin.toml",
        "%2e%2e/plugin.toml",
        "chart/..%2f..%2fplugin.wasm",
        "chart",
    ] {
        app.get(format!("/plugin-ui/hello/{path}")).await.assert_not_found();
    }

    hello.disable().await?;
    app.get("/plugin-ui/hello/chart/index.html").await.assert_not_found();
    app.get("/admin/p/hello/chart")
        .acting_as(&author)
        .await
        .assert_not_found();
    // A plugin without the permission has no such files, whatever its folder holds...
    turned_on("hostile", "hostile").await?;
    app.get("/plugin-ui/hostile/index.html").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_frames_calls_are_actions_answered_as_json(app: Application) -> laravel::Result<()> {
    let hello = turned_on("hello", "hello").await?;
    let author = User::factory().create().await?;
    let call = |action: &str, body: serde_json::Value| {
        app.post(format!("/admin/p/hello/chart/{action}"))
            .json(body)
            .acting_as(&author)
    };

    app.post("/admin/p/hello/notes/add")
        .acting_as(&author)
        .form([("add[text]", "One"), ("add[kind]", "task")])
        .await
        .assert_redirect();
    let logged = page_actions_logged().await?;

    // Looking something up leaves the cached pages and the log alone...
    app.get("/").await;
    app.get("/").await.assert_header("x-page-cache", "hit");
    let response = call("count", json!({ "count": { "kind": "task" } })).await;
    response.assert_ok();
    assert_eq!(
        response.json(),
        json!({ "message": null, "to": null, "data": { "notes": 1, "for": author.name } })
    );
    app.get("/").await.assert_header("x-page-cache", "hit");
    assert_eq!(page_actions_logged().await?, logged);

    let refused = call("count", json!({ "count": { "kind": "secret" } })).await;
    refused.assert_status(422);
    assert_eq!(
        refused.json(),
        json!({
            "message": "Choose one of the options for Kind.",
            "errors": { "kind": "Choose one of the options for Kind." },
        })
    );

    // Changing something doesn't, and the page it leads to says what was done...
    let done = call("clear", json!({ "clear": {} })).await;
    done.assert_ok().assert_session_has("status", "Notes cleared.");
    let answer = done.json();
    assert!(
        answer["to"].as_str().unwrap().ends_with("/admin/p/hello/notes"),
        "{answer}"
    );
    app.get("/").await.assert_header("x-page-cache", "miss");
    assert_eq!(page_actions_logged().await?, logged + 1);

    let failed = call("clear", json!({ "clear": {} })).await;
    failed.assert_status(502);
    assert_eq!(
        failed.json(),
        json!({ "message": "Hello couldn't do that: something went wrong in the plugin." })
    );

    call("missing", json!({})).await.assert_not_found();
    hello.disable().await?;
    call("count", json!({ "count": {} })).await.assert_not_found();

    Ok(())
}

#[test]
fn a_frame_that_isnt_there_or_isnt_allowed_keeps_the_plugin_from_loading() {
    let root = folder();
    let manifest = std::fs::read_to_string(Path::new(FIXTURES).join("hello/plugin.toml")).unwrap();

    install(
        &root,
        "no-file",
        "hello",
        Some(&manifest.replace("chart/index.html", "gone.html")),
    );
    let error = InstalledPlugin::load(&root.join("no-file"), limits(5_000, 5))
        .err()
        .unwrap();
    assert!(error.to_string().contains("admin/gone.html"), "{error}");

    install(
        &root,
        "no-right",
        "hello",
        Some(&manifest.replace("admin = [\"ui\"]\n", "")),
    );
    let error = InstalledPlugin::load(&root.join("no-right"), limits(5_000, 5))
        .err()
        .unwrap();
    assert!(error.to_string().contains("needs admin = [\"ui\"]"), "{error}");
}

/// Plugins copy the bridge's client; the fixture's copy is the one the package has...
#[test]
fn the_fixture_uses_the_current_bridge() {
    assert_eq!(
        std::fs::read_to_string("packages/plugin-ui/anvilpress-ui.js").unwrap(),
        std::fs::read_to_string("tests/fixtures/installed-plugins/greeter/admin/anvilpress-ui.js").unwrap(),
        "copy packages/plugin-ui/anvilpress-ui.js to the fixture"
    );
}

/// A post's or page's metadata as it's stored, `{plugin}.{key}` to its value...
async fn meta_of(post: Option<u64>, page: Option<u64>) -> laravel::Result<serde_json::Value> {
    let rows = PostMeta::query().get().await?;

    Ok(rows
        .into_iter()
        .filter(|row| row.post_id == post && row.page_id == page)
        .map(|row| (format!("{}.{}", row.plugin, row.key), row.value))
        .collect::<Map<_, _>>()
        .into())
}

async fn fields_logged(action: &str) -> laravel::Result<Vec<serde_json::Value>> {
    Ok(Activity::query()
        .filter(Activity::action.eq(action))
        .order_by(Activity::id)
        .get()
        .await?
        .into_iter()
        .map(|entry| entry.details["fields"].clone())
        .collect())
}

#[laravel::test]
async fn panels_are_saved_with_the_post_and_checked(app: Application) -> laravel::Result<()> {
    let hello = turned_on("hello", "hello").await?;
    let author = User::factory().create().await?;

    // A new post's panels show their fields' defaults...
    app.get("/admin/posts/create")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("plugin_panels.0.plugin", json!("hello"))
        .equals("plugin_panels.0.title", json!("Mood"))
        .equals("plugin_panels.0.fields.2.key", json!("line"))
        .equals("plugin_panels.0.values", json!({ "mood": "cheerful" }))
        .missing("plugin_panels.1");

    // ...and nothing is saved when a value is wrong...
    app.post("/admin/posts")
        .acting_as(&author)
        .json(json!({ "title": "Felt", "meta": { "hello": { "mood": "furious", "stars": 9, "line": "a\nb" } } }))
        .await
        .assert_invalid_messages(&[
            ("meta.hello.mood", "Choose one of the options for Mood."),
            ("meta.hello.stars", "Stars must be at most 5."),
            ("meta.hello.line", "Line must be one line."),
        ]);
    app.assert_database_count("posts", 0).await;

    app.post("/admin/posts")
        .acting_as(&author)
        .json(json!({ "title": "Felt", "meta": {
            "hello": { "mood": "calm", "stars": 3, "line": null, "internal": "mine", "unknown": 1 },
            "stranger": { "key": "value" },
        } }))
        .await
        .assert_redirect();
    let post = Post::query().first_or_fail().await?;
    assert_eq!(
        meta_of(Some(post.id), None).await?,
        json!({ "hello.mood": "calm", "hello.stars": 3 })
    );
    assert!(
        fields_logged("post.updated")
            .await?
            .iter()
            .all(|fields| !fields.to_string().contains("hello"))
    );

    // Only the panel changed: the post counts as changed, and the log names the fields...
    let address = format!("/admin/posts/{}", post.id);
    app.put(&address)
        .acting_as(&author)
        .json(json!({ "title": "Felt", "slug": "felt", "excerpt": post.excerpt, "meta": { "hello": { "stars": null, "line": "Slowly" } } }))
        .await
        .assert_redirect();
    assert_eq!(
        meta_of(Some(post.id), None).await?,
        json!({ "hello.mood": "calm", "hello.line": "Slowly" })
    );
    let logged = fields_logged("post.updated").await?;
    let logged = logged.last().unwrap().to_string();
    assert!(
        logged.contains("hello.line") && logged.contains("hello.stars"),
        "{logged}"
    );
    assert!(!logged.contains("hello.mood") && !logged.contains("Slowly"), "{logged}");
    app.get(format!("{address}/edit"))
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("plugin_panels.0.values", json!({ "mood": "calm", "line": "Slowly" }));

    // `post.saving` reads what is about to be saved, before it is...
    app.put(&address)
        .acting_as(&author)
        .json(json!({ "title": "Felt", "meta": { "hello": { "line": "Forbidden" } } }))
        .await
        .assert_invalid_messages(&[("title", "Hello doesn't allow that line.")]);

    // Off, the plugin's panel is gone and its values stay as they are...
    hello.disable().await?;
    app.get(format!("{address}/edit"))
        .acting_as(&author)
        .await
        .assert_inertia()
        .equals("plugin_panels", json!([]));
    app.put(&address)
        .acting_as(&author)
        .json(json!({ "title": "Felt again", "meta": { "hello": { "line": "Changed" } } }))
        .await
        .assert_redirect();
    assert_eq!(
        meta_of(Some(post.id), None).await?,
        json!({ "hello.mood": "calm", "hello.line": "Slowly" })
    );

    // They go with the post, once it's deleted for good...
    Post::find_or_fail(post.id).await?.delete().await?;
    app.assert_database_count("post_meta", 0).await;

    Ok(())
}

#[laravel::test]
async fn a_change_of_a_panel_alone_is_a_change_of_the_post(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let post = Post::factory()
        .published()
        .state(|post, _| post.slug("felt").excerpt("Short."))
        .create()
        .await?;
    let _http = client::fake().with("api.example.com/readers", json!({ "count": 1 }));
    turned_on("hello", "hello").await?;
    app.get("/blog/felt").await.assert_ok().assert_dont_see("Slowly");

    let hooks = laravel::resolve::<Hooks>().await?;
    let told = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&told);
    hooks.action::<PostSaved, _, _>("test", 10, move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        async { Ok(()) }
    });

    // The plugin's `post.saving` rewrites the excerpt, so send it as the plugin leaves it...
    let save = async |line: &str| {
        app.put(format!("/admin/posts/{}", post.id))
            .acting_as(&editor)
            .json(json!({
                "title": post.title, "slug": "felt", "content": post.content, "excerpt": "Short.",
                "meta": { "hello": { "line": line } },
            }))
            .await
            .assert_redirect();
    };
    save("First").await;
    let first = told.load(Ordering::Relaxed);
    assert_eq!(first, 1, "one save tells it once");
    app.get("/blog/felt").await.assert_see("First");

    laravel::resolve::<Hooks>().await?.remove_owner("plugin:hello");
    let excerpt = Post::find_or_fail(post.id).await?.excerpt;
    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&editor)
        .json(json!({
            "title": post.title, "slug": "felt", "content": post.content, "excerpt": excerpt,
            "meta": { "hello": { "line": "Second" } },
        }))
        .await
        .assert_redirect();
    assert_eq!(told.load(Ordering::Relaxed), 2, "the panel alone tells it too");
    assert_eq!(
        fields_logged("post.updated").await?.last().unwrap(),
        &json!(["hello.line"])
    );

    // Saving the same again changes nothing...
    app.put(format!("/admin/posts/{}", post.id))
        .acting_as(&editor)
        .json(json!({
            "title": post.title, "slug": "felt", "content": post.content, "excerpt": excerpt,
            "meta": { "hello": { "line": "Second" } },
        }))
        .await
        .assert_redirect();
    assert_eq!(told.load(Ordering::Relaxed), 2);

    Ok(())
}

#[laravel::test]
async fn panels_are_for_the_role_and_the_kind_they_name(app: Application) -> laravel::Result<()> {
    turned_on("hello", "hello").await?;
    let editor = User::factory().editor().create().await?;
    let author = User::factory().create().await?;

    app.get("/admin/posts/create")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("plugin_panels.0.name", json!("mood"))
        .equals("plugin_panels.1.name", json!("desk"));
    app.get("/admin/pages/create")
        .acting_as(&editor)
        .await
        .assert_inertia()
        .equals("plugin_panels.0.name", json!("desk"))
        .missing("plugin_panels.1");

    // A page keeps its own metadata, apart from a post's with the same id...
    app.post("/admin/pages")
        .acting_as(&editor)
        .json(json!({ "title": "About", "meta": { "hello": { "internal": "Ask Ada", "mood": "calm" } } }))
        .await
        .assert_redirect();
    let page = Page::query().first_or_fail().await?;
    assert_eq!(
        meta_of(None, Some(page.id)).await?,
        json!({ "hello.internal": "Ask Ada" })
    );
    app.put(format!("/admin/pages/{}", page.id))
        .acting_as(&editor)
        .json(json!({ "title": "About", "slug": "about", "meta": { "hello": { "internal": "Ask Bo" } } }))
        .await
        .assert_redirect();
    assert_eq!(
        meta_of(None, Some(page.id)).await?,
        json!({ "hello.internal": "Ask Bo" })
    );
    assert_eq!(fields_logged("page.updated").await?, [json!(["hello.internal"])]);

    // An author can't change what only editors see, and doesn't lose it by saving...
    let post = Post::factory()
        .state({
            let author = author.id;
            move |post, _| post.author_id(author)
        })
        .create()
        .await?;
    let address = format!("/admin/posts/{}", post.id);
    app.put(&address)
        .acting_as(&editor)
        .json(json!({ "title": "Mine", "meta": { "hello": { "internal": "Check this", "mood": "calm" } } }))
        .await
        .assert_redirect();
    app.put(&address)
        .acting_as(&author)
        .json(json!({ "title": "Mine", "meta": { "hello": { "internal": "Checked", "mood": "cheerful" } } }))
        .await
        .assert_redirect();
    assert_eq!(
        meta_of(Some(post.id), None).await?,
        json!({ "hello.internal": "Check this", "hello.mood": "cheerful" })
    );

    Ok(())
}

#[laravel::test]
async fn a_plugin_reads_only_its_own_metadata(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("api.example.com/readers", json!({ "count": 1 }));
    turned_on("hello", "hello").await?;
    turned_on("hello", "other").await?;
    let editor = User::factory().editor().create().await?;
    let content =
        document(json!([{ "type": "plugin", "data": { "plugin": "other", "name": "headings", "attrs": {} } }]));

    app.post("/admin/posts")
        .acting_as(&editor)
        .json(
            json!({ "title": "Shared", "slug": "shared", "content": content, "meta": {
            "hello": { "line": "From hello" },
            "other": { "line": "From other", "mood": "calm", "stars": 2 },
        } }),
        )
        .await
        .assert_redirect();
    let post = Post::query().first_or_fail().await?;
    app.post(format!("/admin/posts/{}/publication", post.id))
        .acting_as(&editor)
        .await
        .assert_redirect();

    // An action's payload...
    let stored = |plugin: &'static str| async move {
        let row = PluginData::query()
            .filter(PluginData::plugin.eq(plugin) & PluginData::key.eq("published_meta"))
            .first_or_fail()
            .await?;
        Ok::<_, laravel::Error>(row.value)
    };
    assert_eq!(
        stored("hello").await?,
        json!({ "mood": "cheerful", "line": "From hello" })
    );
    assert_eq!(
        stored("other").await?,
        json!({ "mood": "calm", "stars": 2, "line": "From other" })
    );

    // ...a filter's context, a block's, and what `content_get` answers.
    let page = app.get("/blog/shared").await;
    page.assert_ok()
        .assert_see_html(r#"<p class="line">From hello</p>"#)
        .assert_see_html(r#"<p class="line">From other</p>"#)
        .assert_see_html(r#"<p class="mood">calm</p>"#)
        .assert_see("Latest: Shared (From hello)")
        .assert_see("Latest: Shared (From other)");

    Ok(())
}

#[laravel::test]
async fn plugins_add_cards_to_the_dashboard(app: Application) -> laravel::Result<()> {
    turned_on("hello", "hello").await?;
    let author = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    app.post("/admin/p/hello/notes/add")
        .acting_as(&author)
        .form([("add[text]", "<b>One</b>"), ("add[kind]", "task")])
        .await
        .assert_redirect();

    app.get("/admin")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_see("Latest notes")
        .assert_see(&format!("For {}", author.name))
        .assert_see("By everyone")
        .assert_see("<b>One</b>")
        .assert_see_html(r#"/admin/p/hello/notes""#)
        .assert_dont_see("Upkeep");
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_see("Upkeep")
        .assert_see(&format!("Kept by {}", admin.name));

    Ok(())
}

#[laravel::test]
async fn plugins_add_columns_to_the_lists(app: Application) -> laravel::Result<()> {
    turned_on("hello", "hello").await?;
    let editor = User::factory().editor().create().await?;
    app.get("/admin/posts")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_dont_see("Mood of it");

    let posts = Post::factory().count(3).create().await?;
    app.put(format!("/admin/posts/{}", posts[1].id))
        .acting_as(&editor)
        .json(json!({ "title": "Calm one", "meta": { "hello": { "mood": "calm" } } }))
        .await
        .assert_redirect();
    app.post("/admin/pages")
        .acting_as(&editor)
        .json(json!({ "title": "About", "meta": { "hello": { "internal": "Ask Ada" } } }))
        .await
        .assert_redirect();

    // One call for the whole list: each cell says how many rows came with it...
    let list = app.get("/admin/posts").acting_as(&editor).await;
    list.assert_ok()
        .assert_see("Mood of it")
        .assert_see("calm of 3")
        .assert_see("cheerful of 3")
        .assert_dont_see("Desk");
    app.get("/admin/posts?search=Calm")
        .acting_as(&editor)
        .header("hx-request", "true")
        .header("hx-target", "results")
        .await
        .assert_see("calm of 1")
        .assert_dont_see("New post");
    app.get("/admin/pages")
        .acting_as(&editor)
        .await
        .assert_ok()
        .assert_see("Mood of it")
        .assert_see("Ask Ada")
        .assert_see_html(r#"/admin/p/hello/notes?id="#);

    Ok(())
}

#[laravel::test]
async fn failing_cards_and_columns_leave_the_admin_working(app: Application) -> laravel::Result<()> {
    turned_on_within("hostile", "hostile", limits(300, 100)).await?;
    let author = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;
    Post::factory()
        .state({
            let author = author.id;
            move |post, _| post.author_id(author).title("Still here")
        })
        .create()
        .await?;

    let dashboard = app.get("/admin").acting_as(&author).await;
    dashboard
        .assert_ok()
        .assert_see("Recent changes")
        .assert_see("Still here");
    for card in ["loop", "form", "action", "outside", "pages", "nothing"] {
        dashboard.assert_see(&format!("The {card} card"));
    }
    assert_eq!(
        dashboard.text().matches("couldn't fill this card").count()
            + dashboard.text().matches("couldn&#x27;t fill this card").count(),
        6
    );
    dashboard
        .assert_dont_see("evil.example")
        .assert_dont_see("dashboard_card answered");
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_see("only a page has actions; link to one")
        .assert_see("a card's table can't have pages")
        .assert_see("isn't an address in the admin");

    let list = app.get("/admin/posts").acting_as(&author).await;
    list.assert_ok()
        .assert_see("Still here")
        .assert_dont_see_html("javascript:");
    for column in ["loop", "buttons", "outside"] {
        list.assert_see(&format!("couldn't fill its column “The {column} column”"));
    }

    Ok(())
}

#[laravel::test]
async fn plugins_list_what_is_published_and_tell_the_time(app: Application) -> laravel::Result<()> {
    let mut site = app::models::SiteSettings::load().await?;
    site.timezone = "Europe/Kyiv".to_owned();
    site.save().await?;
    turned_on("hello", "hello").await?;
    let editor = User::factory().editor().create().await?;

    // Three posts on the site, one of them from the first of March in Kyiv; a draft and one for later aren't listed...
    for (slug, at) in [
        ("second", "2026-02-28T23:30:00Z"),
        ("first", "2026-01-05T10:00:00Z"),
        ("third", "2026-07-01T10:00:00Z"),
    ] {
        let at: laravel::time::Timestamp = at.parse().unwrap();
        Post::factory()
            .published()
            .state(move |post, _| {
                post.slug(slug)
                    .published_at(at)
                    .content(blocks::from_markdown("The text."))
            })
            .create()
            .await?;
    }
    Post::factory().create().await?;
    Post::factory().scheduled().create().await?;
    let page = async |slug: &'static str, status: Status, parent: Option<u64>| {
        Page::factory()
            .state(move |page, _| {
                let page = page.slug(slug).status(status).published_at(laravel::now() - 1.day());
                match parent {
                    Some(parent) => page.parent_id(parent),
                    None => page,
                }
            })
            .create()
            .await
    };
    let shown = page("company", Status::Published, None).await?;
    page("team", Status::Published, Some(shown.id)).await?;
    let hidden = page("hidden", Status::Draft, None).await?;
    page("under-hidden", Status::Published, Some(hidden.id)).await?;

    let library = async |data: serde_json::Value| {
        app.post("/admin/p/hello/chart/library")
            .acting_as(&editor)
            .json(json!({ "library": data }))
            .await
            .json()["data"]
            .clone()
    };
    let slugs = |listing: &serde_json::Value| -> Vec<String> {
        listing["items"]
            .as_array()
            .unwrap_or_else(|| panic!("a listing, not {listing}"))
            .iter()
            .map(|item| item["slug"].as_str().unwrap().to_owned())
            .collect()
    };

    // The newest first, without their documents...
    let all = library(json!({})).await;
    assert_eq!(slugs(&all["posts"]), ["third", "second", "first"]);
    assert_eq!(all["posts"]["total"], 3);
    let second = &all["posts"]["items"][1];
    assert_eq!(second["published_at"], "2026-02-28T23:30:00Z");
    assert_eq!(second["published_at_local"], "2026-03-01T01:30:00+02:00");
    assert!(second["url"].as_str().unwrap().ends_with("/blog/second"));
    assert_eq!(second["meta"], json!({ "mood": "cheerful" }));
    assert!(second.get("content").is_none());
    // ...and only pages the site shows: none under a draft...
    let mut pages = slugs(&all["pages"]);
    pages.sort();
    assert_eq!(pages, ["company", "team"]);
    assert_eq!(all["now"]["timezone"], "Europe/Kyiv");
    let (utc, local) = (&all["now"]["utc"], &all["now"]["local"]);
    let moment = |text: &serde_json::Value| text.as_str().unwrap().parse::<laravel::time::Timestamp>().unwrap();
    assert_eq!(moment(utc), moment(local));
    assert!(utc.as_str().unwrap().ends_with('Z') && !local.as_str().unwrap().ends_with('Z'));

    // The second page from the oldest, with the documents...
    let next = library(json!({ "per_page": 2, "content": true })).await;
    assert_eq!(slugs(&next["posts"]), ["third"]);
    assert_eq!(next["posts"]["total"], 3);
    assert_eq!(next["posts"]["items"][0]["content"]["blocks"][0]["type"], "paragraph");

    // Longer pages than the host gives are an error the plugin can handle...
    for data in [json!({ "per_page": 101 }), json!({ "per_page": 21, "content": true })] {
        let refused = library(data).await;
        assert!(
            refused["posts"].as_str().unwrap().contains("with 1 to 100 entries"),
            "{refused}"
        );
    }

    Ok(())
}

/// Panels may hold notes that aren't for readers: the API gives them only to those who may edit the post...
#[laravel::test]
async fn the_api_shows_and_saves_panels_for_editors_of_the_post(app: Application) -> laravel::Result<()> {
    let _hello = turned_on("hello", "hello").await?;
    let author = User::factory().create().await?;
    let other = User::factory().create().await?;
    let (_, own) = ApiToken::issue(&author, "Own", TokenAccess::Write, None).await?;
    let (_, others) = ApiToken::issue(&other, "Other", TokenAccess::Write, None).await?;

    app.post("/api/v1/posts")
        .token(&own)
        .json(json!({ "title": "Felt", "status": "published", "meta": { "hello": { "mood": "calm" } } }))
        .await
        .assert_created()
        .assert_json_path("meta", json!({ "hello": { "mood": "calm" } }));
    app.post("/api/v1/posts")
        .token(&own)
        .json(json!({ "title": "Felt", "meta": { "hello": { "mood": "furious" } } }))
        .await
        .assert_invalid(&["meta.hello.mood"]);

    let post = Post::query().first_or_fail().await?;
    let address = format!("/api/v1/posts/{}", post.id);
    app.get(&address).await.assert_ok().assert_json_missing_path("meta");
    app.get(&address)
        .token(&others)
        .await
        .assert_ok()
        .assert_json_missing_path("meta");

    // Left out, they stay...
    app.patch(&address)
        .token(&own)
        .json(json!({ "title": "Still felt" }))
        .await
        .assert_ok()
        .assert_json_path("meta.hello.mood", json!("calm"));

    Ok(())
}

/// The guide is the plugin API's only description, so a hook, a host function, an icon or a limit missing from it
/// doesn't exist for whoever writes a plugin...
#[test]
fn the_guide_names_the_whole_plugin_api() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap();
    let guide = read("docs/plugins.md");
    let quoted_after = |source: &str, before: &str| -> Vec<String> {
        source
            .split(before)
            .skip(1)
            .filter_map(|rest| Some(rest.split_once('"')?.0.to_owned()))
            .collect()
    };

    let functions = quoted_after(&read("src/support/plugins/host.rs"), "host_function(\"");
    let settings = quoted_after(&read("src/config/plugins.rs"), "#[env(\"");
    assert!(functions.len() >= 9 && settings.len() >= 4);

    let missing: Vec<String> = anvilpress_plugin_api::hooks::ACTIONS
        .iter()
        .chain(anvilpress_plugin_api::hooks::FILTERS)
        .chain(app::support::plugins::manifest::ICONS)
        .map(|name| (*name).to_owned())
        .chain(functions)
        .chain(settings)
        .filter(|name| !guide.contains(&format!("`{name}`")))
        .collect();
    assert!(missing.is_empty(), "docs/plugins.md doesn't name {missing:?}");
}

/// Scripts on the site are a permission, so an update that adds them waits for an admin...
#[laravel::test]
async fn an_update_that_adds_scripts_stays_off_until_an_admin_agrees(app: Application) -> laravel::Result<()> {
    let root = folder();
    install(&root, "hello", "hello", None);
    let installed = laravel::resolve::<Plugins>().await?;
    let hello = installed
        .add(InstalledPlugin::load(&root.join("hello"), limits(5_000, 5)).unwrap())
        .unwrap();
    let mut confirmed = hello.manifest.permissions.list();
    confirmed.retain(|permission| permission != "site:scripts");
    laravel::model::create!(app::models::Plugin {
        slug: "hello",
        enabled: true,
        permissions: laravel::db::Json(confirmed),
    })
    .await?;

    app::support::plugins::restore(&installed).await?;

    assert!(!hello.is_enabled());
    app.get("/admin/plugins")
        .acting_as(&User::factory().admin().create().await?)
        .await
        .assert_ok()
        .assert_see_text("Needs your approval");
    app.get("/plugins/hello/hello.js").await.assert_not_found();

    Ok(())
}
