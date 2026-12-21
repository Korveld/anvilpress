use app::models::{Activity, User};
use app::support::two_factor;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use totp_rs::{Builder, Secret};

const SECRET: &str = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";

/// The code an authenticator app shows for `secret` right now, or `steps` time steps from now...
fn code(secret: &str, steps: i64) -> String {
    let totp = Builder::new()
        .with_secret(Secret::try_from_base32(secret).unwrap())
        .build()
        .unwrap();
    let now = laravel::now().timestamp().as_second() + steps * 30;

    totp.generate(u64::try_from(now).unwrap()).to_string()
}

async fn user_with_two_factor() -> laravel::Result<User> {
    let mut user = create!(User::factory() { email: "jane@example.com", password: "correct-horse" }).await?;
    update!(user {
        two_factor_secret: SECRET,
        two_factor_recovery_codes: vec!["aaaaa-bbbbb".to_owned(), "ccccc-ddddd".to_owned()],
        two_factor_confirmed_at: laravel::now(),
    })
    .await?;

    Ok(user)
}

async fn sign_in_with_password(app: &Application, remember: bool) -> TestResponse {
    let response = app
        .post("/admin/login")
        .form([
            ("email", "jane@example.com"),
            ("password", "correct-horse"),
            ("remember", if remember { "1" } else { "0" }),
        ])
        .await;
    response
        .assert_redirect_to("/admin/two-factor-challenge")
        .assert_guest();

    response
}

async fn last_action() -> laravel::Result<String> {
    Ok(Activity::query()
        .order_by(Activity::id.desc())
        .first_or_fail()
        .await?
        .action)
}

#[laravel::test]
async fn users_set_up_two_factor_with_a_code_from_their_app(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.get("/admin/profile")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_see_text("Two-factor sign-in")
        .assert_see_text("Set up");
    app.get("/admin/profile/two-factor")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_view_is("admin.two_factor.show")
        .assert_see_text("Set up two-factor sign-in");

    app.post("/admin/profile/two-factor")
        .acting_as(&author)
        .await
        .assert_redirect_to("/admin/profile/two-factor");

    let author = User::find_or_fail(author.id).await?;
    let secret = author
        .two_factor_secret
        .as_deref()
        .expect("setup stores a secret")
        .to_owned();
    assert!(!author.has_two_factor());

    app.get("/admin/profile/two-factor")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_see_html(r#"aria-label="QR code for your authenticator app"><svg"#)
        .assert_see_text(&two_factor::grouped(&secret));

    app.post("/admin/profile/two-factor/confirmation")
        .acting_as(&author)
        .form([("code", "000000")])
        .await
        .assert_invalid(&["code"]);
    assert!(!User::find_or_fail(author.id).await?.has_two_factor());

    let response = app
        .post("/admin/profile/two-factor/confirmation")
        .acting_as(&author)
        .form([("code", code(&secret, 0).as_str())])
        .await;
    response
        .assert_redirect_to("/admin/profile/two-factor")
        .assert_session_has("status", "Two-factor sign-in is on.");

    let author = User::find_or_fail(author.id).await?;
    assert!(author.has_two_factor());
    let codes = author.two_factor_recovery_codes.as_deref().unwrap().clone();
    assert_eq!(codes.len(), two_factor::RECOVERY_CODES);
    assert_eq!(last_action().await?, "user.two_factor_enabled");

    // The codes are shown once, right after; the key is never shown again...
    app.get("/admin/profile/two-factor")
        .acting_as(&author)
        .with_session(json!({ "recovery_codes": codes }))
        .await
        .assert_see_text(&codes[0])
        .assert_dont_see_text(&two_factor::grouped(&secret))
        .assert_dont_see_html("QR code for your authenticator app");

    Ok(())
}

#[laravel::test]
async fn signing_in_takes_a_code_after_the_password(app: Application) -> laravel::Result<()> {
    let user = user_with_two_factor().await?;

    let password = sign_in_with_password(&app, false).await;

    app.get("/admin")
        .with_cookies_from(&password)
        .await
        .assert_redirect_to("/admin/login");
    app.get("/admin/two-factor-challenge")
        .with_cookies_from(&password)
        .await
        .assert_ok()
        .assert_view_is("admin.two_factor_challenges.create");

    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&password)
        .form([("code", "123456")])
        .await
        .assert_invalid(&["code"])
        .assert_guest();
    assert_eq!(last_action().await?, "login.two_factor_failed");

    let signed_in = app
        .post("/admin/two-factor-challenge")
        .with_cookies_from(&password)
        .form([("code", code(SECRET, 0).as_str())])
        .await;
    signed_in
        .assert_redirect_to("/admin")
        .assert_authenticated_as(&user)
        .assert_cookie_missing("remember_web");
    assert_eq!(last_action().await?, "login.succeeded");

    Ok(())
}

