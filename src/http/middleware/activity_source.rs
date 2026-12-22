use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::User;
use crate::support::activity::{self, Source};

/// Remembers who makes an admin request and from where, so the activity log can name them...
#[middleware]
pub async fn remember_activity_source(request: Request, next: Next) -> laravel::Result<Response> {
    let user: Option<User> = request.user().await?;

    activity::remember_source(Source {
        user: user.map(|user| (user.id, user.name)),
        token: None,
        ip: Some(request.ip()),
        user_agent: request
            .header("user-agent")
            .map(|agent| activity::truncate(agent.to_owned())),
    });

    Ok(next.run(request).await)
}
