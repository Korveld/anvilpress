//! Locks an account after repeated failed sign-ins. The login throttle counts an email address and an IP together,
//! so guessing one account's password from many addresses never meets it; this counts the account alone. Failures
//! for addresses that have no account count the same, so the lock doesn't tell anyone which accounts exist.

use std::time::Duration;

use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};

/// Ten failures, then one more guess every six minutes until an hour without failures has passed...
const FAILURES: Limit = Limit::per_hour(10);

/// How long the account stays locked, or `None` when it may try to sign in...
pub async fn remaining(login: &str) -> laravel::Result<Option<Duration>> {
    Ok(rate_limit::check(&key(login), FAILURES)
        .await?
        .err()
        .map(|locked| *locked.retry_after()))
}

pub async fn record_failure(login: &str) -> laravel::Result<()> {
    rate_limit::hit(&key(login), FAILURES).await
}

pub async fn clear(login: &str) -> laravel::Result<()> {
    rate_limit::clear(&key(login)).await
}

/// The message for a locked account, in whole minutes, as the wait is minutes long...
pub fn message(remaining: Duration) -> String {
    let minutes = remaining.as_secs().div_ceil(60).max(1);
    let unit = if minutes == 1 { "minute" } else { "minutes" };

    format!("Too many failed sign-ins for this account. Try again in {minutes} {unit}.")
}

fn key(login: &str) -> String {
    format!("login-lockout:{}", login.trim().ascii().to_lowercase())
}
