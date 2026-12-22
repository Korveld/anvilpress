//! Every request that changes something must come from the admin's own pages. These tests walk the route list, so a
//! route added later is checked without anyone remembering to.

use std::fs;
use std::path::Path;

use app::models::User;
use laravel::testing::prelude::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Route {
    methods: Vec<String>,
    uri: String,
    handler: String,
    middleware: Vec<String>,
}

/// Routes the framework adds that guard themselves: workflow resumes need a signed URL...
const GUARDED_ELSEWHERE: [&str; 1] = ["/_workflow/resume"];

async fn routes(app: &Application) -> Vec<Route> {
    let listed = app.command("route:list --json").await;
    listed.assert_successful();

    serde_json::from_str(listed.output()).expect("route:list prints JSON")
}

fn changes_state(route: &Route) -> bool {
    route
        .methods
        .iter()
        .any(|method| !matches!(method.as_str(), "GET" | "HEAD" | "OPTIONS"))
}

/// The route's address with `1` for each parameter; forgery is refused before the parameter is looked up...
fn address(uri: &str) -> String {
    uri.split('/')
        .map(|segment| if segment.starts_with('{') { "1" } else { segment })
        .collect::<Vec<_>>()
        .join("/")
}

#[laravel::test]
async fn every_route_that_changes_state_checks_for_forgery(app: Application) {
    for route in routes(&app).await {
        // The API takes a token from a header, which no other site can make a browser send, and never the session's
        // cookie (`tests/api.rs`)...
        if route.uri.starts_with("/api/") {
            continue;
        }
        if changes_state(&route) && !GUARDED_ELSEWHERE.contains(&route.uri.as_str()) {
            assert!(
                route
                    .middleware
                    .iter()
                    .any(|name| name.ends_with("PreventRequestForgery")),
                "{} {} skips CSRF protection",
                route.methods.join(","),
                route.uri,
            );
        }
    }
}

#[laravel::test]
async fn a_request_from_another_site_is_refused_everywhere_in_the_admin(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    for route in routes(&app).await {
        if !route.uri.starts_with("/admin") {
            continue;
        }

        for method in route
            .methods
            .iter()
            .filter(|method| !matches!(method.as_str(), "GET" | "HEAD"))
        {
            let path = address(&route.uri);
            let request = match method.as_str() {
                "POST" => app.post(&path),
                "PUT" => app.put(&path),
                "PATCH" => app.patch(&path),
                "DELETE" => app.delete(&path),
                other => panic!("no test request for {other}"),
            };

            request
                .acting_as(&admin)
                .header("sec-fetch-site", "cross-site")
                .await
                .assert_forbidden()
                .assert_header("x-csrf-error", "token-mismatch");
        }
    }

    Ok(())
}

#[laravel::test]
async fn pages_that_only_show_never_change_anything(app: Application) {
    for route in routes(&app).await {
        if changes_state(&route) || !route.handler.contains("::handlers::") {
            continue;
        }

        let action = route.handler.rsplit("::").next().unwrap_or_default();
        assert!(
            matches!(action, "index" | "show" | "create" | "edit"),
            "GET {} runs `{}`, which isn't a page that only shows",
            route.uri,
            route.handler,
        );
    }
}

#[laravel::test]
async fn every_form_that_posts_carries_the_token() {
    let mut views = Vec::new();
    collect_views(Path::new("resources/views"), &mut views);
    collect_views(Path::new("themes"), &mut views);

    for view in views {
        let source = fs::read_to_string(&view).unwrap();

        for form in source.split("<form").skip(1) {
            let form = &form[..form.find("</form>").unwrap_or(form.len())];
            let opening = &form[..form.find('>').unwrap_or(form.len())];

            // `method="POST"`, or a method a macro chooses, such as `method="{{ "POST" if action else "dialog" }}"`...
            let method = opening.to_lowercase();
            if method.contains(r#"method="post""#) || method.contains(r#"method="{{ "post""#) {
                assert!(
                    form.contains("csrf_field()"),
                    "a form in {} posts without csrf_field()",
                    view.display()
                );
            }
        }
    }
}

#[laravel::test]
async fn admin_pages_give_scripts_the_token(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_see_html(r#"<meta name="csrf-token" content=""#);

    Ok(())
}

fn collect_views(directory: &Path, views: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_views(&path, views);
        } else if path.extension().is_some_and(|extension| extension == "html") {
            views.push(path);
        }
    }
}
