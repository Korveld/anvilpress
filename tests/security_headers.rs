//! Every response says what the page may load and run (Content Security Policy), keeps to HTTPS once there (HSTS),
//! and gives away no more of its address or the device than it needs to.

use app::models::User;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

/// The nonce a policy trusts, if any.
fn nonce_in(policy: &str) -> Option<&str> {
    let start = policy.find("'nonce-")? + "'nonce-".len();

    Some(&policy[start..start + policy[start..].find('\'')?])
}

#[track_caller]
fn policy(response: &TestResponse) -> String {
    response
        .header("content-security-policy")
        .expect("the response has a Content Security Policy")
        .to_owned()
}

#[track_caller]
fn assert_common(response: &TestResponse) {
    let policy = policy(response);
    for directive in [
        "default-src 'self'",
        "object-src 'none'",
        "base-uri 'self'",
        "form-action 'self'",
        "frame-ancestors 'self'",
    ] {
        assert!(policy.contains(directive), "{directive} is missing from {policy}");
    }
    assert!(!policy.contains("unsafe-inline"), "{policy}");
    assert!(!policy.contains("unsafe-eval"), "{policy}");
    assert!(
        !policy.contains("localhost"),
        "the Vite dev server is for local development only: {policy}"
    );
    response
        .assert_header("referrer-policy", "strict-origin-when-cross-origin")
        .assert_header("permissions-policy", "camera=(), microphone=(), geolocation=()")
        .assert_header("cross-origin-opener-policy", "same-origin")
        .assert_header("x-content-type-options", "nosniff")
        .assert_header("x-frame-options", "SAMEORIGIN");
}

