use laravel::axum::http::{HeaderMap, HeaderName, HeaderValue};
use laravel::config::Section;
use laravel::http::{Next, middleware};
use laravel::prelude::*;
use laravel::view;

use super::is_admin_path;
use crate::config::security::{Csp, Security};

/// The Vite dev server, on any port, and its hot reloading socket: allowed in the admin only when `APP_ENV=local`.
const VITE_DEV_SERVER: &str = "http://localhost:*";
const VITE_DEV_SOCKET: &str = "ws://localhost:*";

/// Adds the headers that keep pages from doing more than they mean to: a Content Security Policy, HSTS over HTTPS, a
/// referrer policy, a permissions policy and an opener policy. Global, so errors and static files carry them too; a
/// header a route sets itself wins: files from storage disks (`/media`, `/media-sizes`) keep the framework's `sandbox;
/// default-src 'none'`, under which nothing in an uploaded file runs or loads.
///
/// The admin's policy trusts a nonce made for each request (`csp_nonce()` in templates, and on every tag `vite(..)`
/// writes). The public site's pages may come from the page cache, the same bytes for everyone, so a nonce in them
/// would be one anyone can read: their policy trusts only the site's own files. Error pages are never cached, so they
/// get the nonce wherever they are, for the inline styles of the framework's and the fallback error pages.
#[middleware]
pub async fn security_headers(config: Section<Security>, request: Request, next: Next) -> Response {
    let admin = is_admin_path(request.path());
    let secure = request.is_secure();
    let nonce = (config.csp != Csp::Off).then(|| {
        let nonce = laravel::str::random(32);
        view::use_csp_nonce(&nonce);
        nonce
    });

    let mut response = next.run(request).await;
    let trusts_nonce = admin || response.status() != StatusCode::OK;
    let headers = response.headers_mut();

    if let Some(nonce) = nonce {
        let name = match config.csp {
            Csp::ReportOnly => "content-security-policy-report-only",
            _ => "content-security-policy",
        };
        let dev = admin && laravel::config().app.env.is_local();
        let policy = if admin {
            admin_policy(&nonce, dev)
        } else {
            public_policy(trusts_nonce.then_some(nonce.as_str()))
        };
        set_default(headers, name, &policy);
    }
    if secure {
        set_default(
            headers,
            "strict-transport-security",
            &format!("max-age={}", config.hsts_max_age),
        );
    }
    set_default(headers, "referrer-policy", "strict-origin-when-cross-origin");
    set_default(
        headers,
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()",
    );
    // A window another site opens gets no handle on ours. Not COEP or CORP: they would block images from other sites
    // in posts, and the site's own images in feed readers...
    set_default(headers, "cross-origin-opener-policy", "same-origin");

    response
}

/// Scripts and styles only with the request's nonce, and what those scripts load (`'strict-dynamic'`: Vite's chunks);
/// images from anywhere over HTTPS, since posts may show them by address.
fn admin_policy(nonce: &str, dev: bool) -> String {
    let (server, socket) = if dev {
        (
            format!(" {VITE_DEV_SERVER}"),
            format!(" {VITE_DEV_SERVER} {VITE_DEV_SOCKET}"),
        )
    } else {
        Default::default()
    };

    [
        "default-src 'self'".to_owned(),
        format!("script-src 'self' 'nonce-{nonce}' 'strict-dynamic'"),
        format!("style-src 'self' 'nonce-{nonce}'{server}"),
        format!("img-src 'self' data: blob: https:{server}"),
        format!("font-src 'self' data:{server}"),
        format!("connect-src 'self'{socket}"),
        "worker-src 'none'".to_owned(),
    ]
    .into_iter()
    .chain(common_directives())
    .collect::<Vec<_>>()
    .join("; ")
}

/// Scripts and styles only from the site's own files: a theme keeps them in its `assets/`.
fn public_policy(nonce: Option<&str>) -> String {
    let nonce = nonce.map(|nonce| format!(" 'nonce-{nonce}'")).unwrap_or_default();

    [
        "default-src 'self'".to_owned(),
        format!("script-src 'self'{nonce}"),
        format!("style-src 'self'{nonce}"),
        "img-src 'self' data: https:".to_owned(),
    ]
    .into_iter()
    .chain(common_directives())
    .collect::<Vec<_>>()
    .join("; ")
}

fn common_directives() -> impl Iterator<Item = String> {
    [
        "object-src 'none'",
        "base-uri 'self'",
        "form-action 'self'",
        "frame-ancestors 'self'",
    ]
    .into_iter()
    .map(str::to_owned)
}

fn set_default(headers: &mut HeaderMap, name: &'static str, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        headers.entry(HeaderName::from_static(name)).or_insert(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_development_may_load_from_the_vite_dev_server() {
        let local = admin_policy("abc", true);
        assert!(
            local.contains("connect-src 'self' http://localhost:* ws://localhost:*"),
            "{local}"
        );
        assert!(
            local.contains("style-src 'self' 'nonce-abc' http://localhost:*"),
            "{local}"
        );
        assert!(local.contains("font-src 'self' data: http://localhost:*"), "{local}");

        assert!(!admin_policy("abc", false).contains("localhost"));
        assert!(!public_policy(None).contains("localhost"));
    }
}
