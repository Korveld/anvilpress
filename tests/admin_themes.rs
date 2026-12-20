use app::models::{SiteSettings, User};
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_cannot_reach_the_themes(app: Application) {
    app.get("/admin/themes").await.assert_redirect_to("/admin/login");
    app.post("/admin/themes/plain/activation")
        .await
        .assert_redirect_to("/admin/login");
}

#[laravel::test]
async fn only_admins_manage_themes(app: Application) -> laravel::Result<()> {
    for user in [
        User::factory().editor().create().await?,
        User::factory().create().await?,
    ] {
        app.get("/admin/themes").acting_as(&user).await.assert_forbidden();
        app.post("/admin/themes/plain/activation")
            .acting_as(&user)
            .await
            .assert_forbidden();
        app.get("/admin/themes/plain/screenshot")
            .acting_as(&user)
            .await
            .assert_forbidden();
        app.get("/admin")
            .acting_as(&user)
            .await
            .assert_dont_see_html(r#"/admin/themes""#);
    }

    assert_eq!(SiteSettings::load().await?.theme, "anvil");

    Ok(())
}

#[laravel::test]
async fn admins_see_the_installed_themes_and_the_broken_ones(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_see_html(r#"/admin/themes""#);
    app.get("/admin/themes")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.themes.index")
        .assert_view_has("active", "anvil")
        .assert_view_has("installed.0.slug", "anvil")
        .assert_see("Anvil")
        .assert_see("Active")
        .assert_see("Primary menu")
        .assert_see("Plain")
        .assert_see("A theme for the tests: an index and little else.")
        .assert_see_html("/admin/themes/plain/screenshot")
        .assert_see_html("/admin/themes/plain/activation")
        .assert_dont_see_html("/admin/themes/anvil/activation")
        .assert_see("3 folders aren't themes")
        .assert_see("theme.toml is invalid")
        .assert_see("views/index.html is missing: every theme needs it")
        .assert_see("isn't a theme slug");

    Ok(())
}

#[laravel::test]
async fn activating_a_theme_changes_the_site(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.post("/admin/themes/plain/activation")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/themes")
        .assert_session_has("status", "Plain is now the active theme.");

    assert_eq!(SiteSettings::load().await?.theme, "plain");
    app.get("/").await.assert_view_is("plain::index");
    app.get("/admin/themes")
        .acting_as(&admin)
        .await
        .assert_view_has("active", "plain")
        .assert_view_has("installed.0.slug", "plain")
        .assert_see_html("/admin/themes/anvil/activation");

    Ok(())
}

#[laravel::test]
async fn unknown_and_broken_themes_cannot_be_activated(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    for slug in ["missing", "no-index", "broken-manifest"] {
        app.post(format!("/admin/themes/{slug}/activation"))
            .acting_as(&admin)
            .await
            .assert_not_found();
    }

    assert_eq!(SiteSettings::load().await?.theme, "anvil");

    Ok(())
}

#[laravel::test]
async fn screenshots_are_shown_to_admins(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get("/admin/themes/plain/screenshot")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");
    app.get("/admin/themes/anvil/screenshot")
        .acting_as(&admin)
        .await
        .assert_ok();
    app.get("/admin/themes/missing/screenshot")
        .acting_as(&admin)
        .await
        .assert_not_found();

    Ok(())
}
