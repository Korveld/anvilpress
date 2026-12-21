//! Two-factor sign-in with an authenticator app: time-based codes (TOTP, RFC 6238) with SHA-1, six digits and
//! 30-second steps, which every authenticator app understands, plus single-use recovery codes for a lost phone.
//!
//! Signing in takes two requests. A right password for a user with two-factor sign-in leaves a pending sign-in in the
//! session (`begin`) instead of signing them in; the challenge page then asks for a code and signs them in.

use laravel::session::Session;
use qrcode::QrCode;
use qrcode::render::svg;
use serde::{Deserialize, Serialize};
use totp_rs::{Builder, Secret, Totp};

use crate::models::User;

pub const RECOVERY_CODES: usize = 8;

const PENDING: &str = "two_factor.pending";
/// How long the challenge page waits for a code after the password was right...
const PENDING_SECONDS: i64 = 10 * 60;

/// A sign-in whose password was right, waiting for its code...
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pending {
    pub user_id: u64,
    pub remember: bool,
    expires_at: i64,
}

/// What a submitted code turned out to be...
#[derive(Debug, PartialEq, Eq)]
pub enum Verified {
    /// A code from the app, for this time step...
    Code(i64),
    /// A recovery code; the codes that are left...
    RecoveryCode(Vec<String>),
}

/// A new secret for setting up an app: 160 random bits, as RFC 4226 recommends, in base32...
pub fn new_secret() -> String {
    Secret::generate().to_base32()
}

/// The `otpauth://` address an app reads from the QR code: the site's name and the user's email label the entry...
pub fn setup_uri(secret: &str, email: &str, site_name: &str) -> laravel::Result<String> {
    Ok(totp(secret, email, Some(site_name))?.to_url()?)
}

/// The QR code of `uri` as an inline SVG...
pub fn qr_svg(uri: &str) -> laravel::Result<String> {
    let svg = QrCode::new(uri.as_bytes())
        .map_err(|error| laravel::Error::msg(format!("the setup address doesn't fit a QR code: {error}")))?
        .render::<svg::Color>()
        .min_dimensions(200, 200)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();

    // Drop the XML declaration; the SVG goes inside an HTML page...
    Ok(svg.find("<svg").map_or(svg.clone(), |start| svg[start..].to_owned()))
}

/// Checks a code from the app or a recovery code against the user's. An app code counts only for a time step after
/// the last one accepted, so a code seen over someone's shoulder can't be used again...
pub fn verify(user: &User, input: &str) -> Option<Verified> {
    let secret = user.two_factor_secret.as_deref()?;
    let code: String = input.chars().filter(|c| !c.is_whitespace()).collect();

    if code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()) {
        let now = u64::try_from(now()).ok()?;
        let step = i64::try_from(totp(secret, "", None).ok()?.check(&code, now)?).ok()?;

        return (user.two_factor_last_step < Some(step)).then_some(Verified::Code(step));
    }

    let codes = user.two_factor_recovery_codes.as_deref()?;
    let wanted = code.to_lowercase();
    let used = codes
        .iter()
        .position(|stored| constant_time_eq::constant_time_eq(stored.as_bytes(), wanted.as_bytes()))?;

    let mut left = codes.clone();
    left.remove(used);

    Some(Verified::RecoveryCode(left))
}

/// A fresh set of recovery codes, such as `k3x9q-p2m7d`: 50 random bits each...
pub fn recovery_codes() -> Vec<String> {
    (0..RECOVERY_CODES)
        .map(|_| {
            let code = laravel::str::random(10).to_lowercase();
            format!("{}-{}", &code[..5], &code[5..])
        })
        .collect()
}

/// The secret in groups of four, for typing into an app that can't scan...
pub fn grouped(secret: &str) -> String {
    secret
        .as_bytes()
        .chunks(4)
        .map(|chunk| String::from_utf8_lossy(chunk))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Remembers a sign-in whose password was right, under a new session id...
pub fn begin(session: &Session, user: &User, remember: bool) -> laravel::Result<()> {
    session.regenerate()?;
    session.put(
        PENDING,
        Pending {
            user_id: user.id,
            remember,
            expires_at: now() + PENDING_SECONDS,
        },
    );

    Ok(())
}

/// The sign-in waiting for a code, unless it has run out of time...
pub fn pending(session: &Session) -> Option<Pending> {
    session
        .get::<Pending>(PENDING)
        .filter(|pending| pending.expires_at > now())
}

pub fn forget(session: &Session) {
    session.forget(PENDING);
}

fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

fn totp(secret: &str, account: &str, issuer: Option<&str>) -> laravel::Result<Totp> {
    let secret = Secret::try_from_base32(secret).map_err(|_| laravel::Error::msg("unreadable two-factor secret"))?;
    // Labels may not hold a colon, which separates the issuer from the account in the app...
    let issuer = issuer.map(|name| name.replace(':', ""));

    Ok(Builder::new()
        .with_secret(secret)
        .with_account_name(account.replace(':', ""))
        .with_issuer(issuer)
        .build()?)
}
