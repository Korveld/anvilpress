use app::models::{Media, Page, Post, Role, User};
use laravel::model::update;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_cannot_reach_users_or_the_profile(app: Application) {
    app.get("/admin/users").await.assert_redirect_to("/admin/login");
    app.get("/admin/profile").await.assert_redirect_to("/admin/login");
}

#[laravel::test]
async fn only_admins_manage_users(app: Application) -> laravel::Result<()> {
    let editor = User::factory().editor().create().await?;
    let author = User::factory().create().await?;

    for user in [&editor, &author] {
        app.get("/admin/users").acting_as(user).await.assert_forbidden();
        app.get("/admin/users/create").acting_as(user).await.assert_forbidden();
        app.post("/admin/users")
            .acting_as(user)
            .form([
                ("name", "Sneaky"),
                ("email", "sneaky@example.com"),
                ("role", "admin"),
                ("password", "correct horse battery"),
                ("password_confirmation", "correct horse battery"),
            ])
            .await
            .assert_forbidden();
        app.get(format!("/admin/users/{}/edit", author.id))
            .acting_as(user)
            .await
            .assert_forbidden();
        app.put(format!("/admin/users/{}", author.id))
            .acting_as(user)
            .form([
                ("name", "Hijacked"),
                ("email", "hijacked@example.com"),
                ("role", "admin"),
            ])
            .await
            .assert_forbidden();
        app.delete(format!("/admin/users/{}", author.id))
            .acting_as(user)
            .await
            .assert_forbidden();
        app.get("/admin")
            .acting_as(user)
            .await
            .assert_dont_see_html(r#"/admin/users""#);
    }

    let author = User::find_or_fail(author.id).await?;
    assert_eq!(author.role, Role::Author);
    assert_ne!(author.name, "Hijacked");
    assert_eq!(User::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn admins_list_and_filter_users(app: Application) -> laravel::Result<()> {
    let admin = User::factory()
        .admin()
        .state(|user, _| user.name("Ada Admin"))
        .create()
        .await?;
    let writer = User::factory()
        .state(|user, _| user.name("Wendy Writer").email("wendy@example.com"))
        .create()
        .await?;
    Post::factory().count(2).for_(Post::author, &writer).create().await?;

    app.get("/admin/users")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.users.index")
        .assert_see_text_in_order(&["Ada Admin", "(you)", "Wendy Writer", "wendy@example.com", "Author", "2"])
        .assert_see_html(r#"/admin/users""#);

    app.get("/admin/users?search=WENDY@")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "results")
        .await
        .assert_see_text("Wendy Writer")
        .assert_dont_see_text("Ada Admin")
        .assert_dont_see_html("<html");

    app.get("/admin/users?role=admin")
        .acting_as(&admin)
        .await
        .assert_see_text("Ada Admin")
        .assert_dont_see_text("Wendy Writer");

    Ok(())
}

#[laravel::test]
async fn admins_create_users(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get("/admin/users/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.users.form")
        .assert_see_text("Create user");

    app.post("/admin/users")
        .acting_as(&admin)
        .form([
            ("name", "  Eddie Editor "),
            ("email", "Eddie@Example.com"),
            ("role", "editor"),
            ("password", "correct horse"),
            ("password_confirmation", "correct horse"),
        ])
        .await
        .assert_redirect_to("/admin/users")
        .assert_session_has("status", "eddie@example.com can now sign in.");

    let eddie = User::query()
        .filter(User::email.eq("eddie@example.com"))
        .first_or_fail()
        .await?;
    assert_eq!(eddie.name, "Eddie Editor");
    assert_eq!(eddie.role, Role::Editor);

    app.post("/admin/login")
        .form([("email", "eddie@example.com"), ("password", "correct horse")])
        .await
        .assert_redirect_to("/admin");

    Ok(())
}

#[laravel::test]
async fn new_users_need_a_free_email_and_a_confirmed_password(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    User::factory()
        .state(|user, _| user.email("taken@example.com"))
        .create()
        .await?;

    app.post("/admin/users")
        .acting_as(&admin)
        .form([
            ("name", "Copy"),
            ("email", "TAKEN@example.com"),
            ("role", "author"),
            ("password", "short"),
            ("password_confirmation", "different"),
        ])
        .await
        .assert_invalid(&["email", "password"]);
    app.post("/admin/users")
        .acting_as(&admin)
        .form([("name", "No role"), ("email", "new@example.com"), ("role", "owner")])
        .await
        .assert_invalid(&["role", "password"]);

    assert_eq!(User::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn admins_edit_users_and_reset_passwords(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let author = User::factory().create().await?;

    app.get(format!("/admin/users/{}/edit", author.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_view_is("admin.users.form")
        .assert_see_text("New password")
        .assert_see_text("Delete user");

    app.put(format!("/admin/users/{}", author.id))
        .acting_as(&admin)
        .form([
            ("name", "Promoted"),
            ("email", author.email.as_str()),
            ("role", "editor"),
            ("password", "brand new pass"),
            ("password_confirmation", "brand new pass"),
        ])
        .await
        .assert_redirect_to(format!("/admin/users/{}/edit", author.id))
        .assert_session_has("status", "User saved.");

    let promoted = User::find_or_fail(author.id).await?;
    assert_eq!(promoted.name, "Promoted");
    assert_eq!(promoted.role, Role::Editor);

    app.post("/admin/login")
        .form([("email", author.email.as_str()), ("password", "brand new pass")])
        .await
        .assert_redirect_to("/admin");

    app.put(format!("/admin/users/{}", author.id))
        .acting_as(&admin)
        .form([
            ("name", "Kept"),
            ("email", author.email.as_str()),
            ("role", "editor"),
            ("password", ""),
        ])
        .await
        .assert_valid(&["password"]);
    app.post("/admin/login")
        .form([("email", author.email.as_str()), ("password", "brand new pass")])
        .await
        .assert_redirect_to("/admin");

    Ok(())
}

#[laravel::test]
async fn admins_cannot_change_their_own_role_or_password_here(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get(format!("/admin/users/{}/edit", admin.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_text("you can't change your own role")
        .assert_see_text("Change your password on")
        .assert_dont_see_text("Delete user");

    app.put(format!("/admin/users/{}", admin.id))
        .acting_as(&admin)
        .form([
            ("name", "Still admin"),
            ("email", admin.email.as_str()),
            ("role", "author"),
        ])
        .await
        .assert_forbidden();
    app.put(format!("/admin/users/{}", admin.id))
        .acting_as(&admin)
        .form([
            ("name", "Still admin"),
            ("email", admin.email.as_str()),
            ("password", "brand new pass"),
            ("password_confirmation", "brand new pass"),
        ])
        .await
        .assert_invalid(&["password"]);
    app.put(format!("/admin/users/{}", admin.id))
        .acting_as(&admin)
        .form([("name", "Renamed admin"), ("email", admin.email.as_str())])
        .await
        .assert_session_has("status", "User saved.");
    app.delete(format!("/admin/users/{}", admin.id))
        .acting_as(&admin)
        .await
        .assert_forbidden();

    let admin = User::find_or_fail(admin.id).await?;
    assert_eq!(admin.role, Role::Admin);
    assert_eq!(admin.name, "Renamed admin");

    Ok(())
}

#[laravel::test]
async fn emails_stay_unique_when_editing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let author = User::factory().create().await?;

    app.put(format!("/admin/users/{}", author.id))
        .acting_as(&admin)
        .form([
            ("name", "Clash"),
            ("email", admin.email.to_uppercase().as_str()),
            ("role", "author"),
        ])
        .await
        .assert_invalid(&["email"]);
    app.put(format!("/admin/users/{}", author.id))
        .acting_as(&admin)
        .form([("name", "Same"), ("email", author.email.as_str()), ("role", "author")])
        .await
        .assert_valid(&["email"]);

    Ok(())
}

#[laravel::test]
async fn deleting_a_user_hands_their_content_to_someone_else(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let heir = User::factory()
        .editor()
        .state(|user, _| user.name("Heir"))
        .create()
        .await?;
    let leaver = User::factory().create().await?;
    let post = Post::factory().for_(Post::author, &leaver).create().await?;
    let trashed = Post::factory()
        .for_(Post::author, &leaver)
        .state(|post, _| post.deleted_at(laravel::now()))
        .create()
        .await?;
    let page = Page::factory().for_(Page::author, &leaver).create().await?;
    let file = Media::factory().for_(Media::author, &leaver).create().await?;

    app.get(format!("/admin/users/{}/edit", leaver.id))
        .acting_as(&admin)
        .await
        .assert_see_text("has 2 posts, 1 page and 1 file, trash included.")
        .assert_see_text("Give their posts, pages and files to");

    app.delete(format!("/admin/users/{}", leaver.id))
        .acting_as(&admin)
        .await
        .assert_invalid(&["reassign_to"]);
    app.delete(format!("/admin/users/{}", leaver.id))
        .acting_as(&admin)
        .form([("reassign_to", leaver.id.to_string().as_str())])
        .await
        .assert_invalid(&["reassign_to"]);
    app.assert_model_exists(&leaver).await;

    app.delete(format!("/admin/users/{}", leaver.id))
        .acting_as(&admin)
        .form([("reassign_to", heir.id.to_string().as_str())])
        .await
        .assert_redirect_to("/admin/users")
        .assert_session_has(
            "status",
            format!("{} deleted. Their content now belongs to Heir.", leaver.email),
        );

    app.assert_model_missing(&leaver).await;
    assert_eq!(Post::find_or_fail(post.id).await?.author_id, heir.id);
    assert_eq!(Post::find_or_fail(trashed.id).await?.author_id, heir.id);
    assert_eq!(Page::find_or_fail(page.id).await?.author_id, heir.id);
    assert_eq!(Media::find_or_fail(file.id).await?.author_id, heir.id);

    Ok(())
}

#[laravel::test]
async fn users_without_content_are_simply_deleted(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let idle = User::factory().create().await?;

    app.get(format!("/admin/users/{}/edit", idle.id))
        .acting_as(&admin)
        .await
        .assert_see_text("has no posts, pages or files.");
    app.delete(format!("/admin/users/{}", idle.id))
        .acting_as(&admin)
        .await
        .assert_session_has("status", format!("{} deleted.", idle.email));

    app.assert_model_missing(&idle).await;

    Ok(())
}

#[laravel::test]
async fn every_role_edits_its_own_profile(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    User::factory()
        .state(|user, _| user.email("taken@example.com"))
        .create()
        .await?;

    app.get("/admin/profile")
        .acting_as(&author)
        .await
        .assert_ok()
        .assert_view_is("admin.profile.edit")
        .assert_see_text("Your profile")
        .assert_see_text("Current password");
    app.get("/admin")
        .acting_as(&author)
        .await
        .assert_see_html(r#"/admin/profile""#);

    app.put("/admin/profile")
        .acting_as(&author)
        .form([("name", "New Name"), ("email", "TAKEN@example.com")])
        .await
        .assert_invalid(&["email"]);
    app.put("/admin/profile")
        .acting_as(&author)
        .form([("name", "New Name"), ("email", "New@Example.com")])
        .await
        .assert_redirect_to("/admin/profile")
        .assert_session_has("status", "Profile saved.");

    let author = User::find_or_fail(author.id).await?;
    assert_eq!(author.name, "New Name");
    assert_eq!(author.email, "new@example.com");
    assert_eq!(author.role, Role::Author);

    Ok(())
}

#[laravel::test]
async fn changing_your_password_needs_the_current_one(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;

    app.put("/admin/profile/password")
        .acting_as(&author)
        .form([
            ("current_password", "wrong password"),
            ("password", "brand new pass"),
            ("password_confirmation", "brand new pass"),
        ])
        .await
        .assert_invalid(&["current_password"]);
    app.put("/admin/profile/password")
        .acting_as(&author)
        .form([
            ("current_password", "password"),
            ("password", "brand new pass"),
            ("password_confirmation", "something else"),
        ])
        .await
        .assert_invalid(&["password"]);

    app.put("/admin/profile/password")
        .acting_as(&author)
        .form([
            ("current_password", "password"),
            ("password", "brand new pass"),
            ("password_confirmation", "brand new pass"),
        ])
        .await
        .assert_redirect_to("/admin/profile")
        .assert_session_has("status", "Password changed. You've been signed out everywhere else.");

    app.post("/admin/login")
        .form([("email", author.email.as_str()), ("password", "brand new pass")])
        .await
        .assert_redirect_to("/admin");

    Ok(())
}

#[laravel::test]
async fn new_passwords_are_twelve_characters_to_seventy_two_bytes(app: Application) -> laravel::Result<()> {
    let mut author = User::factory().create().await?;

    for (password, valid) in [
        ("elevenchars", false),
        ("twelve chars", true),
        (&"x".repeat(72), true),
        (&"x".repeat(73), false),
        (&"й".repeat(37), false),
    ] {
        let response = app
            .put("/admin/profile/password")
            .acting_as(&author)
            .form([
                ("current_password", "password"),
                ("password", password),
                ("password_confirmation", password),
            ])
            .await;

        if valid {
            response.assert_valid(&["password"]);
            update!(author { password: "password" }).await?;
        } else {
            response.assert_invalid(&["password"]);
        }
    }

    Ok(())
}

#[laravel::test]
async fn a_password_set_by_an_admin_signs_the_user_out(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let author = User::factory().create().await?;

    let signed_in = app
        .post("/admin/login")
        .form([("email", author.email.as_str()), ("password", "password")])
        .await;
    signed_in.assert_redirect_to("/admin");

    app.put(format!("/admin/users/{}", author.id))
        .acting_as(&admin)
        .form([
            ("name", author.name.as_str()),
            ("email", author.email.as_str()),
            ("role", "author"),
            ("password", "brand new pass"),
            ("password_confirmation", "brand new pass"),
        ])
        .await
        .assert_redirect_to(format!("/admin/users/{}/edit", author.id));

    app.get("/admin")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_to("/admin/login");

    Ok(())
}
