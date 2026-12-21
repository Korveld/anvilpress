use laravel::console::{Console, command};
use serde_json::json;

use crate::support::{activity, lockout};

/// Let an account sign in again after too many failed attempts locked it.
#[command("user:unlock")]
async fn unlock_user(
    /// The email address the account signs in with.
    email: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let email = email.trim().to_lowercase();

    if lockout::remaining(&email).await?.is_none() {
        console.info(format!("{email} isn't locked."));

        return Ok(0);
    }

    lockout::clear(&email).await?;
    activity::record("login.unlocked", None, json!({ "login": email })).await?;

    console.success(format!("{email} may sign in again."));

    Ok(0)
}
