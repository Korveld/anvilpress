use std::str::FromStr;

use laravel::config::Section;

/// The security headers every response carries (`http::middleware::security_headers`).
#[derive(Debug, Clone, Section)]
pub struct Security {
    /// Whether browsers enforce the Content Security Policy, only report what it would block (in the console), or
    /// get no policy at all...
    #[env("CSP", default = Csp::On)]
    pub csp: Csp,
    /// How long, in seconds, a browser keeps to HTTPS after a visit over it; `0` makes it forget...
    #[env("HSTS_MAX_AGE", default = 31_536_000)]
    pub hsts_max_age: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Csp {
    On,
    ReportOnly,
    Off,
}

impl FromStr for Csp {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "on" | "true" | "1" => Ok(Self::On),
            "report-only" => Ok(Self::ReportOnly),
            "off" | "false" | "0" => Ok(Self::Off),
            other => Err(format!("`{other}` isn't a CSP mode: use on, report-only or off")),
        }
    }
}
