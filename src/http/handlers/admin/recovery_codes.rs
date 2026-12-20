use laravel::auth::Authenticated;
use laravel::hash::Password;
use laravel::model::update;
use laravel::prelude::*;

use crate::http::handlers::admin::profile_two_factor;
use crate::models::User;
use crate::support::two_factor;

#[laravel::input]
#[validate(authenticated, form = "recovery_codes")]
pub struct NewRecoveryCodes {
    #[validate(required, current_password)]
    password: Password,
}

/// Replaces the recovery codes, used or not; the old ones stop working...
pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(_form): Valid<NewRecoveryCodes>,
) -> laravel::Result<Redirect> {
    if !user.has_two_factor() {
        return Ok(redirect!(profile_two_factor::show));
    }

    let codes = two_factor::recovery_codes();
    update!(user {
        two_factor_recovery_codes: codes.clone()
    })
    .await?;

    Ok(redirect!(profile_two_factor::show)
        .with("status", "New recovery codes are ready. The old ones no longer work.")
        .with("recovery_codes", codes))
}
