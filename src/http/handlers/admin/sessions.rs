use laravel::auth::Auth;
use laravel::auth::events::{LoginFailed, LoginThrottled};
use laravel::event;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};
use laravel::view::View;
use serde_json::json;

use crate::http::handlers::admin::{dashboard, two_factor_challenges};
use crate::models::User;
use crate::support::{activity, lockout, two_factor};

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

/// Checks the password and signs the user in, or, with two-factor sign-in on, sends them on to the code. The framework's
/// `attempt` would sign them in at once, so this does its work itself: the throttle per email and IP, and the
/// `LoginFailed` and `LoginThrottled` events that the account lock and the activity log listen to...
pub async fn store(auth: Auth<User>, form: ValidRequest<Login>) -> laravel::Result<Redirect> {
    // Even the right password waits out the lock: a guesser who hit it mustn't learn that a guess was right...
    if let Some(remaining) = lockout::remaining(&form.email).await? {
        activity::record("login.locked", None, json!({ "login": form.email })).await?;
        invalid!(email => lockout::message(remaining));
    }

    let ip = form.request().ip();
    let throttle = format!("login:{}|{ip}", form.email.trim().ascii().to_lowercase());
    if let Err(throttled) = rate_limit::attempt(&throttle, Limit::per_minute(5)).await? {
        let seconds = throttled.retry_after().as_secs().max(1);
        event::dispatch(LoginThrottled {
            login: form.email.clone(),
            ip,
            retry_after: throttled.retry_after(),
        })
        .await?;

        let unit = if seconds == 1 { "second" } else { "seconds" };
        invalid!(email => format!("Too many login attempts. Please try again in {seconds} {unit}."));
    }

    let Some(user) = auth.validate(&form.email, &form.password).await? else {
        let user = User::query().filter(User::email.eq(&form.email)).first().await?;
        event::dispatch(LoginFailed {
            user,
            login: form.email.clone(),
        })
        .await?;

        invalid!(email => "These credentials do not match our records.");
    };

    rate_limit::clear(&throttle).await?;

    if user.has_two_factor() {
        two_factor::begin(form.request().session()?, &user, form.remember)?;

        return Ok(redirect!(two_factor_challenges::create));
    }

    auth.login(&user).remember(form.remember).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(redirect!(create).with("status", "You have been signed out."))
}
