use laravel::config::Section;

/// The JSON API (`/api/v1`); which sites' scripts may call it is in `cors`...
#[derive(Debug, Clone, Section)]
pub struct Api {
    /// Requests a minute from one token, or from one address without a token...
    #[env("API_REQUESTS_PER_MINUTE", default = 120)]
    pub requests_per_minute: u32,
}
