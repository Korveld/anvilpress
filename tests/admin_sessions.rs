use app::models::User;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_are_sent_to_the_login_page(app: Application) {
    for path in ["/admin", "/admin/styleguide"] {
        app.get(path).await.assert_redirect_to("/admin/login");
    }
}

#[laravel::test]
async fn the_login_page_renders(app: Application) {
    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_view_is("admin.sessions.create")
        .assert_see_text("Sign in to the admin panel");
}

#[laravel::test]
async fn signed_in_users_skip_the_login_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/admin/login")
        .acting_as(&user)
        .await
        .assert_redirect_to("/admin");

    Ok(())
}

#[laravel::test]
async fn users_can_sign_in(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    let response = app
        .post("/admin/login")
        .form([("email", "Jane@Example.com"), ("password", "correct-horse")])
        .await;

    response
        .assert_redirect_to("/admin")
        .assert_authenticated_as(&user)
        .assert_cookie_missing("remember_web");

    app.get("/admin")
        .with_cookies_from(&response)
        .await
        .assert_ok()
        .assert_see_text(&user.name);

    Ok(())
}

#[laravel::test]
async fn signing_in_returns_to_the_page_the_guest_wanted(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    let visit = app.get("/admin/styleguide").await;
    visit.assert_redirect_to("/admin/login");

    app.post("/admin/login")
        .with_cookies_from(&visit)
        .form([("email", "jane@example.com"), ("password", "correct-horse")])
        .await
        .assert_redirect_to("/admin/styleguide");

    Ok(())
}

#[laravel::test]
async fn remember_me_keeps_the_user_signed_in(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    app.post("/admin/login")
        .form([
            ("email", "jane@example.com"),
            ("password", "correct-horse"),
            ("remember", "0"),
            ("remember", "1"),
        ])
        .await
        .assert_redirect_to("/admin")
        .assert_cookie_present("remember_web");

    Ok(())
}

#[laravel::test]
async fn an_unticked_remember_me_sets_no_cookie(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    app.post("/admin/login")
        .form([
            ("email", "jane@example.com"),
            ("password", "correct-horse"),
            ("remember", "0"),
        ])
        .await
        .assert_redirect_to("/admin")
        .assert_cookie_missing("remember_web");

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_is_rejected(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    app.post("/admin/login")
        .form([("email", "jane@example.com"), ("password", "wrong-horse")])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn login_attempts_are_throttled(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    for _ in 0..5 {
        app.post("/admin/login")
            .form([("email", "jane@example.com"), ("password", "wrong-horse")])
            .await
            .assert_guest();
    }

    app.post("/admin/login")
        .form([("email", "jane@example.com"), ("password", "correct-horse")])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

/// Fails to sign in as `email` from a new address each time, so only the account lock can stop the guesses...
async fn fail_from_many_addresses(app: &Application, email: &str, times: u8) {
    for n in 0..times {
        app.post("/admin/login")
            .with_ip([203, 0, 113, n])
            .form([("email", email), ("password", "wrong-horse")])
            .await
            .assert_guest();
    }
}

#[laravel::test]
async fn ten_failures_from_any_address_lock_the_account(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    fail_from_many_addresses(&app, "jane@example.com", 10).await;

    app.post("/admin/login")
        .with_ip([198, 51, 100, 1])
        .form([("email", "JANE@example.com"), ("password", "correct-horse")])
        .await
        .assert_invalid_messages(&[(
            "email",
            "Too many failed sign-ins for this account. Try again in 6 minutes.",
        )])
        .assert_guest();

    app.travel(6.minutes());

    app.post("/admin/login")
        .with_ip([198, 51, 100, 1])
        .form([("email", "jane@example.com"), ("password", "correct-horse")])
        .await
        .assert_redirect_to("/admin")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn addresses_without_an_account_lock_the_same_way(app: Application) {
    fail_from_many_addresses(&app, "nobody@example.com", 10).await;

    app.post("/admin/login")
        .with_ip([198, 51, 100, 1])
        .form([("email", "nobody@example.com"), ("password", "anything")])
        .await
        .assert_invalid_messages(&[("email", "Too many failed sign-ins for this account.")]);
}

#[laravel::test]
async fn signing_in_forgets_earlier_failures(app: Application) -> laravel::Result<()> {
    create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;

    for _ in 0..2 {
        fail_from_many_addresses(&app, "jane@example.com", 9).await;

        app.post("/admin/login")
            .with_ip([198, 51, 100, 1])
            .form([("email", "jane@example.com"), ("password", "correct-horse")])
            .await
            .assert_redirect_to("/admin");
    }

    Ok(())
}

#[laravel::test]
async fn users_can_sign_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/admin/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/admin/login")
        .assert_session_has("status", "You have been signed out.")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn every_role_reaches_the_dashboard(app: Application) -> laravel::Result<()> {
    for user in [
        User::factory().admin().create().await?,
        User::factory().editor().create().await?,
        User::factory().create().await?,
    ] {
        app.get("/admin")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_see_text(&user.name);
    }

    Ok(())
}
