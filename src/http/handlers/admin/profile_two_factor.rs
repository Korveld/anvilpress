use laravel::auth::Authenticated;
use laravel::hash::Password;
use laravel::model::update;
use laravel::prelude::*;
use laravel::session::Session;
use laravel::time::Timestamp;
use laravel::view::{Html, View};

use crate::models::{SiteSettings, User};
use crate::support::two_factor;

#[laravel::input]
#[validate(authenticated, form = "disable_two_factor")]
pub struct DisableTwoFactor {
    #[validate(required, current_password)]
    current_password: Password,
}

/// The signed-in user's two-factor sign-in: off, being set up (the QR code and the key), or on...
pub async fn show(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<View> {
    let settings = SiteSettings::current().await?;
    let new_codes: Option<Vec<String>> = session.get("recovery_codes");
    let codes_left = user.two_factor_recovery_codes.as_ref().map_or(0, |codes| codes.len());
    let enabled_on = match user.two_factor_confirmed_at {
        Some(at) => Some(settings.format_date(at)?),
        None => None,
    };

    let (qr, key) = match (&user.two_factor_secret, user.has_two_factor()) {
        (Some(secret), false) => {
            let uri = two_factor::setup_uri(secret, &user.email, &settings.name)?;
            (Some(two_factor::qr_svg(&uri)?), Some(two_factor::grouped(secret)))
        }
        _ => (None, None),
    };

    Ok(view(
        "admin.two_factor.show",
        data! { enabled => user.has_two_factor(), enabled_on, key, new_codes, codes_left, codes_total => two_factor::RECOVERY_CODES },
    )
    .with_html("qr", Html::raw(qr.unwrap_or_default())))
}

/// Starts setup with a new secret; it counts only once a code from the app confirms it...
pub async fn store(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    if user.has_two_factor() {
        return Ok(redirect!(show));
    }

    update!(user {
        two_factor_secret: two_factor::new_secret()
    })
    .quietly()
    .await?;

    Ok(redirect!(show))
}

/// Turns two-factor sign-in off; the password proves it's the user and not someone at their unlocked screen...
pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Valid(_form): Valid<DisableTwoFactor>,
) -> laravel::Result<Redirect> {
    turn_off(&mut user).await?;

    Ok(redirect!(show).with(
        "status",
        "Two-factor sign-in is off. Your password alone signs you in now.",
    ))
}

/// Clears the secret, the recovery codes and the confirmation; also for an admin helping a user who lost their phone...
pub async fn turn_off(user: &mut User) -> laravel::Result<()> {
    update!(user {
        two_factor_secret: None::<String>,
        two_factor_recovery_codes: None::<Vec<String>>,
        two_factor_confirmed_at: None::<Timestamp>,
        two_factor_last_step: None::<i64>,
    })
    .await?;

    Ok(())
}
