use app::models::{ApiToken, TokenAccess, User};
use laravel::hash;
use laravel::testing::prelude::*;

async fn author() -> laravel::Result<User> {
    let password = hash::make("correct-horse").await?;

    User::factory()
        .state(move |user, _| user.password(password.clone()))
        .create()
        .await
}

#[laravel::test]
async fn a_token_is_made_with_the_password_and_shown_once(app: Application) -> laravel::Result<()> {
    let author = author().await?;
    let form = |password: &str| {
        app.post("/admin/profile/api-tokens").acting_as(&author).form([
            ("name", "Mobile app"),
            ("access", "write"),
            ("expires_in", "90"),
            ("current_password", password),
        ])
    };

    app.get("/admin/profile")
        .acting_as(&author)
        .await
        .assert_see_html("/admin/profile/api-tokens");
    app.get("/admin/profile/api-tokens")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_view_is("admin.api_tokens.index")
        .assert_see_text("You have no tokens yet.");

    form("wrong").await.assert_invalid(&["current_password"]);
    app.assert_database_count("api_tokens", 0).await;

    let made = form("correct-horse").await;
    made.assert_redirect_to("/admin/profile/api-tokens")
        .assert_session_has("status", "Token created.");
    let token = ApiToken::query().first_or_fail().await?;
    assert_eq!((token.user_id, token.access), (author.id, TokenAccess::Write));
    assert!(token.expires_at.is_some());

    // Shown on the page that follows, and encrypted in the session until then...
    let shown = app
        .get("/admin/profile/api-tokens")
        .acting_as(&author)
        .with_cookies_from(&made)
        .await;
    shown.assert_ok().assert_see_text("Your new token");
    let body = shown.text();
    let start = body.find(token.prefix.as_str()).expect("the token is on the page");
    let secret: String = body[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    app.get("/api/v1/me").token(&secret).await.assert_ok();
    app.get("/admin/profile/api-tokens")
        .acting_as(&author)
        .with_cookies_from(&shown)
        .await
        .assert_dont_see_html(&secret);

    app.get("/admin/profile/api-tokens")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_see_text("Mobile app")
        .assert_see_text("Read and write")
        .assert_see_text(&token.prefix)
        .assert_dont_see_text("Your new token");

    Ok(())
}

#[laravel::test]
async fn people_revoke_their_own_and_admins_anyones(app: Application) -> laravel::Result<()> {
    let author = author().await?;
    let admin = User::factory().admin().create().await?;
    let (own, _) = ApiToken::issue(&author, "Laptop", TokenAccess::Read, None).await?;
    let (other, _) = ApiToken::issue(&author, "Lost phone", TokenAccess::Read, None).await?;
    let (admins, _) = ApiToken::issue(&admin, "Backup", TokenAccess::Read, None).await?;

    app.delete(format!("/admin/api-tokens/{}", admins.id))
        .acting_as(&author)
        .await
        .assert_forbidden();
    app.delete(format!("/admin/api-tokens/{}", own.id))
        .acting_as(&author)
        .await
        .assert_redirect_to("/admin/profile/api-tokens");

    app.get("/admin/profile/api-tokens")
        .acting_as(&admin)
        .await
        .assert_see_text("Backup")
        .assert_dont_see_text("Lost phone");
    let page = format!("/admin/users/{}/edit", author.id);
    app.get(&page)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_text("Lost phone");
    app.delete(format!("/admin/api-tokens/{}", other.id))
        .acting_as(&admin)
        .await
        .assert_redirect_to(&page);
    app.assert_database_count("api_tokens", 1).await;

    app.get("/admin/activity")
        .acting_as(&admin)
        .await
        .assert_see_text("Revoked an API token")
        .assert_see_text(&format!("Of: {}", author.name));

    Ok(())
}
