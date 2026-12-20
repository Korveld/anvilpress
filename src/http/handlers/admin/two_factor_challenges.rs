use laravel::auth::Auth;
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::session::Session;
use laravel::validation::{InvalidInput, invalid};
use serde_json::json;

use crate::http::handlers::admin::{dashboard, sessions};
use crate::models::User;
use crate::support::activity::{self, Subject};
use crate::support::lockout;
use crate::support::two_factor::{self, Verified};

#[laravel::input]
#[validate(anyone)]
pub struct Challenge {
    #[validate(required, max_length(32))]
    code: String,
}

/// Asks for the code after a right password; without a sign-in waiting for one, it's back to the password...
pub async fn create(session: Session) -> laravel::Result<Response> {
    if two_factor::pending(&session).is_none() {
        return Ok(redirect!(sessions::create).into_response());
    }

    Ok(view("admin.two_factor_challenges.create", ()).into_response())
}

pub async fn store(auth: Auth<User>, session: Session, Valid(form): Valid<Challenge>) -> laravel::Result<Redirect> {
    let Some(pending) = two_factor::pending(&session) else {
        return Ok(start_again());
    };
    let Some(mut user) = User::find(pending.user_id).await?.filter(User::has_two_factor) else {
        two_factor::forget(&session);
        return Ok(start_again());
    };

    // Whoever is here knows the password, so wrong codes count towards the account lock as wrong passwords do...
    if let Some(remaining) = lockout::remaining(&user.email).await? {
        two_factor::forget(&session);
        activity::record("login.locked", None, json!({ "login": user.email })).await?;

        return Ok(
            redirect!(sessions::create).with_errors(InvalidInput::new().with("email", lockout::message(remaining)))
        );
    }

    if let Err(throttled) = rate_limit::attempt(&format!("two-factor:{}", user.id), Limit::per_minute(5)).await? {
        let seconds = throttled.retry_after().as_secs().max(1);
        let unit = if seconds == 1 { "second" } else { "seconds" };
        invalid!(code => format!("Too many codes. Please try again in {seconds} {unit}."));
    }

    match two_factor::verify(&user, &form.code) {
        // Quietly: saving the step is bookkeeping, not a change the log or the page cache should hear of...
        Some(Verified::Code(step)) => {
            update!(user {
                two_factor_last_step: step
            })
            .quietly()
            .await?;
        }
        Some(Verified::RecoveryCode(left)) => {
            let remaining = left.len();
            update!(user {
                two_factor_recovery_codes: left
            })
            .quietly()
            .await?;
            activity::record_as(
                &user,
                "login.recovery_code_used",
                None,
                json!({ "remaining": remaining }),
            )
            .await?;
        }
        None => {
            lockout::record_failure(&user.email).await?;
            activity::record("login.two_factor_failed", Some(Subject::from(&user)), json!({})).await?;

            invalid!(code => "This code isn't right. Check the time on your phone, or use a recovery code.");
        }
    }

    two_factor::forget(&session);
    auth.login(&user).remember(pending.remember).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

fn start_again() -> Redirect {
    redirect!(sessions::create).with("status", "Your sign-in timed out. Enter your password again.")
}
