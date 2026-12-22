//! WebAssembly plugins, run with Extism. A plugin is a folder `plugins/{slug}/` with a manifest, `plugin.toml`, and
//! its module, `plugin.wasm`; folders are read when the application starts, and one that can't be loaded is left out
//! and reported, never stopping the site.
//!
//! A plugin takes part through hooks (`support::hooks`): for each hook its manifest lists it exports a function of the
//! same name (`content.render` → `content_render`) that gets the hook's JSON and answers with JSON. A turned-on
//! plugin's functions are hooks' handlers under the owner `plugin:{slug}`. Every call runs under the plugin's limits
//! (`runtime`), and a plugin whose calls fail too many times in a row is turned off.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, RwLock};

use laravel::container::Registrar;
use laravel::model::update;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

pub mod content;
pub mod fields;
mod host;
pub mod manifest;
pub mod meta;
pub mod pages;
pub mod runtime;
pub mod shortcodes;
pub mod widgets;

use anvilpress_plugin_api::admin::{ADMIN_ACTION, ADMIN_PAGE, DASHBOARD_CARD, LIST_COLUMN};
use anvilpress_plugin_api::{RENDER_BLOCK, RENDER_SHORTCODE};
use manifest::{MAX_MANIFEST_BYTES, Manifest, ManifestError, Subscription};
use runtime::{Identity, Limits, Runtime};

use crate::models::Plugin;
use crate::support::activity::{self, Subject};
use crate::support::hooks::{self, Handler, Hooks, Reply};
use crate::support::page_cache;

