use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use app::models::{Activity, Page, PluginData, Post, Status};
use app::support::blocks;
use app::support::hooks::Hooks;
use app::support::plugins::Plugins;
use app::support::plugins::runtime::Limits;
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

    let installed: Vec<&str> = plugins.installed().iter().map(|plugin| plugin.slug.as_str()).collect();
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
