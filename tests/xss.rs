//! Whatever people write reaches the page as text, or as the little HTML a block allows, never as script: in the
//! admin, on the site, in the feed and in the page's `<head>`.

use app::models::{Category, Menu, MenuItem, MenuItemKind, Post, SiteSettings, Tag, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

/// Signs that markup broke out of where it was put: a script ran, an attribute closed early, or a link runs script...
const ESCAPES: [&str; 9] = [
    "<script>alert",
    "</script><script>",
    "<img src=x onerror",
    "<svg onload",
    "<iframe",
    "onmouseover='alert",
    "href=\"javascript:",
    "src=\"javascript:",
    "href=\"data:",
];

/// A name or title that tries every way out of where a template puts it...
const NAME: &str = r#"Evil </script><script>alert(1)</script> "><img src=x onerror=alert(2)> ' onmouseover='alert(3)"#;

#[track_caller]
fn assert_inert(where_: &str, html: &str) {
    // JSON in a script element (JSON-LD, Inertia's page data) is data: quotes are harmless there, but a `<` could
    // close the element...
    let mut rest = html.to_owned();
    let mut from = 0;
    while let Some(found) = rest[from..].find("<script") {
        let start = from + found;
        let opening_end = start + rest[start..].find('>').expect("the tag closes");
        let opening = &rest[start..opening_end];
        if !opening.contains(r#"type="application/ld+json""#) && !opening.contains(r#"type="application/json""#) {
            from = opening_end;
            continue;
        }
        let end = opening_end + rest[opening_end..].find("</script>").expect("the script ends");
        let json = &rest[opening_end + 1..end];
        assert!(!json.contains('<'), "{where_} puts `<` in JSON in a script: {json}");
        rest.replace_range(start..end + "</script>".len(), "");
        from = start;
    }
    let html = rest.as_str();

    for escape in ESCAPES {
        if let Some(at) = html.find(escape) {
            let start = html.floor_char_boundary(at.saturating_sub(200));
            let end = html.ceil_char_boundary((at + 100).min(html.len()));
            panic!("{where_} lets `{escape}` through:\n{}", &html[start..end]);
        }
    }
}

/// Inline text a block may hold, with every trick that sanitizers have missed...
const VECTORS: [&str; 14] = [
    "<script>alert(1)</script>",
    "<img src=x onerror=alert(1)>",
    "<svg onload=alert(1)>",
    "<iframe src=\"https://example.com\"></iframe>",
    "<form action=\"/admin/logout\"><button>Go</button></form>",
    "<a href=\"javascript:alert(1)\">a</a>",
    "<a href=\" javascript:alert(1)\">b</a>",
    "<a href=\"jav&#x61;script:alert(1)\">c</a>",
    "<a href=\"JaVaScRiPt:alert(1)\">d</a>",
    "<a href=\"data:text/html,<script>alert(1)</script>\">e</a>",
    "<a href=\"https://example.com\" onmouseover=\"alert(1)\" style=\"position:fixed\">f</a>",
    "<noscript><p title=\"</noscript><img src=x onerror=alert(1)>\"></noscript>",
    "<math><mtext><table><mglyph><style><img src=x onerror=alert(1)>",
    "<strong onclick=\"alert(1)\">bold</strong>",
];

fn hostile_document() -> Value {
    let mut blocks: Vec<Value> = VECTORS
        .iter()
        .map(|text| json!({ "type": "paragraph", "data": { "text": text } }))
        .collect();

    blocks.extend([
        json!({ "type": "heading", "data": { "level": 2, "text": "<img src=x onerror=alert(1)>" } }),
        json!({ "type": "quote", "data": { "text": "<script>alert(1)</script>", "citation": "<svg onload=alert(1)>" } }),
        json!({ "type": "list", "data": { "ordered": false, "items": [{ "text": "<iframe src=x>", "items": [] }] } }),
        json!({ "type": "code", "data": { "language": "rust", "code": "</code><script>alert(1)</script>" } }),
        json!({ "type": "image", "data": {
            "url": "/media/a.png",
            "alt": "\"><script>alert(1)</script>",
            "caption": "<img src=x onerror=alert(1)>",
        } }),
        json!({ "type": "classic", "data": { "markdown": concat!(
            "<script>alert(1)</script>\n\n",
            "<img src=x onerror=alert(1)>\n\n",
            "[a](javascript:alert(1)) [b](data:text/html,x) [c](JAVASCRIPT:alert(1))\n\n",
            "![d](javascript:alert(1))\n\n",
            "<a href=\"javascript:alert(1)\">e</a> <iframe src=\"https://example.com\"></iframe>\n\n",
            "<div style=\"position:fixed\" onclick=\"alert(1)\">f</div>\n\n",
            "<svg><script>alert(1)</script></svg>\n",
        ) } }),
    ]);

    json!({ "version": 1, "blocks": blocks })
}

#[laravel::test]
async fn hostile_blocks_render_inert_on_the_site_and_in_the_preview(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;

    app.post("/admin/posts")
        .acting_as(&editor)
        .json(json!({ "title": "Hostile", "slug": "hostile", "content": hostile_document() }))
        .await
        .assert_redirect();
    let post = Post::query().filter(Post::slug.eq("hostile")).first_or_fail().await?;
    app.post(format!("/admin/posts/{}/publication", post.id))
        .acting_as(&editor)
        .form([("publish_at", "")])
        .await
        .assert_redirect();

    let page = app.get("/blog/hostile").await;
    page.assert_ok().assert_see_text("bold");
    assert_inert("the post", &page.text());

    let feed = app.get("/feed").await;
    assert_inert("the feed", &feed.text());

    let preview = app
        .post("/admin/previews")
        .acting_as(&editor)
        .json(json!({ "content": hostile_document() }))
        .await;
    let html = preview.json()["html"].as_str().unwrap().to_owned();
    assert_inert("the preview", &html);

    // What was kept is the harmless part: the link to example.com, without its handler or style...
    assert!(
        html.contains(r#"<a href="https://example.com" rel="noopener noreferrer">f</a>"#),
        "{html}"
    );
    assert!(html.contains("<strong>bold</strong>"), "{html}");

    Ok(())
}

#[laravel::test]
async fn blocks_that_would_run_script_are_refused(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;

    for block in [
        json!({ "type": "image", "data": { "url": "javascript:alert(1)", "alt": "", "caption": "" } }),
        json!({ "type": "image", "data": { "url": "data:image/svg+xml,<svg onload=alert(1)>", "alt": "", "caption": "" } }),
        json!({ "type": "image", "data": { "url": "//evil.example/x.png", "alt": "", "caption": "" } }),
        json!({ "type": "image", "data": { "url": "/media/a.png\" onerror=\"alert(1)", "alt": "", "caption": "" } }),
        json!({ "type": "code", "data": { "language": "\"><script>alert(1)</script>", "code": "" } }),
    ] {
        app.post("/admin/previews")
            .acting_as(&editor)
            .json(json!({ "content": { "version": 1, "blocks": [block] } }))
            .await
            .assert_invalid(&["content"]);
    }

    Ok(())
}

#[laravel::test]
async fn hostile_names_stay_text_everywhere(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory().admin() { name: NAME }).await?;
    SiteSettings {
        name: NAME.to_owned(),
        description: NAME.to_owned(),
        ..SiteSettings::load().await?
    }
    .save()
    .await?;
    let category = create!(Category::factory() { name: NAME, slug: "evil" }).await?;
    let tag = create!(Tag::factory() { name: NAME, slug: "evil-tag" }).await?;
    let post = create!(Post::factory().published() {
        author: &admin,
        title: NAME,
        slug: "evil-post",
        excerpt: NAME,
    })
    .await?;
    post.categories().attach([category.id]).await?;
    post.tags().attach([tag.id]).await?;
    let menu = create!(Menu::factory() { name: NAME, location: "primary" }).await?;
    create!(MenuItem {
        menu_id: menu.id,
        position: 0,
        kind: MenuItemKind::Custom,
        url: "/about",
        label: NAME,
    })
    .await?;

    for path in [
        "/",
        "/blog/evil-post",
        "/category/evil",
        "/tag/evil-tag",
        "/search?q=Evil",
        "/feed",
        "/sitemap.xml",
        "/no-such-page",
    ] {
        assert_inert(path, &app.get(path).await.text());
    }

    for path in [
        "/admin".to_owned(),
        "/admin/posts".to_owned(),
        format!("/admin/posts/{}/edit", post.id),
        "/admin/categories".to_owned(),
        format!("/admin/categories/{}/edit", category.id),
        "/admin/tags".to_owned(),
        "/admin/users".to_owned(),
        format!("/admin/users/{}/edit", admin.id),
        "/admin/profile".to_owned(),
        "/admin/menus".to_owned(),
        format!("/admin/menus/{}/edit", menu.id),
        "/admin/settings".to_owned(),
        "/admin/activity".to_owned(),
    ] {
        let response = app.get(&path).acting_as(&admin).await;
        response.assert_ok();
        assert_inert(&path, &response.text());
    }

    Ok(())
}

#[laravel::test]
async fn a_search_for_markup_is_shown_as_text(app: Application) {
    let page = app
        .get("/search?q=%3C%2Fscript%3E%3Cscript%3Ealert(1)%3C%2Fscript%3E%22%3E%3Cimg%20src%3Dx%20onerror%3Dalert(2)%3E")
        .await;

    page.assert_ok();
    assert_inert("the search page", &page.text());
}

/// Trusted HTML is rare and reviewed: `|safe` only on the icons' fixed SVG paths, `Html::raw` only on what
/// `blocks::render` cleaned (directly or through the `content.render` hook, which cleans what handlers return) and
/// the QR code's SVG, `from_safe_string` only on hook output `support::hooks` cleaned, and never `tojson`, which
/// doesn't escape quotes in an attribute...
#[laravel::test]
async fn trusted_html_stays_in_its_known_places() {
    let mut files = Vec::new();
    collect(std::path::Path::new("resources/views"), "html", &mut files);
    collect(std::path::Path::new("themes"), "html", &mut files);
    for file in &files {
        let source = std::fs::read_to_string(file).unwrap().replace(' ', "");
        let name = file.display().to_string();

        assert!(!source.contains("tojson"), "{name} uses tojson; use |js");
        if source.contains("|safe") {
            assert!(
                name.ends_with("admin/components/icons.html"),
                "{name} marks something as |safe"
            );
        }
    }

    let mut sources = Vec::new();
    collect(std::path::Path::new("src"), "rs", &mut sources);
    for source in sources {
        let code = std::fs::read_to_string(&source).unwrap();
        let name = source.display().to_string();
        if code.contains("from_safe_string(") {
            assert!(
                name.ends_with("support/hooks/mod.rs"),
                "{name} marks a template value as safe"
            );
        }
        for (at, _) in code.match_indices("Html::raw(") {
            let argument = &code[at + "Html::raw(".len()..];
            assert!(
                argument.starts_with("blocks::render(")
                    || argument.starts_with("hooks::render_content(")
                    || name.ends_with("admin/profile_two_factor.rs"),
                "{name} trusts HTML that isn't from blocks::render or hooks::render_content: {}",
                argument.lines().next().unwrap_or_default(),
            );
        }
    }
}

fn collect(directory: &std::path::Path, extension: &str, files: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, extension, files);
        } else if path.extension().is_some_and(|found| found == extension) {
            files.push(path);
        }
    }
}