/// A module larger than this isn't loaded...
const MAX_WASM_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    #[error("{0:?} isn't a plugin's folder name: use lowercase letters, digits and hyphens")]
    InvalidSlug(String),
    #[error("there is no plugin.toml")]
    NoManifest,
    #[error("there is no plugin.wasm")]
    NoModule,
    #[error("{0} is too large")]
    TooLarge(&'static str),
    #[error(transparent)]
    Manifest(#[from] ManifestError),
    #[error("plugin.wasm can't be loaded: {0}")]
    Module(String),
    #[error("the plugin handles {hook} but exports no function {export}")]
    MissingExport { hook: String, export: String },
    #[error("the page {page} shows admin/{file}, which isn't there")]
    MissingFrame { page: String, file: String },
    #[error("another plugin is already installed as {0}")]
    DuplicateSlug(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// A plugin that loaded, turned on or not...
pub struct InstalledPlugin {
    pub slug: String,
    pub directory: PathBuf,
    pub manifest: Manifest,
    identity: Arc<Identity>,
    runtime: Arc<Runtime>,
    enabled: AtomicBool,
    failures: AtomicU32,
    max_failures: u32,
    last_error: RwLock<Option<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Off,
    On,
    /// Turned on, but it asks for permissions an admin hasn't confirmed (it was updated): off until they do...
    NeedsApproval,
    /// Turned off after failing too often...
    Failed,
}

/// A folder in a plugins folder that isn't a usable plugin, and why...
#[derive(Debug, Clone, Serialize)]
pub struct BrokenPlugin {
    pub folder: String,
    pub error: String,
}

impl InstalledPlugin {
    /// Reads, checks and compiles the plugin in `directory`, whose folder name is its slug...
    pub fn load(directory: &Path, limits: Limits) -> Result<Self, PluginError> {
        let slug = directory
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !is_slug(&slug) {
            return Err(PluginError::InvalidSlug(slug));
        }

        let manifest = Manifest::parse(&read_limited(
            &directory.join("plugin.toml"),
            MAX_MANIFEST_BYTES,
            "plugin.toml",
            PluginError::NoManifest,
        )?)?;
        let wasm = read_bytes_limited(&directory.join("plugin.wasm"), MAX_WASM_BYTES)?;

        let identity = Arc::new(Identity {
            slug: slug.clone(),
            permissions: manifest.permissions.clone(),
            panels: manifest.panels.clone(),
            settings: RwLock::new(Map::new()),
        });
        let runtime = Runtime::compile(wasm, &identity, limits).map_err(PluginError::Module)?;
        let mut needed: Vec<(String, String)> = manifest
            .hooks
            .iter()
            .map(|subscription| (subscription.name.clone(), subscription.export()))
            .collect();
        if !manifest.blocks.is_empty() {
            needed.push(("blocks".to_owned(), RENDER_BLOCK.to_owned()));
        }
        if !manifest.shortcodes.is_empty() {
            needed.push(("shortcodes".to_owned(), RENDER_SHORTCODE.to_owned()));
        }
        if manifest.pages.iter().any(|page| page.frame.is_none()) {
            needed.push(("admin pages".to_owned(), ADMIN_PAGE.to_owned()));
        }
        if manifest.pages.iter().any(|page| !page.actions.is_empty()) {
            needed.push(("admin pages' actions".to_owned(), ADMIN_ACTION.to_owned()));
        }
        if !manifest.cards.is_empty() {
            needed.push(("dashboard cards".to_owned(), DASHBOARD_CARD.to_owned()));
        }
        if !manifest.columns.is_empty() {
            needed.push(("list columns".to_owned(), LIST_COLUMN.to_owned()));
        }
        for (hook, export) in needed {
            if !runtime.exports(&export) {
                return Err(PluginError::MissingExport { hook, export });
            }
        }
        for page in &manifest.pages {
            if let Some(file) = &page.frame
                && !directory.join("admin").join(file).is_file()
            {
                return Err(PluginError::MissingFrame {
                    page: page.slug.clone(),
                    file: file.clone(),
                });
            }
        }

        Ok(Self {
            slug,
            directory: directory.to_path_buf(),
            manifest,
            identity,
            runtime: Arc::new(runtime),
            enabled: AtomicBool::new(false),
            failures: AtomicU32::new(0),
            max_failures: limits.max_failures,
            last_error: RwLock::new(None),
        })
    }

    /// A file in the plugin's `assets/`, or nothing for a path that would leave it...
    pub fn asset(&self, path: &str) -> Option<PathBuf> {
        self.file_in("assets", path)
    }

    /// A file in the plugin's `admin/`, which its pages' frames load, or nothing for a path that would leave it...
    pub fn ui_file(&self, path: &str) -> Option<PathBuf> {
        self.file_in("admin", path)
    }

    fn file_in(&self, folder: &str, path: &str) -> Option<PathBuf> {
        let parts: Vec<&str> = path.split('/').collect();
        let valid = parts
            .iter()
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', ':']));

        valid.then(|| {
            parts
                .iter()
                .fold(self.directory.join(folder), |path, part| path.join(part))
        })
    }

    /// The address of a file in the plugin's `assets/`, with the time it last changed, as themes' files have...
    pub fn asset_url(&self, path: &str) -> String {
        let url = laravel::url::to(&format!("/plugins/{}/{}", self.slug, path.trim_start_matches('/')));
        let changed = self
            .asset(path.trim_start_matches('/'))
            .and_then(|file| file.metadata().ok())
            .and_then(|metadata| metadata.modified().ok())
            .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok());

        match changed {
            Some(changed) => format!("{url}?v={}", changed.as_secs()),
            None => url,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    /// Why its last failed call failed, until a call succeeds...
    pub fn last_error(&self) -> Option<String> {
        self.last_error
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// The owner of the plugin's handlers in the hooks...
    pub fn owner(&self) -> String {
        format!("plugin:{}", self.slug)
    }

    /// Turns the plugin on with its settings: its functions become handlers of the hooks it lists. What the site
    /// shows changes with it, so the cached pages go.
    pub async fn enable(self: &Arc<Self>, settings: Map<String, Value>) -> laravel::Result<()> {
        let hooks = laravel::resolve::<Hooks>().await?;
        hooks.remove_owner(&self.owner());
        *self
            .identity
            .settings
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = settings;
        self.failures.store(0, Ordering::Release);

        for subscription in &self.manifest.hooks {
            hooks
                .add(
                    &subscription.name,
                    &self.owner(),
                    subscription.priority,
                    self.handler(subscription),
                )
                .expect("the manifest's hooks are checked when it's read");
        }
        self.enabled.store(true, Ordering::Release);

        page_cache::flush().await
    }

    pub async fn disable(&self) -> laravel::Result<()> {
        laravel::resolve::<Hooks>().await?.remove_owner(&self.owner());
        self.enabled.store(false, Ordering::Release);

        page_cache::flush().await
    }

    /// The settings the plugin reads now...
    pub fn settings(&self) -> Map<String, Value> {
        self.identity
            .settings
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Replaces the settings the plugin reads, as when an admin saves them...
    pub fn update_settings(&self, settings: Map<String, Value>) {
        *self
            .identity
            .settings
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = settings;
    }

    fn handler(self: &Arc<Self>, subscription: &Subscription) -> Handler {
        let plugin = Arc::clone(self);
        let hook = Arc::<str>::from(subscription.name.as_str());
        let export = Arc::<str>::from(subscription.export());
        let action = hooks::catalog::ACTIONS.contains(&subscription.name.as_str());

        Arc::new(move |mut input: Value| {
            let plugin = Arc::clone(&plugin);
            let hook = Arc::clone(&hook);
            let export = Arc::clone(&export);
            Box::pin(async move {
                plugin
                    .give_meta(&hook, &mut input)
                    .await
                    .map_err(|error| format!("its metadata couldn't be read: {error}"))?;
                let answer = plugin.call(&export, &input).await.and_then(|output| {
                    if action {
                        return Ok(Reply::Value(json!({})));
                    }
                    serde_json::from_slice::<Reply>(&output)
                        .map_err(|error| format!("{export} didn't answer with a value: {error}"))
                });

                match answer {
                    Ok(reply) => {
                        plugin.succeeded();
                        Ok(reply)
                    }
                    Err(error) => {
                        plugin.failed(&error).await;
                        Err(error)
                    }
                }
            })
        })
    }

    /// Calls one of the plugin's functions with a JSON value and returns what it answered...
    pub async fn call(&self, export: &str, input: &Value) -> Result<Vec<u8>, String> {
        let input = serde_json::to_vec(input).map_err(|error| error.to_string())?;

        self.runtime.call(export, input).await
    }

    /// Calls one of the plugin's functions and reads its answer with `check`; a call that fails or an answer that
    /// isn't what was asked for counts towards turning the plugin off...
    pub async fn ask<A: DeserializeOwned, T>(
        &self,
        export: &str,
        request: &impl Serialize,
        check: impl FnOnce(A) -> Result<T, String>,
    ) -> Result<T, String> {
        let input = serde_json::to_value(request).map_err(|error| error.to_string())?;
        let answer = self.call(export, &input).await.and_then(|output| {
            serde_json::from_slice::<A>(&output)
                .map_err(|error| error.to_string())
                .and_then(check)
                .map_err(|error| format!("{export} answered with something else: {error}"))
        });

        match &answer {
            Ok(_) => self.succeeded(),
            Err(error) => self.failed(error).await,
        }

        answer
    }

    fn succeeded(&self) {
        self.failures.store(0, Ordering::Release);
        *self.last_error.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// Counts a failed call; the one that reaches the limit turns the plugin off and says so in the activity log...
    async fn failed(&self, error: &str) {
        *self.last_error.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(error.to_owned());
        let failures = self.failures.fetch_add(1, Ordering::AcqRel) + 1;
        tracing::warn!(plugin = %self.slug, failures, error, "a plugin's call failed");

        if failures != self.max_failures || !self.is_enabled() {
            return;
        }
        if let Err(error) = self.disable().await {
            tracing::error!(plugin = %self.slug, %error, "couldn't turn off a failing plugin");
        }
        tracing::error!(plugin = %self.slug, failures, "turned off a plugin that kept failing");
        if let Err(error) = self.record_failure(failures, error).await {
            tracing::error!(plugin = %self.slug, %error, "couldn't record a plugin that was turned off");
        }
    }

    /// Keeps it off after a restart, with the reason for the plugins page, and says so in the activity log...
    async fn record_failure(&self, failures: u32, error: &str) -> laravel::Result<()> {
        let error: String = error.chars().take(1_000).collect();
        let mut row = Plugin::for_slug(&self.slug).await?;
        update!(row {
            enabled: false,
            failed_at: laravel::now(),
            last_error: &error,
        })
        .await?;

        let details = json!({ "plugin": self.slug, "name": self.manifest.name, "failures": failures, "error": error });
        activity::record("plugin.failed", Some(self.subject(&row)), details).await
    }

    pub fn subject(&self, row: &Plugin) -> Subject {
        Subject::new("plugin", row.id, &self.manifest.name)
    }

    /// What the plugin reads with `setting_get`: its settings' defaults under what an admin saved...
    pub fn settings_from(&self, row: &Plugin) -> Map<String, Value> {
        fields::effective(&self.manifest.settings, &row.saved_settings())
    }

    /// Whether an admin confirmed every permission the plugin asks for now...
    pub fn permissions_confirmed(&self, row: &Plugin) -> bool {
        self.manifest
            .permissions
            .list()
            .iter()
            .all(|permission| row.permissions.contains(permission))
    }

    /// Where the plugin stands, for the plugins page...
    pub fn status(&self, row: Option<&Plugin>) -> Status {
        match row {
            _ if self.is_enabled() => Status::On,
            Some(row) if row.enabled && !self.permissions_confirmed(row) => Status::NeedsApproval,
            Some(row) if row.failed_at.is_some() => Status::Failed,
            _ => Status::Off,
        }
    }
}

/// Every plugin found when the application started, and the folders that aren't usable plugins. A plugin may be
/// added while the application runs (`add`), as the tests do; none is ever removed.
#[derive(Default)]
pub struct Plugins {
    installed: RwLock<Vec<Arc<InstalledPlugin>>>,
    broken: Vec<BrokenPlugin>,
}

impl Plugins {
    /// Reads every folder in `roots`, in order; a slug found again in a later root is reported, not replaced...
    pub fn scan(roots: &[PathBuf], limits: Limits) -> Self {
        let mut plugins = Self::default();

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
                let added = InstalledPlugin::load(&folder, limits).and_then(|plugin| plugins.add(plugin).map(drop));
                if let Err(error) = added {
                    plugins.broken.push(BrokenPlugin {
                        folder: folder.display().to_string(),
                        error: error.to_string(),
                    });
                }
            }
        }

        plugins
    }

    /// Adds a loaded plugin, turned off; a slug that's taken is refused...
    pub fn add(&self, plugin: InstalledPlugin) -> Result<Arc<InstalledPlugin>, PluginError> {
        let mut installed = self.installed.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        if installed.iter().any(|other| other.slug == plugin.slug) {
            return Err(PluginError::DuplicateSlug(plugin.slug));
        }
        let plugin = Arc::new(plugin);
        installed.push(Arc::clone(&plugin));

        Ok(plugin)
    }

    pub fn installed(&self) -> Vec<Arc<InstalledPlugin>> {
        self.installed
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn broken(&self) -> &[BrokenPlugin] {
        &self.broken
    }

    /// One of `plugin`'s shortcodes that another plugin that's on handles, with that plugin...
    pub fn shortcode_taken(&self, plugin: &InstalledPlugin) -> Option<(String, Arc<InstalledPlugin>)> {
        self.installed()
            .into_iter()
            .filter(|other| other.slug != plugin.slug && other.is_enabled())
            .find_map(|other| {
                plugin
                    .manifest
                    .shortcodes
                    .iter()
                    .find(|shortcode| {
                        other
                            .manifest
                            .shortcodes
                            .iter()
                            .any(|taken| taken.name == shortcode.name)
                    })
                    .map(|shortcode| (shortcode.name.clone(), Arc::clone(&other)))
            })
    }

    pub fn get(&self, slug: &str) -> Option<Arc<InstalledPlugin>> {
        self.installed
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .find(|plugin| plugin.slug == slug)
            .cloned()
    }
}

/// Finds the installed plugins; they start turned off...
pub fn register(app: &mut Registrar) {
    let base_path = app.config().app.base_path.clone();
    let config = app.config().section::<crate::config::plugins::Plugins>();
    let roots: Vec<PathBuf> = config.paths.iter().map(|path| base_path.join(path)).collect();
    let limits = Limits::from_config(config);

    app.instance(Plugins::scan(&roots, limits));
}

/// Turns on the plugins an admin turned on, when the application starts; one whose manifest now asks for more than
/// they confirmed waits for them. Without plugins installed, the database isn't asked.
pub async fn restore(plugins: &Plugins) -> laravel::Result<()> {
    if plugins.installed().is_empty() {
        return Ok(());
    }

    let rows = Plugin::query().filter(Plugin::enabled.eq(true)).get().await?;
    for row in rows {
        let Some(plugin) = plugins.get(&row.slug) else {
            continue;
        };
        if let Some((shortcode, owner)) = plugins.shortcode_taken(&plugin) {
            tracing::warn!(plugin = %row.slug, %shortcode, owner = %owner.slug, "a plugin's shortcode is taken; it stays off");
        } else if plugin.permissions_confirmed(&row) {
            plugin.enable(plugin.settings_from(&row)).await?;
        } else {
            tracing::warn!(plugin = %row.slug, "a plugin asks for new permissions; it stays off until an admin confirms them");
        }
    }

    Ok(())
}

/// Logs the folders that aren't usable plugins, so a broken plugin is noticed before an admin looks for it...
pub fn report_broken(plugins: &Plugins) {
    for broken in plugins.broken() {
        tracing::warn!(folder = %broken.folder, error = %broken.error, "skipped a plugin that can't be loaded");
    }
}

fn is_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !slug.starts_with('-')
}

fn read_limited(path: &Path, limit: u64, name: &'static str, missing: PluginError) -> Result<String, PluginError> {
    if !path.is_file() {
        return Err(missing);
    }
    if std::fs::metadata(path)?.len() > limit {
        return Err(PluginError::TooLarge(name));
    }

    Ok(std::fs::read_to_string(path)?)
}

fn read_bytes_limited(path: &Path, limit: u64) -> Result<Vec<u8>, PluginError> {
    if !path.is_file() {
        return Err(PluginError::NoModule);
    }
    if std::fs::metadata(path)?.len() > limit {
        return Err(PluginError::TooLarge("plugin.wasm"));
    }

    Ok(std::fs::read(path)?)
}
