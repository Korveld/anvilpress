use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::rate_limit::Limit;
use laravel::validation::invalid;
use laravel::view::View;
use serde_json::json;

use crate::http::handlers::admin::dashboard;
use crate::models::User;
use crate::support::{activity, lockout};

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn create() -> View {
    view("admin.sessions.create", ())
}

pub async fn store(auth: Auth<User>, Valid(form): Valid<Login>) -> laravel::Result<Redirect> {
    // Even the right password waits out the lock: a guesser who hit it mustn't learn that a guess was right...
    if let Some(remaining) = lockout::remaining(&form.email).await? {
        activity::record("login.locked", None, json!({ "login": form.email })).await?;
        invalid!(email => lockout::message(remaining));
    }

    auth.attempt(&form.email, &form.password)
        .remember(form.remember)
        .throttle(Limit::per_minute(5))
        .await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(redirect!(create).with("status", "You have been signed out."))
}
