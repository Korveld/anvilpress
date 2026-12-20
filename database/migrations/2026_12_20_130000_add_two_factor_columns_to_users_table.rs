use laravel::db::Transaction;

/// Two-factor sign-in with an authenticator app (TOTP). The secret and the recovery codes are encrypted with the app
/// key; the secret is set when setup starts and counts only once a code confirms it. The last accepted time step keeps
/// a code from being used twice...
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.text("two_factor_secret").nullable();
            table.text("two_factor_recovery_codes").nullable();
            table.timestamp("two_factor_confirmed_at").nullable();
            table.big_integer("two_factor_last_step").nullable();
        })
        .await
}
