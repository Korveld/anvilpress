use app::models::{Category, Menu, MenuItem, MenuItemKind, Page, Post, Tag};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

async fn item(
    menu: &Menu,
    parent: Option<&MenuItem>,
    position: i32,
    kind: MenuItemKind,
    target_id: Option<u64>,
    url: Option<&str>,
    label: &str,
) -> laravel::Result<MenuItem> {
    create!(MenuItem {
        menu_id: menu.id,
        parent_id: parent.map(|parent| parent.id),
        position: position,
        kind: kind,
        target_id: target_id,
        url: url,
        label: label,
    })
    .await
}

async fn primary() -> laravel::Result<Menu> {
    Menu::factory()
        .state(|menu, _| menu.name("Header").location("primary"))
        .create()
        .await
}

#[laravel::test]
async fn the_primary_menu_shows_in_the_header(app: Application) -> laravel::Result<()> {
    let menu = primary().await?;
    let company = Page::factory()
        .published()
        .state(|page, _| page.title("Company").slug("company"))
        .create()
        .await?;
    let team = Page::factory()
        .published()
        .for_(Page::parent, &company)
        .state(|page, _| page.title("Team").slug("team"))
        .create()
        .await?;
    let post = Post::factory()
        .published()
        .state(|post, _| post.title("Launch").slug("launch"))
        .create()
        .await?;
    let news = Category::factory()
        .state(|category, _| category.name("News").slug("news"))
        .create()
        .await?;
    let rust = Tag::factory()
        .state(|tag, _| tag.name("rust").slug("rust"))
        .create()
        .await?;

    let about = item(&menu, None, 0, MenuItemKind::Page, Some(company.id), None, "About us").await?;
    item(&menu, Some(&about), 0, MenuItemKind::Page, Some(team.id), None, "").await?;
    item(&menu, None, 1, MenuItemKind::Post, Some(post.id), None, "").await?;
    item(&menu, None, 2, MenuItemKind::Category, Some(news.id), None, "").await?;
    item(&menu, None, 3, MenuItemKind::Tag, Some(rust.id), None, "#rust").await?;
    item(
        &menu,
        None,
        4,
        MenuItemKind::Custom,
        None,
        Some("mailto:hi@example.com"),
        "Write to us",
    )
    .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see_html(r#"<nav class="site-nav" aria-label="Main">"#)
        .assert_see_html(r#"<button class="site-nav-toggle" type="button" aria-expanded="false" aria-controls="site-nav-menu" hidden>Menu</button>"#)
        .assert_see_in_order(&["About us", "Team", "Launch", "News", "#rust", "Write to us"])
        .assert_see_html(r#"<a href="http://localhost:8000/company">About us</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/company/team">Team</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/blog/launch">Launch</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/category/news">News</a>"#)
        .assert_see_html(r#"<a href="http://localhost:8000/tag/rust">#rust</a>"#)
        .assert_see_html(r#"<a href="mailto:hi@example.com">Write to us</a>"#)
        .assert_see_html(r#"<script src="http://localhost:8000/themes/anvil/navigation.js?v="#);

    app.get("/company/team")
        .await
        .assert_ok()
        .assert_see_html(r#"<li class="is-current">"#)
        .assert_see_html(r#"<a href="http://localhost:8000/company/team" aria-current="page">Team</a>"#)
        .assert_dont_see_html(r#"<a href="http://localhost:8000/company" aria-current="page">"#);

    Ok(())
}

#[laravel::test]
async fn items_the_site_doesnt_show_are_left_out(app: Application) -> laravel::Result<()> {
    let menu = primary().await?;
    let draft = Page::factory()
        .state(|page, _| page.title("Draft page").slug("draft"))
        .create()
        .await?;
    let under_draft = Page::factory()
        .published()
        .for_(Page::parent, &draft)
        .state(|page, _| page.title("Under the draft"))
        .create()
        .await?;
    let binned = Post::factory()
        .published()
        .state(|post, _| post.title("Binned post").deleted_at(laravel::now()))
        .create()
        .await?;
    let scheduled = Post::factory()
        .scheduled()
        .state(|post, _| post.title("Scheduled post"))
        .create()
        .await?;
    let gone = Category::factory()
        .state(|category, _| category.name("Gone"))
        .create()
        .await?;
    let gone_id = gone.id;
    gone.delete().await?;
    let shown = Page::factory()
        .published()
        .state(|page, _| page.title("Shown page").slug("shown"))
        .create()
        .await?;

    let hidden_parent = item(&menu, None, 0, MenuItemKind::Page, Some(draft.id), None, "").await?;
    item(
        &menu,
        Some(&hidden_parent),
        0,
        MenuItemKind::Custom,
        None,
        Some("/child"),
        "Child of a draft",
    )
    .await?;
    item(&menu, None, 1, MenuItemKind::Page, Some(under_draft.id), None, "").await?;
    item(&menu, None, 2, MenuItemKind::Post, Some(binned.id), None, "").await?;
    item(&menu, None, 3, MenuItemKind::Post, Some(scheduled.id), None, "").await?;
    item(&menu, None, 4, MenuItemKind::Category, Some(gone_id), None, "Gone").await?;
    item(&menu, None, 5, MenuItemKind::Page, Some(shown.id), None, "").await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_see("Shown page")
        .assert_dont_see("Draft page")
        .assert_dont_see("Child of a draft")
        .assert_dont_see("Under the draft")
        .assert_dont_see("Binned post")
        .assert_dont_see("Scheduled post")
        .assert_dont_see(">Gone<");

    Ok(())
}

#[laravel::test]
async fn menu_addresses_follow_their_targets(app: Application) -> laravel::Result<()> {
    let menu = primary().await?;
    let mut page = Page::factory()
        .published()
        .state(|page, _| page.title("Contact").slug("contact"))
        .create()
        .await?;
    item(&menu, None, 0, MenuItemKind::Page, Some(page.id), None, "").await?;

    update!(page {
        slug: "write-to-us",
        title: "Write to us"
    })
    .await?;

    app.get("/")
        .await
        .assert_see_html(r#"<a href="http://localhost:8000/write-to-us">Write to us</a>"#);

    Ok(())
}

#[laravel::test]
async fn labels_and_links_are_escaped(app: Application) -> laravel::Result<()> {
    let menu = primary().await?;
    item(
        &menu,
        None,
        0,
        MenuItemKind::Custom,
        None,
        Some(r#"/search?q="><script>alert(1)</script>"#),
        "<img src=x onerror=alert(2)>",
    )
    .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_dont_see_html("<script>alert(1)</script>")
        .assert_dont_see_html("<img src=x")
        .assert_see_html("&lt;img src=x onerror=alert(2)&gt;");

    Ok(())
}

#[laravel::test]
async fn no_menu_no_navigation(app: Application) -> laravel::Result<()> {
    let sidebar = Menu::factory()
        .state(|menu, _| menu.name("Elsewhere").location("sidebar"))
        .create()
        .await?;
    item(
        &sidebar,
        None,
        0,
        MenuItemKind::Custom,
        None,
        Some("/x"),
        "Not in this theme",
    )
    .await?;

    app.get("/")
        .await
        .assert_ok()
        .assert_dont_see_html(r#"class="site-nav""#)
        .assert_dont_see("Not in this theme");

    Ok(())
}

#[laravel::test]
async fn missing_pages_show_the_menu_too(app: Application) -> laravel::Result<()> {
    let menu = primary().await?;
    item(
        &menu,
        None,
        0,
        MenuItemKind::Custom,
        None,
        Some("/somewhere"),
        "Somewhere",
    )
    .await?;

    app.get("/no-such-page")
        .await
        .assert_not_found()
        .assert_see_html(r#"<a href="http://localhost:8000/somewhere">Somewhere</a>"#);
    app.get("/admin/login").await.assert_ok().assert_dont_see("Somewhere");

    Ok(())
}
