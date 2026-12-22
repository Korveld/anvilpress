//! Themes change how the public site looks without touching the core, as WordPress themes do. A theme is a folder
//! `themes/{slug}/` with a manifest (`theme.toml`), templates (`views/`), static files (`assets/`) and a
//! `screenshot.png`. Each theme's templates are a view namespace named after its slug, so an application overrides
//! one of them in `resources/views/vendor/{slug}/` without editing the theme.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use laravel::container::Registrar;
use laravel::view::minijinja::value::{Rest, Value};
use laravel::view::minijinja::{self, Environment, ErrorKind, State};
use laravel::view::{IntoViewData, View};
use serde::{Deserialize, Serialize};

use crate::models::SiteSettings;

/// The base theme, active until an admin picks another and used whenever the chosen one is gone...
pub const DEFAULT: &str = "anvil";

/// A theme's `theme.toml`: what the admin shows about it and the menu locations its templates fill...
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub menus: Vec<MenuLocation>,
}

/// A place in the theme's templates for a menu, such as `primary` in the header, written as `[[menus]]`...
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuLocation {
    pub location: String,
    pub name: String,
}

/// An installed theme. Templates see it as `theme`, with its slug and manifest...
#[derive(Debug, Clone, Serialize)]
pub struct Theme {
    pub slug: String,
    #[serde(flatten)]
    pub manifest: Manifest,
    pub has_screenshot: bool,
    #[serde(skip)]
    pub directory: PathBuf,
}

