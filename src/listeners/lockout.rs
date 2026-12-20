//! Counts failed sign-ins towards the account lock (`support::lockout`) and forgets them once the user gets in.

use laravel::auth::events::{LoggedIn, LoginFailed};
use laravel::event::{Event, listener};

use crate::models::User;
use crate::support::lockout;

#[listener]
pub async fn count_failed_sign_in(event: Event<LoginFailed<User>>) -> laravel::Result<()> {
    lockout::record_failure(&event.login).await
}

#[listener]
pub async fn forget_failed_sign_ins(event: Event<LoggedIn<User>>) -> laravel::Result<()> {
    lockout::clear(&event.user.email).await
}
