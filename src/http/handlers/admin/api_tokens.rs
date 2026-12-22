use laravel::auth::Authenticated;
use laravel::crypt;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::{Timestamp, ToSpan};
use laravel::view::View;
use serde::Serialize;

use crate::http::handlers::admin::users;
use crate::models::{ApiToken, ApiTokenPolicy, SiteSettings, TokenAccess, User};

const LIFETIMES: [(&str, &str); 4] = [
    ("30", "30 days"),
    ("90", "90 days"),
    ("365", "A year"),
    ("never", "It doesn't"),
];

#[laravel::input]
#[validate(authenticated)]
pub struct StoreApiToken {
    #[validate(required, max_length(100))]
    name: String,
    #[validate(required)]
    access: TokenAccess,
    #[validate(required, one_of(["30", "90", "365", "never"]))]
    expires_in: String,
    #[validate(required, current_password)]
    current_password: Password,
}

/// The signed-in user's tokens for the API, and the one just made, once...
pub async fn index(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<View> {
    let new_token = match session.get::<String>("api_token") {
        Some(encrypted) => Some(crypt::decrypt_string(&encrypted)?),
        None => None,
    };
    let tokens = of(&user).await?;
    let api_url = laravel::url::to("/api/v1");

    Ok(view(
        "admin.api_tokens.index",
        data! { tokens, new_token, api_url, lifetimes => LIFETIMES },
    ))
}

/// Makes a token. The password proves it's the user and not someone at their unlocked screen: a token outlives the
/// session it's made in, and asks for no two-factor code...
pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<StoreApiToken>,
) -> laravel::Result<Redirect> {
    let expires_at = form
        .expires_in
        .parse::<i64>()
        .ok()
        .map(|days| (laravel::now() + days.days()).timestamp());
    let (_, token) = ApiToken::issue(&user, form.name.trim(), form.access, expires_at).await?;

    // The session is kept in the database, where a token in plain text has no place...
    Ok(redirect!(index)
        .with("status", "Token created.")
        .with("api_token", crypt::encrypt_string(&token)?))
}

/// Revokes a token: the user's own, or anyone's by an admin...
pub async fn destroy(Authenticated(user): Authenticated<User>, api_token: ApiToken) -> laravel::Result<Redirect> {
    user.authorize(ApiTokenPolicy::delete, &api_token).await?;

    let owner = api_token.user_id;
    api_token.delete().await?;

    let back = if owner == user.id {
        redirect!(index)
    } else {
        redirect!(users::edit, owner)
    };

    Ok(back.with("status", "Token revoked. It stopped working at once."))
}

/// A token as the profile and the user's page list it; no date for one never used or that doesn't expire...
#[derive(Serialize)]
pub struct Row {
    token: ApiToken,
    last_used: Option<String>,
    expires: Option<String>,
    expired: bool,
}

/// A user's tokens, the newest first...
pub async fn of(user: &User) -> laravel::Result<Vec<Row>> {
    let settings = SiteSettings::current().await?;
    let date = |at: Option<Timestamp>| at.map(|at| settings.format_date(at)).transpose();

    ApiToken::query()
        .filter(ApiToken::user_id.eq(user.id))
        .order_by(ApiToken::id.desc())
        .get()
        .await?
        .into_iter()
        .map(|token| {
            Ok(Row {
                last_used: date(token.last_used_at)?,
                expires: date(token.expires_at)?,
                expired: token.is_expired(),
                token,
            })
        })
        .collect()
}
