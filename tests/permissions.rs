//! Who may do what in the admin, route by route: every route of the admin has a row here with what a guest, an
//! author, an editor and an admin get from it. The objects in the addresses belong to someone else, so an author's
//! row says what they may do to other people's things. A route added later fails the test until it has its row.

use app::models::{ApiToken, Category, Media, MediaFolder, Menu, Page, Post, Role, Tag, TokenAccess, User};
use app::support::blocks;
use app::support::plugins::Plugins;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde::Deserialize;

/// What a request got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// The page, the action, or the form back with its errors: the role may use the route.
    Yes,
    /// `403 Forbidden`.
    No,
    /// Sent to the sign-in page.
    SignIn,
    /// Sent to the dashboard: the sign-in pages are for guests.
    Home,
}

use Outcome::{Home, No, SignIn, Yes};

/// `[guest, author, editor, admin]` for each admin route.
#[rustfmt::skip]
const TABLE: &[(&str, &str, [Outcome; 4])] = &[
    ("GET", "/admin/login", [Yes, Home, Home, Home]),
    ("POST", "/admin/login", [Yes, Home, Home, Home]),
    ("GET", "/admin/two-factor-challenge", [SignIn, Home, Home, Home]),
    ("POST", "/admin/two-factor-challenge", [Yes, Home, Home, Home]),
    ("GET", "/admin", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/logout", [SignIn, SignIn, SignIn, SignIn]),
    ("GET", "/admin/profile", [SignIn, Yes, Yes, Yes]),
    ("PUT", "/admin/profile", [SignIn, Yes, Yes, Yes]),
    ("PUT", "/admin/profile/password", [SignIn, Yes, Yes, Yes]),
    ("GET", "/admin/profile/two-factor", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/profile/two-factor", [SignIn, Yes, Yes, Yes]),
    ("DELETE", "/admin/profile/two-factor", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/profile/two-factor/confirmation", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/profile/two-factor/recovery-codes", [SignIn, Yes, Yes, Yes]),
    ("GET", "/admin/profile/api-tokens", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/profile/api-tokens", [SignIn, Yes, Yes, Yes]),
    ("DELETE", "/admin/api-tokens/{api_token}", [SignIn, No, No, Yes]),
    ("GET", "/admin/settings", [SignIn, No, No, Yes]),
    ("PUT", "/admin/settings", [SignIn, No, No, Yes]),
    ("GET", "/admin/settings/reading", [SignIn, No, No, Yes]),
    ("PUT", "/admin/settings/reading", [SignIn, No, No, Yes]),
    ("DELETE", "/admin/cached-pages", [SignIn, No, No, Yes]),
    ("GET", "/admin/activity", [SignIn, No, No, Yes]),
    ("GET", "/admin/styleguide", [SignIn, Yes, Yes, Yes]),
    ("GET", "/admin/plugins", [SignIn, No, No, Yes]),
    ("POST", "/admin/plugins/{plugin}/activation", [SignIn, No, No, Yes]),
    ("DELETE", "/admin/plugins/{plugin}/activation", [SignIn, No, No, Yes]),
    ("GET", "/admin/plugins/{plugin}/settings", [SignIn, No, No, Yes]),
    ("PUT", "/admin/plugins/{plugin}/settings", [SignIn, No, No, Yes]),
    ("GET", "/admin/p/{plugin}/{plugin_page}", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/p/{plugin}/{plugin_page}/{plugin_action}", [SignIn, No, Yes, Yes]),
    ("GET", "/admin/themes", [SignIn, No, No, Yes]),
    ("POST", "/admin/themes/{theme}/activation", [SignIn, No, No, Yes]),
    ("GET", "/admin/themes/{theme}/screenshot", [SignIn, No, No, Yes]),
    ("GET", "/admin/menus", [SignIn, No, No, Yes]),
    ("POST", "/admin/menus", [SignIn, No, No, Yes]),
    ("GET", "/admin/menus/{menu}/edit", [SignIn, No, No, Yes]),
    ("PUT", "/admin/menus/{menu}", [SignIn, No, No, Yes]),
    ("DELETE", "/admin/menus/{menu}", [SignIn, No, No, Yes]),
    ("GET", "/admin/posts", [SignIn, Yes, Yes, Yes]),
    ("GET", "/admin/posts/create", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/posts", [SignIn, Yes, Yes, Yes]),
    ("GET", "/admin/posts/{post}/edit", [SignIn, No, Yes, Yes]),
    ("PUT", "/admin/posts/{post}", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/posts/{post}", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/posts/{post}/publication", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/posts/{post}/publication", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/posts/{post}/restoration", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/trash/{post}", [SignIn, No, Yes, Yes]),
    ("GET", "/admin/pages", [SignIn, No, Yes, Yes]),
    ("GET", "/admin/pages/create", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/pages", [SignIn, No, Yes, Yes]),
    ("GET", "/admin/pages/{page}/edit", [SignIn, No, Yes, Yes]),
    ("PUT", "/admin/pages/{page}", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/pages/{page}", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/pages/{page}/publication", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/pages/{page}/publication", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/pages/{page}/restoration", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/trash/pages/{page}", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/previews", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/block-conversions", [SignIn, Yes, Yes, Yes]),
    ("GET", "/admin/categories", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/categories", [SignIn, No, Yes, Yes]),
    ("GET", "/admin/categories/{category}/edit", [SignIn, No, Yes, Yes]),
    ("PUT", "/admin/categories/{category}", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/categories/{category}", [SignIn, No, Yes, Yes]),
    ("GET", "/admin/tags", [SignIn, No, Yes, Yes]),
    ("POST", "/admin/tags", [SignIn, Yes, Yes, Yes]),
    ("GET", "/admin/tags/{tag}/edit", [SignIn, No, Yes, Yes]),
    ("PUT", "/admin/tags/{tag}", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/tags/{tag}", [SignIn, No, Yes, Yes]),
    ("GET", "/admin/users", [SignIn, No, No, Yes]),
    ("GET", "/admin/users/create", [SignIn, No, No, Yes]),
    ("POST", "/admin/users", [SignIn, No, No, Yes]),
    ("GET", "/admin/users/{user}/edit", [SignIn, No, No, Yes]),
    ("PUT", "/admin/users/{user}", [SignIn, No, No, Yes]),
    ("DELETE", "/admin/users/{user}", [SignIn, No, No, Yes]),
    ("DELETE", "/admin/users/{user}/two-factor", [SignIn, No, No, Yes]),
    ("GET", "/admin/media", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/media", [SignIn, Yes, Yes, Yes]),
    ("GET", "/admin/media/{media}", [SignIn, Yes, Yes, Yes]),
    ("PUT", "/admin/media/{media}", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/media/{media}", [SignIn, No, Yes, Yes]),
    ("GET", "/admin/media-library", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/media-library", [SignIn, Yes, Yes, Yes]),
    ("POST", "/admin/media-folders", [SignIn, No, Yes, Yes]),
    ("PUT", "/admin/media-folders/{media_folder}", [SignIn, No, Yes, Yes]),
    ("DELETE", "/admin/media-folders/{media_folder}", [SignIn, No, Yes, Yes]),
];

#[derive(Deserialize)]
struct Route {
    methods: Vec<String>,
    uri: String,
}

/// Things owned by someone other than the user making the request, made afresh for each request so a delete
/// doesn't take them from the next one...
struct Things {
    post: Post,
    trashed_post: Post,
    page: Page,
    trashed_page: Page,
    category: Category,
    tag: Tag,
    menu: Menu,
    media: Media,
    folder: MediaFolder,
    api_token: ApiToken,
    user: User,
}

impl Things {
    async fn create() -> laravel::Result<Self> {
        let owner = User::factory().create().await?;

        Ok(Self {
            post: Post::factory().for_(Post::author, &owner).create().await?,
            trashed_post: Post::factory()
                .for_(Post::author, &owner)
                .state(|post, _| post.deleted_at(laravel::now()))
                .create()
                .await?,
            page: Page::factory().for_(Page::author, &owner).create().await?,
            trashed_page: Page::factory()
                .for_(Page::author, &owner)
                .state(|page, _| page.deleted_at(laravel::now()))
                .create()
                .await?,
            category: Category::factory().create().await?,
            tag: Tag::factory().create().await?,
            menu: Menu::factory().create().await?,
            media: Media::factory().for_(Media::author, &owner).create().await?,
            folder: MediaFolder::factory().create().await?,
            api_token: ApiToken::issue(&owner, "Theirs", TokenAccess::Read, None).await?.0,
            user: owner,
        })
    }

    /// The route's address with these things in it.
    fn address(&self, uri: &str) -> String {
        let trashed = uri.contains("/trash/") || uri.ends_with("/restoration");
        let post = if trashed { &self.trashed_post } else { &self.post };
        let page = if trashed { &self.trashed_page } else { &self.page };

        uri.replace("{post}", &post.id.to_string())
            .replace("{page}", &page.id.to_string())
            .replace("{category}", &self.category.id.to_string())
            .replace("{tag}", &self.tag.id.to_string())
            .replace("{menu}", &self.menu.id.to_string())
            .replace("{media}", &self.media.id.to_string())
            .replace("{media_folder}", &self.folder.id.to_string())
            .replace("{api_token}", &self.api_token.id.to_string())
            .replace("{user}", &self.user.id.to_string())
            .replace("{theme}", "anvil")
            .replace("{plugin}", "greeter")
            .replace("{plugin_page}", "greetings")
            .replace("{plugin_action}", "greet")
    }
}

async fn admin_routes(app: &Application) -> Vec<(String, String)> {
    let listed = app.command("route:list --json").await;
    listed.assert_successful();
    let routes: Vec<Route> = serde_json::from_str(listed.output()).expect("route:list prints JSON");

    routes
        .into_iter()
        .filter(|route| route.uri == "/admin" || route.uri.starts_with("/admin/"))
        .filter_map(|route| {
            let method = route.methods.into_iter().find(|method| method != "HEAD")?;
            Some((method, route.uri))
        })
        .collect()
}

#[track_caller]
fn outcome(method: &str, address: &str, response: &TestResponse) -> Outcome {
    let status = response.status();
    assert!(
        !status.is_server_error() && status != StatusCode::NOT_FOUND,
        "{method} {address} answered {status}: a thing in the address is missing or broken",
    );
    if status == StatusCode::FORBIDDEN {
        return No;
    }
    match response.header("location") {
        Some(location) if status.is_redirection() && location.ends_with("/admin/login") => SignIn,
        Some(location) if status.is_redirection() && location.ends_with("/admin") => Home,
        _ => Yes,
    }
}

#[laravel::test]
async fn every_admin_route_answers_each_role_as_the_table_says(app: Application) -> laravel::Result<()> {
    let _media = storage::fake("media")?;
    let _sizes = storage::fake("media-sizes")?;
    let roles = [
        None,
        Some(User::factory().create().await?),
        Some(User::factory().editor().create().await?),
        Some(User::factory().admin().create().await?),
    ];

    let greeter = laravel::resolve::<Plugins>()
        .await?
        .get("greeter")
        .expect("greeter is installed");

    let routes = admin_routes(&app).await;
    let mut observed = Vec::new();
    for (method, uri) in &routes {
        let mut row = [Yes; 4];
        for (role, user) in roles.iter().enumerate() {
            let things = Things::create().await?;
            // A plugin's pages exist only while it's on, and the routes before turn it off...
            greeter.enable(greeter.settings()).await?;
            let address = things.address(uri);
            let request = match method.as_str() {
                "GET" => app.get(&address),
                "POST" => app.post(&address),
                "PUT" => app.put(&address),
                "PATCH" => app.patch(&address),
                "DELETE" => app.delete(&address),
                other => panic!("no test request for {other}"),
            };
            let request = match user {
                Some(user) => request.acting_as(user),
                None => request,
            };
            row[role] = outcome(method, &address, &request.await);
        }
        observed.push((method.clone(), uri.clone(), row));
    }

    let printed: Vec<String> = observed
        .iter()
        .map(|(method, uri, row)| format!("    ({method:?}, {uri:?}, {row:?}),"))
        .collect();
    let expected: Vec<String> = TABLE
        .iter()
        .map(|(method, uri, row)| format!("    ({method:?}, {uri:?}, {row:?}),"))
        .collect();
    assert_eq!(
        expected,
        printed,
        "the table and the routes disagree; what the routes do now:\n{}",
        printed.join("\n")
    );

    Ok(())
}

/// The profile form takes a name and an email: a role, or anything else sent with them, is ignored...
#[laravel::test]
async fn no_one_raises_their_own_role(app: Application) -> laravel::Result<()> {
    for user in [
        User::factory().create().await?,
        User::factory().editor().create().await?,
    ] {
        let role = user.role;

        app.put("/admin/profile")
            .acting_as(&user)
            .form([
                ("name", "Ambitious"),
                ("email", user.email.as_str()),
                ("role", "admin"),
                ("id", "1"),
            ])
            .await
            .assert_session_has("status", "Profile saved.");
        app.put(format!("/admin/users/{}", user.id))
            .acting_as(&user)
            .form([("name", "Ambitious"), ("email", user.email.as_str()), ("role", "admin")])
            .await
            .assert_forbidden();

        let user = User::find_or_fail(user.id).await?;
        assert_eq!(user.role, role);
        assert_eq!(user.name, "Ambitious");
    }

    Ok(())
}

/// Only an admin changes roles, and never their own, so the admin acting is always left: the last one can't be
/// demoted or deleted, by themselves or anyone else...
#[laravel::test]
async fn the_last_admin_stays_an_admin(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let editor = User::factory().editor().create().await?;

    app.put(format!("/admin/users/{}", admin.id))
        .acting_as(&admin)
        .form([
            ("name", admin.name.as_str()),
            ("email", admin.email.as_str()),
            ("role", "editor"),
        ])
        .await
        .assert_forbidden();
    app.delete(format!("/admin/users/{}", admin.id))
        .acting_as(&admin)
        .await
        .assert_forbidden();
    app.put(format!("/admin/users/{}", admin.id))
        .acting_as(&editor)
        .form([
            ("name", admin.name.as_str()),
            ("email", admin.email.as_str()),
            ("role", "author"),
        ])
        .await
        .assert_forbidden();
    app.delete(format!("/admin/users/{}", admin.id))
        .acting_as(&editor)
        .await
        .assert_forbidden();

    let admins = User::query().filter(User::role.eq(Role::Admin)).count().await?;
    assert_eq!(admins, 1);

    Ok(())
}

/// The preview renders the document the editor sends, never a saved post, so naming someone's draft shows nothing
/// of it...
#[laravel::test]
async fn the_preview_never_reads_saved_posts(app: Application) -> laravel::Result<()> {
    let author = User::factory().create().await?;
    let draft = Post::factory()
        .state(|post, _| post.content(blocks::from_markdown("Someone else's secret draft")))
        .create()
        .await?;

    for body in [
        json!({ "post": draft.id }),
        json!({ "post_id": draft.id, "content": { "version": 1, "blocks": [] } }),
    ] {
        let response = app.post("/admin/previews").acting_as(&author).json(body).await;
        assert!(!response.text().contains("secret draft"), "{}", response.text());
    }

    Ok(())
}