#[laravel::test]
async fn a_code_is_accepted_only_once(app: Application) -> laravel::Result<()> {
    user_with_two_factor().await?;
    let used = code(SECRET, 0);

    let first = sign_in_with_password(&app, false).await;
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&first)
        .form([("code", used.as_str())])
        .await
        .assert_redirect_to("/admin");

    let second = sign_in_with_password(&app, false).await;
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&second)
        .form([("code", used.as_str())])
        .await
        .assert_invalid(&["code"])
        .assert_guest();

    // An earlier step than the one used is no good either; the next one is...
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&second)
        .form([("code", code(SECRET, -1).as_str())])
        .await
        .assert_invalid(&["code"]);
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&second)
        .form([("code", code(SECRET, 1).as_str())])
        .await
        .assert_redirect_to("/admin");

    Ok(())
}

#[laravel::test]
async fn a_recovery_code_signs_in_once(app: Application) -> laravel::Result<()> {
    let user = user_with_two_factor().await?;

    let password = sign_in_with_password(&app, true).await;
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&password)
        .form([("code", " AAAAA-bbbbb ")])
        .await
        .assert_redirect_to("/admin")
        .assert_authenticated_as(&user)
        .assert_cookie_present("remember_web");

    let user = User::find_or_fail(user.id).await?;
    assert_eq!(
        user.two_factor_recovery_codes.as_deref().unwrap(),
        &vec!["ccccc-ddddd".to_owned()]
    );
    let used = Activity::query()
        .filter(Activity::action.eq("login.recovery_code_used"))
        .first_or_fail()
        .await?;
    assert_eq!(used.user_id, Some(user.id));
    assert_eq!(used.details, json!({ "remaining": 1 }));

    let again = sign_in_with_password(&app, false).await;
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&again)
        .form([("code", "aaaaa-bbbbb")])
        .await
        .assert_invalid(&["code"]);

    Ok(())
}

#[laravel::test]
async fn the_challenge_needs_a_recent_right_password(app: Application) -> laravel::Result<()> {
    user_with_two_factor().await?;

    app.get("/admin/two-factor-challenge")
        .await
        .assert_redirect_to("/admin/login");
    app.post("/admin/two-factor-challenge")
        .form([("code", code(SECRET, 0).as_str())])
        .await
        .assert_redirect_to("/admin/login")
        .assert_guest();

    app.post("/admin/login")
        .form([("email", "jane@example.com"), ("password", "wrong-horse")])
        .await
        .assert_invalid(&["email"]);
    assert_eq!(last_action().await?, "login.failed");

    let password = sign_in_with_password(&app, false).await;
    app.travel(11.minutes());
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&password)
        .form([("code", code(SECRET, 0).as_str())])
        .await
        .assert_redirect_to("/admin/login")
        .assert_session_has("status", "Your sign-in timed out. Enter your password again.")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn wrong_codes_are_throttled_and_lock_the_account(app: Application) -> laravel::Result<()> {
    user_with_two_factor().await?;

    let password = sign_in_with_password(&app, false).await;
    for _ in 0..5 {
        app.post("/admin/two-factor-challenge")
            .with_cookies_from(&password)
            .form([("code", "000000")])
            .await
            .assert_invalid_messages(&[("code", "This code isn't right.")]);
    }
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&password)
        .form([("code", code(SECRET, 0).as_str())])
        .await
        .assert_invalid_messages(&[("code", "Too many codes.")])
        .assert_guest();

    // Five more wrong codes after the throttle lets up make ten failures, which lock the account...
    app.travel(2.minutes());
    let password = sign_in_with_password(&app, false).await;
    for _ in 0..5 {
        app.post("/admin/two-factor-challenge")
            .with_cookies_from(&password)
            .form([("code", "000000")])
            .await;
    }
    app.post("/admin/two-factor-challenge")
        .with_cookies_from(&password)
        .form([("code", code(SECRET, 0).as_str())])
        .await
        .assert_redirect_to("/admin/login")
        .assert_guest();

    app.post("/admin/login")
        .form([("email", "jane@example.com"), ("password", "correct-horse")])
        .await
        .assert_invalid_messages(&[("email", "Too many failed sign-ins for this account.")]);

    Ok(())
}

