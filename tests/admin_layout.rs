use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_dashboard_renders_in_the_admin_layout(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_view_is("admin.dashboard")
        .assert_see_html(r#"<meta name="csrf-token""#)
        .assert_see_html(r#"aria-current="page""#)
        .assert_see_text("Dashboard")
        .assert_see_text(concat!("v", env!("CARGO_PKG_VERSION")));

    Ok(())
}

#[laravel::test]
async fn the_styleguide_shows_every_component(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin/styleguide")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_view_is("admin.styleguide")
        .assert_see_text("Colours")
        .assert_see_text("Buttons")
        .assert_see_text("Form fields")
        .assert_see_text("The slug may only contain letters, numbers and dashes.")
        .assert_see_text("Table and pagination")
        .assert_see_text("Delete this post?")
        .assert_see_text("What plugins describe")
        .assert_see_text("No subscribers yet.")
        .assert_see_text("Weather couldn't fill this card.")
        .assert_see_text("Saved. Leave it empty to keep it.")
        .assert_see_html(r#"aria-current="page""#);

    Ok(())
}

#[laravel::test]
async fn the_styleguide_serves_an_htmx_fragment(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin/styleguide?fragment=server_time")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_text("Rendered at")
        .assert_dont_see_html("<html");

    Ok(())
}
