use std::path::{Path, PathBuf};

use app::models::{Post, SiteSettings};
use app::support::themes::{Template, Theme, ThemeError, Themes};
use laravel::testing::prelude::*;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/themes")
        .join(name)
}

async fn activate(slug: &str) -> laravel::Result<()> {
    let mut settings = SiteSettings::load().await?;
    settings.theme = slug.to_owned();
    settings.save().await
}

#[test]
fn a_theme_is_read_from_its_manifest() {
    let theme = Theme::load(&fixture("plain")).unwrap();

    assert_eq!(theme.slug, "plain");
    assert_eq!(theme.manifest.name, "Plain");
    assert_eq!(theme.manifest.version, "1.0.0");
    assert_eq!(theme.manifest.license, "MIT");
    assert!(theme.has_screenshot);
}

#[test]
fn the_base_theme_declares_its_menu_locations() {
    let theme = Theme::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("themes/anvil")).unwrap();

    assert_eq!(theme.manifest.name, "Anvil");
    assert_eq!(theme.manifest.menus[0].location, "primary");
}

#[test]
fn broken_themes_say_what_is_wrong() {
    assert!(matches!(
        Theme::load(&fixture("broken-manifest")),
        Err(ThemeError::InvalidManifest(_))
    ));
    assert!(matches!(
        Theme::load(&fixture("no-index")),
        Err(ThemeError::MissingIndex)
    ));
    assert!(matches!(
        Theme::load(&fixture("Bad_Slug")),
        Err(ThemeError::InvalidSlug(_))
    ));
    assert!(matches!(
        Theme::load(&fixture("missing")),
        Err(ThemeError::MissingManifest)
    ));
}

#[test]
fn a_scan_keeps_the_good_themes_and_reports_the_rest() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/themes");
    let themes = Themes::scan(&[root.clone(), root]);

    let installed: Vec<&str> = themes.installed().iter().map(|theme| theme.slug.as_str()).collect();
    assert_eq!(installed, ["plain"]);
    assert_eq!(themes.broken().len(), 7);
    assert!(
        themes
            .broken()
            .iter()
            .any(|theme| theme.error.contains("`plain` is already installed"))
    );
}

#[test]
fn the_chosen_theme_falls_back_to_the_base_theme() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let themes = Themes::scan(&[root.join("themes"), root.join("tests/fixtures/themes")]);

    assert_eq!(themes.active("plain").unwrap().slug, "plain");
    assert_eq!(themes.active("gone").unwrap().slug, "anvil");
    assert_eq!(
        Themes::scan(&[root.join("tests/fixtures/themes")])
            .active("gone")
            .unwrap()
            .slug,
        "plain"
    );
    assert!(Themes::scan(&[]).active("anvil").is_none());
}

#[test]
fn templates_fall_back_from_the_most_specific_to_index() {
    assert_eq!(Template::Single("hello").names(), ["single-hello", "single", "index"]);
    assert_eq!(Template::Page("about").names(), ["page-about", "page", "index"]);
    assert_eq!(
        Template::Category("news").names(),
        ["category-news", "category", "archive", "index"]
    );
    assert_eq!(Template::Tag("rust").names(), ["tag-rust", "tag", "archive", "index"]);
    assert_eq!(Template::Search.names(), ["search", "index"]);
    assert_eq!(Template::NotFound.names(), ["404", "index"]);
    assert_eq!(Template::Home.names(), ["home", "index"]);
}

#[laravel::test]
async fn the_site_renders_with_the_base_theme_by_default(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_view_is("anvil::home")
        .assert_see_html(r#"<link rel="stylesheet" href="http://localhost:8000/themes/anvil/site.css?v="#);
}

#[laravel::test]
async fn switching_the_theme_changes_the_site_without_a_restart(app: Application) -> laravel::Result<()> {
    Post::factory()
        .published()
        .state(|post, _| post.title("Special one").slug("special"))
        .create()
        .await?;
    Post::factory()
        .published()
        .state(|post, _| post.title("Ordinary one").slug("ordinary"))
        .create()
        .await?;

    app.get("/blog/special").await.assert_view_is("anvil::single");

    activate("plain").await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_view_is("plain::index")
        .assert_see("Plain index: 2 posts")
        .assert_see("Plain theme for AnvilPress at /")
        .assert_see_html("/themes/plain/css/plain.css?v=");
    app.get("/blog/special")
        .await
        .assert_view_is("plain::single-special")
        .assert_see("Plain single for the special post: Special one");
    app.get("/blog/ordinary")
        .await
        .assert_view_is("plain::index")
        .assert_see("Plain index: post Ordinary one");

    Ok(())
}

#[laravel::test]
async fn a_missing_theme_falls_back_to_the_base_theme(app: Application) -> laravel::Result<()> {
    activate("gone").await?;

    app.get("/").await.assert_ok().assert_view_is("anvil::home");

    Ok(())
}

#[laravel::test]
async fn missing_pages_render_with_the_active_theme(app: Application) -> laravel::Result<()> {
    app.get("/no-such-page")
        .await
        .assert_not_found()
        .assert_see("Page not found")
        .assert_see_html(r#"<meta name="robots" content="noindex, follow">"#)
        .assert_see_html("/themes/anvil/site.css");
    app.get("/blog/no-such-post")
        .await
        .assert_not_found()
        .assert_see("Page not found");

    activate("plain").await?;

    app.get("/no-such-page")
        .await
        .assert_not_found()
        .assert_see("Plain index: 404 Not Found");

    Ok(())
}

#[laravel::test]
async fn theme_assets_are_served(app: Application) {
    app.get("/themes/plain/css/plain.css?v=1")
        .await
        .assert_ok()
        .assert_header_contains("content-type", "text/css")
        .assert_header("cache-control", "public, max-age=31536000, immutable")
        .assert_header_missing("set-cookie")
        .assert_see(".plain { color: teal; }");
    app.get("/themes/anvil/site.css")
        .await
        .assert_ok()
        .assert_header("cache-control", "public, max-age=300");
}

#[laravel::test]
async fn templates_manifests_and_hidden_files_are_not_served(app: Application) {
    for path in [
        "/themes/plain/theme.toml",
        "/themes/plain/views/index.html",
        "/themes/plain/screenshot.png",
        "/themes/plain/.hidden",
        "/themes/plain/css",
        "/themes/plain/%2e%2e/theme.toml",
        "/themes/plain/css/%2e%2e/%2e%2e/theme.toml",
        "/themes/broken-manifest/views/index.html",
        "/themes/missing/site.css",
    ] {
        app.get(path).await.assert_not_found();
    }
}