#[laravel::test]
async fn new_recovery_codes_need_the_password_and_replace_the_old(app: Application) -> laravel::Result<()> {
    let user = user_with_two_factor().await?;

    app.post("/admin/profile/two-factor/recovery-codes")
        .acting_as(&user)
        .form([("password", "wrong-horse")])
        .await
        .assert_invalid_in("recovery_codes", &["password"]);

    app.post("/admin/profile/two-factor/recovery-codes")
        .acting_as(&user)
        .form([("password", "correct-horse")])
        .await
        .assert_redirect_to("/admin/profile/two-factor")
        .assert_session_present("recovery_codes");

    let codes = User::find_or_fail(user.id).await?.two_factor_recovery_codes.unwrap();
    assert_eq!(codes.len(), two_factor::RECOVERY_CODES);
    assert!(!codes.contains(&"aaaaa-bbbbb".to_owned()));
    assert_eq!(last_action().await?, "user.recovery_codes_regenerated");

    Ok(())
}

#[laravel::test]
async fn turning_two_factor_off_needs_the_password(app: Application) -> laravel::Result<()> {
    let user = user_with_two_factor().await?;

    app.get("/admin/profile/two-factor")
        .acting_as(&user)
        .await
        .assert_see_text("Two-factor sign-in is on")
        .assert_see_text("2 of 8 recovery codes left.");

    app.delete("/admin/profile/two-factor")
        .acting_as(&user)
        .form([("current_password", "wrong-horse")])
        .await
        .assert_invalid_in("disable_two_factor", &["current_password"]);
    assert!(User::find_or_fail(user.id).await?.has_two_factor());

    app.delete("/admin/profile/two-factor")
        .acting_as(&user)
        .form([("current_password", "correct-horse")])
        .await
        .assert_redirect_to("/admin/profile/two-factor");

    let user = User::find_or_fail(user.id).await?;
    assert!(!user.has_two_factor());
    assert!(user.two_factor_secret.is_none() && user.two_factor_recovery_codes.is_none());
    assert_eq!(last_action().await?, "user.two_factor_disabled");

    app.post("/admin/login")
        .form([("email", "jane@example.com"), ("password", "correct-horse")])
        .await
        .assert_redirect_to("/admin")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn admins_turn_off_another_user_s_two_factor(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let editor = User::factory().editor().create().await?;
    let user = user_with_two_factor().await?;
    let reset = format!("/admin/users/{}/two-factor", user.id);

    app.get("/admin/users")
        .acting_as(&admin)
        .await
        .assert_see_text("Two-factor");
    app.get(format!("/admin/users/{}/edit", user.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_text("Turn off two-factor sign-in");

    app.delete(&reset).acting_as(&editor).await.assert_forbidden();
    app.delete(&reset).acting_as(&user).await.assert_forbidden();

    app.delete(&reset)
        .acting_as(&admin)
        .await
        .assert_redirect_to(format!("/admin/users/{}/edit", user.id))
        .assert_session_has("status", "Two-factor sign-in is off for this user.");

    assert!(!User::find_or_fail(user.id).await?.has_two_factor());
    let entry = Activity::query().order_by(Activity::id.desc()).first_or_fail().await?;
    assert_eq!(entry.action, "user.two_factor_disabled");
    assert_eq!(entry.user_id, Some(admin.id));
    assert_eq!(entry.subject_id, Some(user.id));

    Ok(())
}
