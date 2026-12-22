use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::ToSpan;

use crate::models::{ApiToken, TokenAccess, User};

/// The token a request to the API came with, for middleware and handlers...
#[derive(Clone, Debug)]
pub struct CurrentToken {
    pub id: u64,
    pub name: String,
    pub access: TokenAccess,
}

/// Signs API requests in by `Authorization: Bearer`. A request without a token is a guest's; one with a token that's
/// unknown, revoked or expired is refused rather than treated as a guest's, so a client notices...
#[singleton]
pub struct ApiTokens;

impl RequestGuard for ApiTokens {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token().map(str::to_owned) else {
            return Ok(None);
        };
        let Some(mut token) = ApiToken::find_by_token(&token)
            .await?
            .filter(|token| !token.is_expired())
        else {
            return Err(unauthenticated("This token is wrong, revoked or expired."));
        };
        let user = User::find_or_fail(token.user_id).await?;

        // Once a minute is enough to see whether a token is in use...
        let now = laravel::now();
        if token
            .last_used_at
            .is_none_or(|at| at < (now.clone() - 1.minute()).timestamp())
        {
            update!(token { last_used_at: now }).quietly().await?;
        }

        request.extensions_mut().insert(CurrentToken {
            id: token.id,
            name: token.name,
            access: token.access,
        });

        Ok(Some(user))
    }
}

pub fn unauthenticated(message: &'static str) -> laravel::Error {
    laravel::abort_with(401, message).with_header("WWW-Authenticate", "Bearer")
}
