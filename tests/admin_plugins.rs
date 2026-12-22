//! The plugins page, with the fixture plugins in `tests/fixtures/installed-plugins/` (`PLUGINS_PATHS` in
//! `src/testing.rs`): `greeter`, a WebAssembly text module with one block, which renders a fixed paragraph, and
//! `outdated`, written for another version of the plugin API.

use app::models::{Activity, Plugin, Post, User};
use app::support::blocks;
use app::support::plugins::{self, Plugins};
use laravel::db::Json;
use laravel::model::create;
use laravel::testing::prelude::*;

const GREETING: &str = r#"<p class="greeter">Greetings from a plugin</p>"#;
const PERMISSIONS: [&str; 4] = ["content:read", "storage", "http:api.example.com", "admin:ui"];

/// A post with greeter's block after its own text...
async fn post() -> laravel::Result<Post> {
    let content = blocks::Document::parse(json!({ "version": 1, "blocks": [
        { "type": "paragraph", "data": { "text": "The post's own text." } },
        { "type": "plugin", "data": { "plugin": "greeter", "name": "greeting", "attrs": {} } },
    ] }))
    .expect("a valid document");

    Post::factory()
        .published()
        .state(move |post, _| post.slug("hello").content(content.clone()))
        .create()
        .await
}

fn permissions(list: &[&str]) -> Vec<(&'static str, String)> {
    list.iter()
        .map(|permission| ("permissions[]", (*permission).to_owned()))
        .collect()
}

async fn greeter_is_on() -> laravel::Result<bool> {
    let installed = laravel::resolve::<Plugins>().await?;
    Ok(installed.get("greeter").expect("greeter is installed").is_enabled())
}

