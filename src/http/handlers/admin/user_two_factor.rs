use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::http::handlers::admin::{profile_two_factor, users};
use crate::models::{User, UserPolicy};

/// Turns off another user's two-factor sign-in, for someone who lost their phone and their recovery codes; admins turn
/// off their own on their profile, with their password...
pub async fn destroy(Authenticated(admin): Authenticated<User>, mut target: User) -> laravel::Result<Redirect> {
    admin.authorize(UserPolicy::reset_two_factor, &target).await?;

    profile_two_factor::turn_off(&mut target).await?;

    Ok(redirect!(users::edit, &target).with("status", "Two-factor sign-in is off for this user."))
}