/// A folder in `themes/` that isn't a usable theme, kept to show the admin what's wrong with it...
#[derive(Debug, Clone, Serialize)]
pub struct BrokenTheme {
    pub folder: String,
    pub error: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    #[error("`{0}` isn't a theme slug: name the folder with lowercase letters, digits and hyphens")]
    InvalidSlug(String),
    #[error("theme.toml is missing")]
    MissingManifest,
    #[error("theme.toml can't be read: {0}")]
    UnreadableManifest(#[from] std::io::Error),
    #[error("theme.toml is invalid: {0}")]
    InvalidManifest(#[from] toml::de::Error),
    #[error("theme.toml needs a name and a version")]
    MissingName,
    #[error("the menu location `{0}` isn't a slug: use lowercase letters, digits, hyphens and underscores")]
    InvalidMenuLocation(String),
    #[error("the menu location `{0}` is listed twice")]
    DuplicateMenuLocation(String),
    #[error("views/index.html is missing: every theme needs it")]
    MissingIndex,
    #[error("a theme with the slug `{0}` is already installed in another folder")]
    DuplicateSlug(String),
}

/// No theme could be loaded, so the public site has nothing to render with...
#[derive(Debug, thiserror::Error)]
#[error("no theme is installed: put one in the themes folder, such as themes/anvil")]
pub struct NoTheme;

/// What a request shows, which picks the theme's template the way WordPress's template hierarchy does: the most
/// specific template the theme has, then more general ones, and `index` last...
#[derive(Debug, Clone, Copy)]
pub enum Template<'a> {
    /// The home page: the latest posts, or the page with this slug when a page is chosen in the Reading settings...
    FrontPage(Option<&'a str>),
    /// The list of the latest posts, on the home page or at `/blog`...
    Home,
    Single(&'a str),
    Page(&'a str),
    Category(&'a str),
    Tag(&'a str),
    Search,
    NotFound,
}

impl Template<'_> {
    pub fn names(self) -> Vec<String> {
        let mut names = match self {
            Self::FrontPage(None) => vec!["front-page".to_owned(), "home".to_owned()],
            Self::FrontPage(Some(slug)) => vec!["front-page".to_owned(), format!("page-{slug}"), "page".to_owned()],
            Self::Home => vec!["home".to_owned()],
            Self::Single(slug) => vec![format!("single-{slug}"), "single".to_owned()],
            Self::Page(slug) => vec![format!("page-{slug}"), "page".to_owned()],
            Self::Category(slug) => vec![format!("category-{slug}"), "category".to_owned(), "archive".to_owned()],
            Self::Tag(slug) => vec![format!("tag-{slug}"), "tag".to_owned(), "archive".to_owned()],
            Self::Search => vec!["search".to_owned()],
            Self::NotFound => vec!["404".to_owned()],
        };
        names.push("index".to_owned());
        names
    }

    /// The kind of page without its slug, as the `head` hook tells plugins...
    pub fn kind(self) -> &'static str {
        match self {
            Self::FrontPage(_) => "front-page",
            Self::Home => "home",
            Self::Single(_) => "single",
            Self::Page(_) => "page",
            Self::Category(_) => "category",
            Self::Tag(_) => "tag",
            Self::Search => "search",
            Self::NotFound => "404",
        }
    }
}

impl Theme {
    /// Reads the theme in `directory`, whose folder name is the theme's slug...
    pub fn load(directory: &Path) -> Result<Self, ThemeError> {
        let slug = directory
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !is_slug(&slug, &['-']) {
            return Err(ThemeError::InvalidSlug(slug));
        }

        let manifest_path = directory.join("theme.toml");
        if !manifest_path.is_file() {
            return Err(ThemeError::MissingManifest);
        }
        let manifest: Manifest = toml::from_str(&std::fs::read_to_string(manifest_path)?)?;
        if manifest.name.trim().is_empty() || manifest.version.trim().is_empty() {
            return Err(ThemeError::MissingName);
        }
        for (index, menu) in manifest.menus.iter().enumerate() {
            if !is_slug(&menu.location, &['-', '_']) {
                return Err(ThemeError::InvalidMenuLocation(menu.location.clone()));
            }
            if manifest.menus[..index]
                .iter()
                .any(|other| other.location == menu.location)
            {
                return Err(ThemeError::DuplicateMenuLocation(menu.location.clone()));
            }
        }

        if !directory.join("views/index.html").is_file() {
            return Err(ThemeError::MissingIndex);
        }

        Ok(Self {
            slug,
            manifest,
            has_screenshot: directory.join("screenshot.png").is_file(),
            directory: directory.to_owned(),
        })
    }

    /// Renders the most specific template the theme has for `template`...
    pub fn view(&self, template: Template<'_>, data: impl IntoViewData) -> View {
        laravel::view::view(self.template(&template.names()), data)
    }

    /// The view name of the first of `names` the theme has, or its `index`...
    pub fn template(&self, names: &[String]) -> String {
        self.first_template(names)
            .unwrap_or_else(|| format!("{}::index", self.slug))
    }

    fn first_template(&self, names: &[String]) -> Option<String> {
        names
            .iter()
            .map(|name| format!("{}::{name}", self.slug))
            .find(|name| laravel::view::exists(name))
    }

    /// A static file of the theme, in `assets/`; none for a path that could leave the folder...
    pub fn asset(&self, path: &str) -> Option<PathBuf> {
        let parts: Vec<&str> = path.split('/').collect();
        let valid = parts
            .iter()
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', ':']));

        valid.then(|| {
            parts
                .iter()
                .fold(self.directory.join("assets"), |path, part| path.join(part))
        })
    }

    /// The address of a static file, with the time it last changed so browsers fetch it again after an edit...
    pub fn asset_url(&self, path: &str) -> String {
        let url = laravel::url::to(&format!("/themes/{}/{}", self.slug, path.trim_start_matches('/')));
        let changed = self
            .asset(path.trim_start_matches('/'))
            .and_then(|file| file.metadata().ok())
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok());

        match changed {
            Some(changed) => format!("{url}?v={}", changed.as_secs()),
            None => url,
        }
    }

    pub fn screenshot(&self) -> PathBuf {
        self.directory.join("screenshot.png")
    }
}

/// Every theme found when the application started, and the folders that aren't usable themes...
#[derive(Debug, Default)]
pub struct Themes {
    installed: Vec<Arc<Theme>>,
    broken: Vec<BrokenTheme>,
}

impl Themes {
    /// Reads every folder in `roots`, in order; a slug found again in a later root is reported, not replaced...
    pub fn scan(roots: &[PathBuf]) -> Self {
        let mut themes = Self::default();

        for root in roots {
            let Ok(entries) = std::fs::read_dir(root) else {
                continue;
            };
            let mut folders: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .filter(|path| {
                    !path
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with('.'))
                })
                .collect();
            folders.sort();

            for folder in folders {
                let loaded = Theme::load(&folder).and_then(|theme| match themes.get(&theme.slug) {
                    Some(_) => Err(ThemeError::DuplicateSlug(theme.slug)),
                    None => Ok(theme),
                });
                match loaded {
                    Ok(theme) => themes.installed.push(Arc::new(theme)),
                    Err(error) => themes.broken.push(BrokenTheme {
                        folder: folder.display().to_string(),
                        error: error.to_string(),
                    }),
                }
            }
        }

        themes
    }

    pub fn installed(&self) -> &[Arc<Theme>] {
        &self.installed
    }

    pub fn broken(&self) -> &[BrokenTheme] {
        &self.broken
    }

    pub fn get(&self, slug: &str) -> Option<&Arc<Theme>> {
        self.installed.iter().find(|theme| theme.slug == slug)
    }

    /// The theme the site renders with: the chosen one, or the base theme when it's gone, or any theme at all...
    pub fn active(&self, chosen: &str) -> Option<&Arc<Theme>> {
        self.get(chosen)
            .or_else(|| self.get(DEFAULT))
            .or_else(|| self.installed.first())
    }
}

/// The active theme for this request, from the site's settings...
#[laravel::once]
pub async fn active() -> laravel::Result<Option<Arc<Theme>>> {
    let themes = laravel::resolve::<Themes>().await?;
    let chosen = SiteSettings::current().await?.theme;

    Ok(themes.active(&chosen).cloned())
}

/// The active theme, for pages that can't render without one...
pub async fn current() -> laravel::Result<Arc<Theme>> {
    Ok(active().await?.ok_or(NoTheme)?)
}

/// Finds the installed themes, makes each one's templates a view namespace and gives templates the theme helpers...
pub fn register(app: &mut Registrar) {
    let base_path = app.config().app.base_path.clone();
    let roots: Vec<PathBuf> = app
        .config()
        .section::<crate::config::themes::Themes>()
        .paths
        .iter()
        .map(|path| base_path.join(path))
        .collect();
    let themes = Arc::new(Themes::scan(&roots));

    for theme in themes.installed() {
        app.views().namespace(&theme.slug, theme.directory.join("views"));
    }

    let helpers = Arc::clone(&themes);
    app.views()
        .minijinja(move |environment| add_helpers(environment, &helpers));
    app.instance_as::<Themes>(themes);
}

/// Logs the folders that aren't usable themes, so a broken theme is noticed before an admin opens the themes page...
pub fn report_broken(themes: &Themes) {
    for broken in themes.broken() {
        tracing::warn!(folder = %broken.folder, error = %broken.error, "skipped a theme that can't be loaded");
    }
}

fn add_helpers(environment: &mut Environment<'static>, themes: &Arc<Themes>) {
    // A theme's templates name their siblings without the namespace, so a theme keeps working when its folder is renamed...
    environment.set_path_join_callback(|name, parent| match parent.split_once("::") {
        Some((namespace, _)) if !name.contains("::") => Cow::Owned(format!("{namespace}::{name}")),
        _ => Cow::Borrowed(name),
    });

    let assets = Arc::clone(themes);
    environment.add_function(
        "theme_asset",
        move |state: &State, path: &str| -> Result<String, minijinja::Error> {
            Ok(theme_in(state, &assets)?.asset_url(path))
        },
    );

    // `menu("primary")`: the tree of links in a location, or nothing when no menu is there...
    environment.add_function("menu", |state: &State, location: &str| -> Value {
        state
            .lookup("menus")
            .and_then(|menus| menus.get_attr(location).ok())
            .filter(|menu| !menu.is_undefined() && !menu.is_none())
            .unwrap_or_else(|| Value::from(Vec::<Value>::new()))
    });

    let templates = Arc::clone(themes);
    environment.add_function(
        "theme_template",
        move |state: &State, names: Rest<String>| -> Result<Option<String>, minijinja::Error> {
            Ok(theme_in(state, &templates)?.first_template(&names))
        },
    );
}

/// The theme a template renders with: the `theme` the request shares...
fn theme_in<'a>(state: &State, themes: &'a Themes) -> Result<&'a Arc<Theme>, minijinja::Error> {
    let slug = state
        .lookup("theme")
        .and_then(|theme| theme.get_attr("slug").ok())
        .and_then(|slug| slug.as_str().map(str::to_owned));

    slug.as_deref()
        .and_then(|slug| themes.get(slug))
        .ok_or_else(|| minijinja::Error::new(ErrorKind::InvalidOperation, "no theme is active for this page"))
}

fn is_slug(value: &str, separators: &[char]) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || separators.contains(&c))
}
