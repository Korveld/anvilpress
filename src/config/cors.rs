use laravel::config::cors::{Allowed, Cors};
use laravel::config::{self, Env};
use laravel::time::ToSpan;

/// Scripts on other sites call the API only from the origins in `CORS_ALLOWED_ORIGINS`; none without it. Servers and
/// command-line tools aren't browsers, so this doesn't concern them...
#[config::section]
fn cors(env: &Env) -> Cors {
    let origins: Vec<String> = env
        .get::<String>("CORS_ALLOWED_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(|origin| origin.trim().trim_end_matches('/').to_owned())
        .filter(|origin| !origin.is_empty())
        .collect();

    Cors {
        paths: vec!["api/*".to_owned()],
        methods: Allowed::Any,
        origins: Allowed::only(origins),
        origin_patterns: Vec::new(),
        headers: Allowed::Any,
        exposed_headers: Vec::new(),
        max_age: Some(0.seconds().into()),
        credentials: false,
    }
}