#[laravel::test]
async fn admins_see_installed_and_broken_plugins(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get("/admin/plugins")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.plugins.index")
        .assert_see("Greeter")
        .assert_see("1.2.0")
        .assert_see("Greets readers with a block.")
        .assert_see("Read published posts and pages")
        .assert_see("Keep data of its own")
        .assert_see("Send requests to api.example.com")
        .assert_see("Show pages with its own scripts in the admin, apart from the admin itself")
        .assert_see("Blocks")
        .assert_see("Greeting")
        .assert_see("Admin pages")
        .assert_see("Editor panels")
        .assert_see("Dashboard cards")
        .assert_see("Greetings today")
        .assert_see("List columns")
        .assert_see("Off")
        .assert_see("Turn on Greeter?")
        .assert_see("so it sees drafts")
        .assert_see_html(r#"<input type="hidden" name="permissions[]" value="http:api.example.com">"#)
        .assert_see("1 folder isn't a plugin")
        .assert_see("version 2 of the plugin API")
        .assert_see_html(r#"/admin/plugins/greeter/settings""#);

    let editor = User::factory().editor().create().await?;
    app.get("/admin")
        .acting_as(&editor)
        .await
        .assert_dont_see_html(r#"/admin/plugins""#);
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_see_html(r#"/admin/plugins""#);

    Ok(())
}

#[laravel::test]
async fn a_plugin_is_turned_on_with_its_permissions_confirmed_and_off_again(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    post().await?;
    app.get("/blog/hello").await.assert_dont_see_html(GREETING);

    // Confirming fewer permissions than it asks for turns nothing on...
    app.post("/admin/plugins/greeter/activation")
        .acting_as(&admin)
        .form(permissions(&["content:read"]))
        .await
        .assert_redirect_to("/admin/plugins")
        .assert_session_has("error", "Greeter asks for other permissions now. Look at them again.");
    assert!(!greeter_is_on().await?);

    app.post("/admin/plugins/greeter/activation")
        .acting_as(&admin)
        .form(permissions(&PERMISSIONS))
        .await
        .assert_redirect_to("/admin/plugins")
        .assert_session_has("status", "Greeter is on.");
    assert!(greeter_is_on().await?);
    let row = Plugin::query().first_or_fail().await?;
    assert!(row.enabled);
    let mut confirmed = row.permissions.0.clone();
    confirmed.sort();
    assert_eq!(
        confirmed,
        ["admin:ui", "content:read", "http:api.example.com", "storage"]
    );

    // The cached page went with it...
    app.get("/blog/hello")
        .await
        .assert_see_html(GREETING)
        .assert_see_html("<p>The post's own text.</p>");
    app.get("/admin/plugins")
        .acting_as(&admin)
        .await
        .assert_see("Turn off Greeter?");

    app.delete("/admin/plugins/greeter/activation")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/plugins")
        .assert_session_has("status", "Greeter is off.");
    assert!(!greeter_is_on().await?);
    assert!(!Plugin::query().first_or_fail().await?.enabled);
    app.get("/blog/hello")
        .await
        .assert_see_html("<p>The post's own text.</p>")
        .assert_dont_see_html(GREETING);

    let actions: Vec<String> = Activity::query()
        .filter(Activity::action.starts_with("plugin."))
        .order_by(Activity::id)
        .get()
        .await?
        .into_iter()
        .map(|entry| entry.action)
        .collect();
    assert_eq!(actions, ["plugin.enabled", "plugin.disabled"]);
    app.get("/admin/activity?area=site")
        .acting_as(&admin)
        .await
        .assert_see("Turned on a plugin")
        .assert_see("Turned off a plugin")
        .assert_see("Permissions: content:read, storage, http:api.example.com, admin:ui");

    Ok(())
}

#[laravel::test]
async fn plugins_that_were_on_come_back_on_unless_they_ask_for_more(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    post().await?;
    let installed = laravel::resolve::<Plugins>().await?;

    // Updated since an admin turned it on: it now asks for HTTP too...
    let mut row = create!(Plugin {
        slug: "greeter",
        enabled: true,
        permissions: Json(vec!["content:read".to_owned(), "storage".to_owned()]),
    })
    .await?;
    plugins::restore(&installed).await?;
    assert!(!greeter_is_on().await?);
    app.get("/admin/plugins")
        .acting_as(&admin)
        .await
        .assert_see("Needs your approval")
        .assert_see("asks for new permissions")
        .assert_see("New");
    app.get("/blog/hello").await.assert_dont_see_html(GREETING);

    laravel::model::update!(row {
        permissions: Json(PERMISSIONS.map(str::to_owned).to_vec()),
    })
    .await?;
    plugins::restore(&installed).await?;
    assert!(greeter_is_on().await?);
    app.get("/blog/hello").await.assert_see_html(GREETING);

    Ok(())
}

#[laravel::test]
async fn a_plugin_turned_off_for_failing_says_why(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(Plugin {
        slug: "greeter",
        failed_at: laravel::now(),
        last_error: "content_render: timeout",
    })
    .await?;

    app.get("/admin/plugins")
        .acting_as(&admin)
        .await
        .assert_see("Turned off after failing")
        .assert_see("It was turned off after failing too often.")
        .assert_see("content_render: timeout")
        .assert_see("Turn on Greeter?");

    Ok(())
}

#[laravel::test]
async fn settings_are_checked_and_secrets_are_kept_hidden(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    app.post("/admin/plugins/greeter/activation")
        .acting_as(&admin)
        .form(permissions(&PERMISSIONS))
        .await
        .assert_redirect();
    let installed = laravel::resolve::<Plugins>().await?;
    let greeter = installed.get("greeter").expect("greeter is installed");
    assert_eq!(
        serde_json::Value::Object(greeter.settings()),
        json!({ "greeting": "Hello", "words_per_minute": 200, "tone": "warm" }),
        "a plugin on without saved settings reads its defaults"
    );

    app.get("/admin/plugins/greeter/settings")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.plugins.settings")
        .assert_see("Greeter settings")
        .assert_see_html(r#"name="settings[greeting]""#)
        .assert_see_html(r#"value="Hello""#)
        .assert_see_html(r#"value="200""#)
        .assert_see_html(r#"<option value="warm" selected>Warm</option>"#)
        .assert_see_html(r#"type="password""#)
        .assert_see("Shown below the greeting.");

    app.put("/admin/plugins/greeter/settings")
        .acting_as(&admin)
        .form([
            ("settings[greeting]", ""),
            ("settings[words_per_minute]", "10"),
            ("settings[tone]", "cold"),
            ("settings[loud]", "0"),
        ])
        .await
        .assert_invalid_messages(&[
            ("settings.greeting", "Greeting is required."),
            ("settings.words_per_minute", "Words per minute must be at least 50."),
            ("settings.tone", "Choose one of the options for Tone."),
        ]);
    // The form comes back with what was typed...
    app.put("/admin/plugins/greeter/settings")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/plugins/greeter/settings")
        .form([
            ("settings[greeting]", "Ahoy"),
            ("settings[words_per_minute]", "10"),
            ("settings[tone]", "formal"),
            ("settings[loud]", "1"),
        ])
        .follow_redirects()
        .await
        .assert_see("Words per minute must be at least 50.")
        .assert_see_html(r#"value="Ahoy""#)
        .assert_see_html(r#"<option value="formal" selected>Formal</option>"#)
        .assert_see_html("checked");
    app.assert_database_count("plugins", 1).await;
    assert_eq!(Plugin::query().first_or_fail().await?.saved_settings().len(), 0);

    app.put("/admin/plugins/greeter/settings")
        .acting_as(&admin)
        .form([
            ("settings[greeting]", "Welcome"),
            ("settings[words_per_minute]", "250"),
            ("settings[signature]", "The team\nwith love"),
            ("settings[loud]", "1"),
            ("settings[tone]", "formal"),
            ("settings[api_key]", "sk-very-secret"),
            ("settings[unknown]", "ignored"),
        ])
        .await
        .assert_redirect_to("/admin/plugins/greeter/settings")
        .assert_session_has("status", "Settings saved.");

    let row = Plugin::query().first_or_fail().await?;
    assert_eq!(
        row.settings,
        json!({ "greeting": "Welcome", "words_per_minute": 250, "signature": "The team\nwith love", "loud": true, "tone": "formal" })
    );
    assert_eq!(row.saved_settings()["api_key"], "sk-very-secret");
    assert_eq!(
        greeter.settings()["greeting"],
        "Welcome",
        "a plugin that's on reads new settings at once"
    );
    assert_eq!(greeter.settings()["api_key"], "sk-very-secret");
    let stored = laravel::db::query!("SELECT secrets FROM plugins")
        .scalar::<String>()
        .await?
        .unwrap_or_default();
    assert!(!stored.contains("sk-very-secret"), "the secret is stored encrypted");

    // The secret is never shown again, and an empty field keeps it...
    app.get("/admin/plugins/greeter/settings")
        .acting_as(&admin)
        .await
        .assert_dont_see("sk-very-secret")
        .assert_see("Saved. Leave it empty to keep it.")
        .assert_see_html(r#"value="Welcome""#);
    app.put("/admin/plugins/greeter/settings")
        .acting_as(&admin)
        .form([
            ("settings[greeting]", "Hi"),
            ("settings[tone]", "formal"),
            ("settings[api_key]", ""),
        ])
        .await
        .assert_redirect();
    let row = Plugin::query().first_or_fail().await?;
    assert_eq!(row.saved_settings()["api_key"], "sk-very-secret");
    assert_eq!(row.settings["greeting"], "Hi");

    // The log names the fields, never their values...
    let entries = Activity::query()
        .filter(Activity::action.eq("plugin.settings_updated"))
        .get()
        .await?;
    assert_eq!(entries.len(), 2);
    let details = serde_json::to_string(&entries[0].details)?;
    assert!(
        details.contains("api_key") && !details.contains("sk-very-secret"),
        "{details}"
    );

    Ok(())
}

#[laravel::test]
async fn unknown_plugins_and_plugins_without_settings_are_not_found(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get("/admin/plugins/missing/settings")
        .acting_as(&admin)
        .await
        .assert_status(404);
    app.post("/admin/plugins/missing/activation")
        .acting_as(&admin)
        .await
        .assert_status(404);
    app.get("/admin/plugins/outdated/settings")
        .acting_as(&admin)
        .await
        .assert_status(404);

    Ok(())
}
