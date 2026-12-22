use laravel::config::Section;
use laravel::http::middleware::Throttle;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::config::api::Api;
use crate::http::guards::{CurrentToken, unauthenticated};
use crate::models::{TokenAccess, User};
use crate::support::activity::{self, Source};

/// Remembers whose token makes a request to the API, so the activity log can name both. An answer depends on the
/// token, so caches on the way must not share it...
#[middleware]
pub async fn remember_api_source(request: Request, next: Next) -> laravel::Result<Response> {
    let user: Option<User> = request.user().await?;
    let token = request.extension::<CurrentToken>().map(|token| token.name.clone());

    activity::remember_source(Source {
        user: user.map(|user| (user.id, user.name)),
        token,
        ip: Some(request.ip()),
        user_agent: request
            .header("user-agent")
            .map(|agent| activity::truncate(agent.to_owned())),
    });

    Ok(next
        .run(request)
        .await
        .with_header("cache-control", "private, no-cache")
        .with_header("vary", "Authorization, Origin"))
}

/// Limits requests by token, or by address for guests...
#[middleware]
pub async fn throttle_api(config: Section<Api>, request: Request, next: Next) -> laravel::Result<Response> {
    let throttle = Throttle::per_minute(config.requests_per_minute).bucket("api");
    let throttle = match request.extension::<CurrentToken>() {
        Some(token) => throttle.by(format!("token:{}", token.id)),
        None => throttle,
    };

    throttle.handle(request, next).await
}

/// For what guests get nothing of...
#[middleware]
pub async fn require_token(request: Request, next: Next) -> laravel::Result<Response> {
    if request.extension::<CurrentToken>().is_none() {
        return Err(unauthenticated("This needs an API token."));
    }

    Ok(next.run(request).await)
}

/// For what changes something; the user's role is checked after, by the same policies as in the admin...
#[middleware]
pub async fn require_write(request: Request, next: Next) -> laravel::Result<Response> {
    match request.extension::<CurrentToken>() {
        None => Err(unauthenticated("This needs an API token.")),
        Some(token) if token.access != TokenAccess::Write => Err(laravel::abort_with(403, "This token can only read.")),
        Some(_) => Ok(next.run(request).await),
    }
}
