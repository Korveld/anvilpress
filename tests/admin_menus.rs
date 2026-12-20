use app::models::{Category, Menu, MenuItem, MenuItemKind, Page, Post, User};
use laravel::testing::prelude::*;
use serde_json::json;

fn form<'a>(name: &'a str, location: &'a str, items: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![("name", name), ("location", location), ("items", items)]
}

#[laravel::test]
async fn guests_cannot_reach_the_menus(app: Application) -> laravel::Result<()> {
    let menu = Menu::factory().create().await?;

    app.get("/admin/menus").await.assert_redirect_to("/admin/login");
    app.get(format!("/admin/menus/{}/edit", menu.id))
        .await
        .assert_redirect_to("/admin/login");

    Ok(())
}

#[laravel::test]
async fn only_admins_manage_menus(app: Application) -> laravel::Result<()> {
    let menu = Menu::factory().state(|menu, _| menu.name("Header")).create().await?;

    for user in [
        User::factory().editor().create().await?,
        User::factory().create().await?,
    ] {
        app.get("/admin/menus").acting_as(&user).await.assert_forbidden();
        app.post("/admin/menus")
            .acting_as(&user)
            .form([("name", "Mine")])
            .await
            .assert_forbidden();
        app.get(format!("/admin/menus/{}/edit", menu.id))
            .acting_as(&user)
            .await
            .assert_forbidden();
        app.put(format!("/admin/menus/{}", menu.id))
            .acting_as(&user)
            .form(form("Taken", "", "[]"))
            .await
            .assert_forbidden();
        app.delete(format!("/admin/menus/{}", menu.id))
            .acting_as(&user)
            .await
            .assert_forbidden();
        app.get("/admin")
            .acting_as(&user)
            .await
            .assert_dont_see_html(r#"/admin/menus""#);
    }

    assert_eq!(Menu::find_or_fail(menu.id).await?.name, "Header");
    assert_eq!(Menu::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn admins_create_list_and_delete_menus(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get("/admin/menus")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.menus.index")
        .assert_see("No menus yet.");

    let response = app
        .post("/admin/menus")
        .acting_as(&admin)
        .form([("name", "Header")])
        .await;
    let menu = Menu::query().first().await?.expect("the menu was created");
    response.assert_redirect_to(format!("/admin/menus/{}/edit", menu.id));

    app.get("/admin/menus")
        .acting_as(&admin)
        .await
        .assert_see("Header")
        .assert_see("Nowhere yet");
    app.get(format!("/admin/menus/{}/edit", menu.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.menus.edit")
        .assert_see("Primary menu");

    app.delete(format!("/admin/menus/{}", menu.id))
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/menus");
    assert_eq!(Menu::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_editor_saves_the_order_and_nesting(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let menu = Menu::factory().create().await?;
    let about = Page::factory().published().create().await?;
    let post = Post::factory().published().create().await?;
    let news = Category::factory().create().await?;

    let items = json!([
        { "kind": "page", "target_id": about.id, "label": "", "depth": 0 },
        { "kind": "post", "target_id": post.id, "label": "Our story", "depth": 1 },
        { "kind": "custom", "url": "https://example.com/team", "label": "Team", "depth": 2 },
        { "kind": "category", "target_id": news.id, "label": "", "depth": 0 },
        { "kind": "custom", "url": "mailto:hi@example.com", "label": "Write to us", "depth": 0 },
    ])
    .to_string();

    app.put(format!("/admin/menus/{}", menu.id))
        .acting_as(&admin)
        .form(form("Header", "primary", &items))
        .await
        .assert_redirect_to(format!("/admin/menus/{}/edit", menu.id))
        .assert_session_has("status", "Menu saved.");

    let menu = Menu::find_or_fail(menu.id).await?;
    assert_eq!(menu.name, "Header");
    assert_eq!(menu.location.as_deref(), Some("primary"));

    let saved = MenuItem::query()
        .filter(MenuItem::menu_id.eq(menu.id))
        .order_by(MenuItem::id)
        .get()
        .await?;
    assert_eq!(saved.len(), 5);
    assert_eq!(
        (saved[0].parent_id, saved[0].position, saved[0].kind),
        (None, 0, MenuItemKind::Page)
    );
    assert_eq!((saved[1].parent_id, saved[1].position), (Some(saved[0].id), 0));
    assert_eq!(saved[1].label, "Our story");
    assert_eq!(
        (saved[2].parent_id, saved[2].url.as_deref()),
        (Some(saved[1].id), Some("https://example.com/team"))
    );
    assert_eq!((saved[3].parent_id, saved[3].position), (None, 1));
    assert_eq!((saved[4].parent_id, saved[4].position), (None, 2));

    app.get(format!("/admin/menus/{}/edit", menu.id))
        .acting_as(&admin)
        .await
        .assert_view_has("items.1.depth", 1)
        .assert_view_has("items.2.depth", 2)
        .assert_view_has("items.2.title", "https://example.com/team");

    app.put(format!("/admin/menus/{}", menu.id))
        .acting_as(&admin)
        .form(form("Header", "primary", "[]"))
        .await
        .assert_redirect_to(format!("/admin/menus/{}/edit", menu.id));
    assert_eq!(MenuItem::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn broken_items_are_refused(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let menu = Menu::factory().create().await?;
    let page = Page::factory().create().await?;
    let page_id = page.id;
    page.delete().await?;

    for items in [
        "not json".to_owned(),
        json!([{ "kind": "custom", "url": "/a", "label": "A", "depth": 1 }]).to_string(),
        json!([
            { "kind": "custom", "url": "/a", "label": "A", "depth": 0 },
            { "kind": "custom", "url": "/b", "label": "B", "depth": 1 },
            { "kind": "custom", "url": "/c", "label": "C", "depth": 2 },
            { "kind": "custom", "url": "/d", "label": "D", "depth": 3 },
        ])
        .to_string(),
        json!([{ "kind": "custom", "url": "javascript:alert(1)", "label": "X", "depth": 0 }]).to_string(),
        json!([{ "kind": "custom", "url": "JavaScript:alert(1)", "label": "X", "depth": 0 }]).to_string(),
        json!([{ "kind": "custom", "url": "//evil.example", "label": "X", "depth": 0 }]).to_string(),
        json!([{ "kind": "custom", "url": "data:text/html,x", "label": "X", "depth": 0 }]).to_string(),
        json!([{ "kind": "custom", "url": "https://example.com", "label": "", "depth": 0 }]).to_string(),
        json!([{ "kind": "custom", "url": "/a", "label": "x".repeat(101), "depth": 0 }]).to_string(),
        json!([{ "kind": "page", "target_id": page_id, "label": "", "depth": 0 }]).to_string(),
        json!([{ "kind": "widget", "target_id": 1, "label": "", "depth": 0 }]).to_string(),
    ] {
        app.put(format!("/admin/menus/{}", menu.id))
            .acting_as(&admin)
            .form(form("Header", "", &items))
            .await
            .assert_invalid(&["items"]);
    }

    app.put(format!("/admin/menus/{}", menu.id))
        .acting_as(&admin)
        .form(form("Header", "sidebar", "[]"))
        .await
        .assert_invalid(&["location"]);

    assert_eq!(MenuItem::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_location_shows_one_menu(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let old = Menu::factory()
        .state(|menu, _| menu.name("Old").location("primary"))
        .create()
        .await?;
    let new = Menu::factory().create().await?;

    app.put(format!("/admin/menus/{}", new.id))
        .acting_as(&admin)
        .form(form("New", "primary", "[]"))
        .await
        .assert_redirect_to(format!("/admin/menus/{}/edit", new.id));

    assert_eq!(Menu::find_or_fail(new.id).await?.location.as_deref(), Some("primary"));
    assert_eq!(Menu::find_or_fail(old.id).await?.location, None);

    Ok(())
}
