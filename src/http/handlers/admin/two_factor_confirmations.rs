use laravel::auth::Authenticated;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::admin::profile_two_factor;
use crate::models::User;
use crate::support::two_factor::{self, Verified};

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmTwoFactor {
    #[validate(required, max_length(32))]
    code: String,
}

/// Turns two-factor sign-in on once a code shows the app holds the secret, and hands out the recovery codes...
pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<ConfirmTwoFactor>,
) -> laravel::Result<Redirect> {
    if user.has_two_factor() || user.two_factor_secret.is_none() {
        return Ok(redirect!(profile_two_factor::show));
    }

    let Some(Verified::Code(step)) = two_factor::verify(&user, &form.code) else {
        invalid!(code => "This code isn't right. Check that the app shows AnvilPress and the time on your phone is right.");
    };

    let codes = two_factor::recovery_codes();
    update!(user {
        two_factor_confirmed_at: laravel::now(),
        two_factor_recovery_codes: codes.clone(),
        two_factor_last_step: step,
    })
    .await?;

    Ok(redirect!(profile_two_factor::show)
        .with("status", "Two-factor sign-in is on.")
        .with("recovery_codes", codes))
}
