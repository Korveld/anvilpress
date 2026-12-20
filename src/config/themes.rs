use laravel::config::Section;

/// Folders the themes are installed in, relative to the base path, scanned when the application starts...
#[derive(Debug, Clone, Section)]
pub struct Themes {
    #[env("THEMES_PATHS", separator = ",", default = vec!["themes".to_owned()])]
    pub paths: Vec<String>,
}
