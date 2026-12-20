use laravel::config::Section;
use laravel::time::ExactDuration;

/// The page cache keeps the public site's finished pages for guests (`support::page_cache`)...
#[derive(Debug, Clone, Section)]
pub struct PageCache {
    #[env("PAGE_CACHE", default = true)]
    pub enabled: bool,
    /// How long a page stays cached at most; any change on the site drops every page sooner...
    #[env("PAGE_CACHE_TTL", seconds, default = 3600)]
    pub ttl: ExactDuration,
}