#[laravel::test]
async fn the_admin_trusts_a_fresh_nonce_that_its_inline_scripts_carry(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let first = app.get("/admin").acting_as(&user).await;
    first.assert_ok();
    assert_common(&first);
    let policy = policy(&first);
    assert!(policy.contains("'strict-dynamic'"), "{policy}");
    assert!(
        policy.contains("worker-src 'none'"),
        "the admin starts no workers: {policy}"
    );
    let nonce = nonce_in(&policy).expect("the admin's policy trusts a nonce").to_owned();
    first.assert_see_html(&format!(r#"<script nonce="{nonce}">"#));
    first.assert_see_html(&format!(r#"<meta property="csp-nonce" nonce="{nonce}">"#));

    let second = app.get("/admin").acting_as(&user).await;
    let again = policy_nonce(&second);
    assert_ne!(again, nonce, "every request gets a nonce of its own");
    second.assert_see_html(&format!(r#"nonce="{again}""#));

    let login = app.get("/admin/login").await;
    login.assert_ok();
    let nonce = policy_nonce(&login);
    login.assert_see_html(&format!(r#"<script nonce="{nonce}">"#));

    Ok(())
}

#[track_caller]
fn policy_nonce(response: &TestResponse) -> String {
    nonce_in(&policy(response))
        .expect("the policy trusts a nonce")
        .to_owned()
}

#[laravel::test]
async fn the_editors_root_view_carries_the_nonce(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let response = app.get("/admin/posts/create").acting_as(&user).await;
    response.assert_ok();
    let nonce = policy_nonce(&response);
    response.assert_see_html(&format!(r#"<meta property="csp-nonce" nonce="{nonce}">"#));

    Ok(())
}

#[laravel::test]
async fn the_public_site_trusts_only_its_own_files(app: Application) {
    for path in [
        "/",
        "/search?q=anvil",
        "/feed",
        "/themes/anvil/site.css",
        "/favicon.ico",
    ] {
        let response = app.get(path).await;
        response.assert_ok();
        assert_common(&response);
        let policy = policy(&response);
        assert!(
            nonce_in(&policy).is_none(),
            "{path}: a cached page can't keep a nonce secret: {policy}"
        );
        assert!(policy.contains("script-src 'self'"), "{path}: {policy}");
        assert!(policy.contains("img-src 'self' data: https:"), "{path}: {policy}");
        assert!(!policy.contains("strict-dynamic"), "{path}: {policy}");
    }

    // A page from the cache gets the same policy...
    app.get("/").await.assert_header("x-page-cache", "hit");
    assert!(nonce_in(&policy(&app.get("/").await)).is_none());
}

#[laravel::test]
async fn error_pages_carry_the_nonce_they_are_trusted_with(app: Application) -> laravel::Result<()> {
    // Errors are never cached, so even the public site's may trust a nonce: the fallback and the framework's error
    // pages style themselves inline...
    let missing = app.get("/no-such-page").await;
    missing.assert_not_found();
    assert_common(&missing);
    assert!(nonce_in(&policy(&missing)).is_some(), "{}", policy(&missing));

    let user = User::factory().create().await?;
    let admin_missing = app.get("/admin/posts/999999/edit").acting_as(&user).await;
    admin_missing.assert_not_found();
    assert_common(&admin_missing);

    let static_missing = app.get("/themes/anvil/no-such-file.css").await;
    static_missing.assert_not_found();
    assert_common(&static_missing);

    Ok(())
}

#[laravel::test]
async fn hsts_is_sent_only_over_https(app: Application) {
    app.get("/").await.assert_header_missing("strict-transport-security");
}

fn app_on_https() -> Application {
    app::testing::configure()
        .with_env("APP_URL", "https://example.com")
        .with_env("HSTS_MAX_AGE", "600")
        .create()
}

fn app_behind_a_proxy() -> Application {
    app::testing::configure()
        .with_env("TRUSTED_PROXIES", "10.0.0.0/8, 192.168.1.5")
        .create()
}

#[laravel::test(app = app_behind_a_proxy)]
async fn only_the_named_proxies_say_a_visit_is_over_https(app: Application) {
    for (address, believed) in [
        ([10, 1, 2, 3], true),
        ([192, 168, 1, 5], true),
        ([192, 168, 1, 6], false),
    ] {
        let response = app.get("/").with_ip(address).header("x-forwarded-proto", "https").await;

        assert_eq!(
            response.header("strict-transport-security").is_some(),
            believed,
            "{address:?}"
        );
    }
}

#[laravel::test(app = app_on_https)]
async fn over_https_browsers_are_told_to_stay(app: Application) {
    app.get("/")
        .await
        .assert_header("strict-transport-security", "max-age=600");
    app.get("/admin/login")
        .await
        .assert_header("strict-transport-security", "max-age=600");
}

fn app_reporting_only() -> Application {
    app::testing::configure().with_env("CSP", "report-only").create()
}

#[laravel::test(app = app_reporting_only)]
async fn report_only_reports_without_blocking(app: Application) {
    let response = app.get("/admin/login").await;
    response.assert_header_missing("content-security-policy");
    let policy = response
        .header("content-security-policy-report-only")
        .expect("the policy is only reported");
    let nonce = nonce_in(policy).expect("the policy trusts a nonce");
    response.assert_see_html(&format!(r#"<script nonce="{nonce}">"#));
}

fn app_without_csp() -> Application {
    app::testing::configure().with_env("CSP", "off").create()
}

#[laravel::test(app = app_without_csp)]
async fn the_policy_can_be_turned_off(app: Application) {
    for path in ["/", "/admin/login"] {
        app.get(path)
            .await
            .assert_header_missing("content-security-policy")
            .assert_header_missing("content-security-policy-report-only")
            .assert_header("referrer-policy", "strict-origin-when-cross-origin");
    }
}

/// What the policies allow, the templates keep to: in the admin, inline scripts and styles carry the nonce and Alpine
/// (its CSP build, which evaluates no code) gets names and calls, never expressions; in themes, scripts and styles
/// come from files. Neither has `style="…"` or `on…=` handlers, which no nonce can allow.
#[laravel::test]
async fn templates_keep_to_the_policy() {
    let mut admin = Vec::new();
    collect(std::path::Path::new("resources/views"), &mut admin);
    let mut themes = Vec::new();
    collect(std::path::Path::new("themes"), &mut themes);

    for file in admin.iter().chain(&themes) {
        let name = file.display().to_string();
        let source = std::fs::read_to_string(file).unwrap();
        let in_theme = themes.contains(file);

        for tag in tags(&source, "<script") {
            if in_theme {
                assert!(
                    tag.contains(" src="),
                    "{name}: a theme's scripts belong in its assets/: {tag}"
                );
            } else {
                assert!(
                    tag.contains(r#"nonce="{{ csp_nonce() }}""#) || tag.contains(r#"type="application/json""#),
                    "{name}: an inline script without the nonce: {tag}",
                );
            }
        }
        for tag in tags(&source, "<style") {
            assert!(!in_theme, "{name}: a theme's styles belong in its assets/");
            assert!(
                tag.contains(r#"nonce="{{ csp_nonce() }}""#),
                "{name}: an inline style without the nonce"
            );
        }

        for (attribute, value) in attributes(&source) {
            assert!(
                attribute != "style",
                "{name}: style=\"{value}\" needs 'unsafe-inline'; use a class"
            );
            assert!(
                !(attribute.starts_with("on") && attribute[2..].chars().all(|c| c.is_ascii_lowercase())),
                "{name}: {attribute}=\"{value}\" needs 'unsafe-inline'; use Alpine or a script",
            );
            if attribute == "x-data" {
                assert!(
                    value.chars().all(|c| c.is_ascii_alphanumeric()),
                    "{name}: x-data=\"{value}\" names a component from Alpine.data(...) instead",
                );
            } else if [
                "x-on:", "x-bind:", "x-show", "x-text", "x-if", "x-model", "x-init", "x-effect",
            ]
            .iter()
            .any(|prefix| attribute.starts_with(prefix))
            {
                assert!(
                    is_simple(&value),
                    "{name}: {attribute}=\"{value}\" is an expression; make it a method"
                );
            }
        }
    }
}

/// A property, or a call with names, numbers and strings for arguments: `drop($event)`, `choose('light')`.
fn is_simple(expression: &str) -> bool {
    let mut rest = String::new();
    let mut parts = expression.split('\'');
    while let Some(outside) = parts.next() {
        rest.push_str(outside);
        parts.next();
    }
    let rest = strip_between(&rest, "{{", "}}");

    rest.chars().all(|c| c.is_ascii_alphanumeric() || "_$.(), ".contains(c))
}

fn strip_between(text: &str, open: &str, close: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        out.push_str(&rest[..start]);
        out.push('x');
        rest = rest[start..]
            .find(close)
            .map_or("", |end| &rest[start + end + close.len()..]);
    }
    out.push_str(rest);

    out
}

/// The opening tags that start with `start`.
fn tags<'a>(source: &'a str, start: &str) -> Vec<&'a str> {
    source
        .match_indices(start)
        .map(|(at, _)| &source[at..at + source[at..].find('>').unwrap_or(source.len() - at)])
        .collect()
}

/// Every `name="value"` in the source, Jinja's own `{{ … }}` blanked out first so its quotes don't end a value.
fn attributes(source: &str) -> Vec<(String, String)> {
    let source = strip_between(source, "{{", "}}");
    let mut found = Vec::new();
    for (at, _) in source.match_indices("=\"") {
        let name_start = source[..at]
            .rfind(|c: char| c.is_whitespace() || c == '<')
            .map_or(0, |start| start + 1);
        let value_start = at + 2;
        let Some(length) = source[value_start..].find('"') else {
            continue;
        };
        found.push((
            source[name_start..at].to_owned(),
            source[value_start..value_start + length].to_owned(),
        ));
    }

    found
}

fn collect(directory: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else if path.extension().is_some_and(|found| found == "html") {
            files.push(path);
        }
    }
}
