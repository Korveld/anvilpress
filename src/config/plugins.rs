use laravel::config::Section;

/// Where plugins are installed and how far each may go...
#[derive(Debug, Clone, Section)]
pub struct Plugins {
    /// Folders the plugins are installed in, relative to the base path, scanned when the application starts...
    #[env("PLUGINS_PATHS", separator = ",", default = vec!["plugins".to_owned()])]
    pub paths: Vec<String>,
    /// How long one call into a plugin may run, host functions included...
    #[env("PLUGIN_TIMEOUT_MS", default = 1000)]
    pub timeout_ms: u64,
    /// The memory one instance of a plugin may grow to...
    #[env("PLUGIN_MEMORY_MB", default = 32)]
    pub memory_mb: u32,
    /// Calls in a row that may fail before the plugin is turned off...
    #[env("PLUGIN_MAX_FAILURES", default = 5)]
    pub max_failures: u32,
}
