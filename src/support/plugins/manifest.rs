//! `plugin.toml`: what a plugin is, which version of the plugin API it was written for, what it may do and which
//! hooks it handles. The manifest is a public interface (`docs/plugins.md`), so unknown fields are refused rather than
//! ignored: a typo in a permission must not pass silently.

use anvilpress_plugin_api::Kind;
use anvilpress_plugin_api::admin::Role;
use serde::{Deserialize, Serialize};

use super::fields::{self, Field};
use crate::support::hooks::{self, DEFAULT_PRIORITY};

/// A manifest is read whole; anything longer isn't one...
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    /// The version of the plugin API the plugin was written for...
    pub api: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub permissions: Permissions,
    #[serde(default, rename = "hook")]
    pub hooks: Vec<Subscription>,
    /// What an admin sets for the plugin, read with `setting_get`...
    #[serde(default, rename = "setting")]
    pub settings: Vec<Field>,
    /// Blocks authors insert in the editor, rendered by the plugin's `render_block`...
    #[serde(default, rename = "block")]
    pub blocks: Vec<BlockType>,
    /// Shortcodes (`[name …]`) in classic blocks, rendered by the plugin's `render_shortcode`...
    #[serde(default, rename = "shortcode")]
    pub shortcodes: Vec<Shortcode>,
    /// Its own pages in the admin, described by the plugin's `admin_page`...
    #[serde(default, rename = "page")]
    pub pages: Vec<AdminPage>,
    /// Fields beside a post or a page in the editor, kept as its metadata...
    #[serde(default, rename = "panel")]
    pub panels: Vec<Panel>,
    /// Cards on the dashboard, filled by the plugin's `dashboard_card`...
    #[serde(default, rename = "card")]
    pub cards: Vec<DashboardCard>,
    /// Columns in the lists of posts and pages, filled by the plugin's `list_column`...
    #[serde(default, rename = "column")]
    pub columns: Vec<ListColumn>,
    /// Files from the plugin's `assets/` that pages showing its output link...
    #[serde(default)]
    pub assets: Assets,
}

/// A block a plugin offers the editor; its attributes are fields, as settings are...
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockType {
    /// Lowercase letters, digits and `_`...
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// A name from the editor's icons (`docs/plugins.md` lists them)...
    #[serde(default)]
    pub icon: Option<String>,
    /// More words the block menu finds the block by...
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default, rename = "field")]
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shortcode {
    /// Lowercase letters, digits, `_` and `-`, as `[name]` writes it...
    pub name: String,
    #[serde(default)]
    pub description: String,
}

/// A page a plugin adds to the admin (`/admin/p/{plugin}/{slug}`)...
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminPage {
    /// Lowercase letters, digits and `-`...
    pub slug: String,
    pub title: String,
    /// A name from the same icons as blocks'...
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub menu: MenuPlace,
    /// The least a person must be to open the page and send its actions; admins only unless it says otherwise...
    #[serde(default = "admins")]
    pub role: Role,
    /// An `.html` file in the plugin's `admin/`, shown in a sandboxed frame with the plugin's own scripts instead of
    /// components; needs the permission `admin:ui`...
    #[serde(default)]
    pub frame: Option<String>,
    /// What the page's forms and buttons do, carried out by the plugin's `admin_action`...
    #[serde(default, rename = "action")]
    pub actions: Vec<PageAction>,
}

fn admins() -> Role {
    Role::Admin
}

fn authors() -> Role {
    Role::Author
}

fn posts_and_pages() -> Vec<Kind> {
    vec![Kind::Post, Kind::Page]
}

/// A panel in the editor's sidebar. Its fields' values are the plugin's metadata of the post or page, so a key is one
/// field in all of the plugin's panels...
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    /// Lowercase letters, digits and `_`...
    pub name: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// `["post"]`, `["page"]` or both...
    #[serde(default = "posts_and_pages")]
    pub on: Vec<Kind>,
    /// The least a person must be to see the panel and change its fields; whoever may edit the post otherwise...
    #[serde(default = "authors")]
    pub role: Role,
    #[serde(default, rename = "field")]
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardCard {
    /// Lowercase letters, digits and `_`...
    pub name: String,
    pub title: String,
    #[serde(default = "admins")]
    pub role: Role,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListColumn {
    /// Lowercase letters, digits and `_`...
    pub name: String,
    pub title: String,
    #[serde(default = "posts_and_pages")]
    pub on: Vec<Kind>,
    #[serde(default = "authors")]
    pub role: Role,
    /// Whether the rows come with the posts and pages themselves, drafts too; needs `content = ["drafts"]`...
    #[serde(default)]
    pub entries: bool,
}

/// Where the admin's menu shows a page...
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuPlace {
    /// Under the plugin's own name...
    #[default]
    Plugin,
    /// After Settings...
    Settings,
    /// After Themes and Menus...
    Appearance,
    /// Under "Tools", shared by all plugins...
    Tools,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageAction {
    /// Lowercase letters, digits and `_`...
    pub name: String,
    /// It only looks something up, so the cached pages stay and the activity log says nothing...
    #[serde(default)]
    pub read_only: bool,
    #[serde(default, rename = "field")]
    pub fields: Vec<Field>,
}

impl AdminPage {
    pub fn action(&self, name: &str) -> Option<&PageAction> {
        self.actions.iter().find(|action| action.name == name)
    }

    /// The page's icon, or a puzzle piece for a name the admin doesn't have...
    pub fn icon(&self) -> &str {
        self.icon
            .as_deref()
            .filter(|icon| ICONS.contains(icon))
            .unwrap_or("puzzle")
    }
}

impl PageAction {
    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.key == key)
    }
}

/// Stylesheets and scripts in the plugin's `assets/`, as paths inside it...
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assets {
    #[serde(default)]
    pub styles: Vec<String>,
    #[serde(default)]
    pub scripts: Vec<String>,
}

/// The icons a plugin's blocks and admin pages may use (Lucide names); any other shows as a puzzle piece...
pub const ICONS: &[&str] = &[
    "blocks",
    "book-open",
    "calendar",
    "chart-bar",
    "clock",
    "code",
    "file-text",
    "gallery-horizontal",
    "globe",
    "heart",
    "info",
    "link",
    "list",
    "list-ordered",
    "map-pin",
    "megaphone",
    "message-square",
    "music",
    "puzzle",
    "quote",
    "rss",
    "share-2",
    "star",
    "table",
    "tag",
    "user",
    "video",
];

/// What a plugin may reach beyond its own settings and log. Nothing unless asked for, and an admin confirms the list
/// before the plugin is turned on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    /// `["read"]` to read published posts and pages, `["drafts"]` to get the ones in a list its columns are in...
    #[serde(default)]
    pub content: Vec<ContentAccess>,
    /// Its own key-value storage...
    #[serde(default)]
    pub storage: bool,
    /// Hosts it may send HTTP requests to: `api.example.com`, or `*.example.com` for its subdomains...
    #[serde(default)]
    pub http: Vec<String>,
    /// `["ui"]` to show pages of its own HTML and scripts in the admin, in a sandboxed frame...
    #[serde(default)]
    pub admin: Vec<AdminAccess>,
    /// `["scripts"]` to run scripts on the site's pages. They run as the site's own, outside any sandbox, so with what
    /// whoever is looking may do, the admin included...
    #[serde(default)]
    pub site: Vec<SiteAccess>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteAccess {
    Scripts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdminAccess {
    Ui,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentAccess {
    Read,
    Drafts,
}

impl Permissions {
    pub fn reads_content(&self) -> bool {
        self.content.contains(&ContentAccess::Read)
    }

    pub fn sees_drafts(&self) -> bool {
        self.content.contains(&ContentAccess::Drafts)
    }

    pub fn has_admin_ui(&self) -> bool {
        self.admin.contains(&AdminAccess::Ui)
    }

    pub fn runs_scripts(&self) -> bool {
        self.site.contains(&SiteAccess::Scripts)
    }

    /// The permissions as an admin confirms them: `content:read`, `storage`, `http:api.example.com`, `admin:ui`,
    /// `site:scripts`...
    pub fn list(&self) -> Vec<String> {
        let mut list = Vec::new();
        if self.reads_content() {
            list.push("content:read".to_owned());
        }
        if self.sees_drafts() {
            list.push("content:drafts".to_owned());
        }
        if self.storage {
            list.push("storage".to_owned());
        }
        list.extend(self.http.iter().map(|host| format!("http:{host}")));
        if self.has_admin_ui() {
            list.push("admin:ui".to_owned());
        }
        if self.runs_scripts() {
            list.push("site:scripts".to_owned());
        }
        list
    }

    /// Whether the plugin may send a request to `host` (lowercase, without a port)...
    pub fn allows_host(&self, host: &str) -> bool {
        self.http.iter().any(|allowed| match allowed.strip_prefix("*.") {
            Some(domain) => host
                .strip_suffix(domain)
                .is_some_and(|rest| rest.ends_with('.') && rest.len() > 1),
            None => host == allowed,
        })
    }
}

/// A hook the plugin handles, by the function it exports for it...
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subscription {
    pub name: String,
    #[serde(default = "default_priority")]
    pub priority: i32,
}

fn default_priority() -> i32 {
    DEFAULT_PRIORITY
}

impl Subscription {
    /// The function the plugin exports for this hook: its name with `_` for `.`, such as `content_render`...
    pub fn export(&self) -> String {
        anvilpress_plugin_api::hooks::export_name(&self.name)
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error("plugin.toml can't be read: {0}")]
    Syntax(String),
    #[error("the plugin's name is empty")]
    NoName,
    #[error("the plugin's version is empty")]
    NoVersion,
    #[error("the plugin is written for version {0} of the plugin API; this AnvilPress speaks version {api}", api = hooks::API_VERSION)]
    UnsupportedApi(u32),
    #[error("there is no hook called {0}")]
    UnknownHook(String),
    #[error("the hook {0} is listed twice")]
    DuplicateHook(String),
    #[error("{0:?} isn't a host name the plugin may be allowed (use a name such as api.example.com or *.example.com)")]
    InvalidHost(String),
    #[error("its settings: {0}")]
    InvalidSettings(String),
    #[error("its blocks: {0}")]
    InvalidBlocks(String),
    #[error("its shortcodes: {0}")]
    InvalidShortcodes(String),
    #[error("its admin pages: {0}")]
    InvalidPages(String),
    #[error("its panels: {0}")]
    InvalidPanels(String),
    #[error("its dashboard cards: {0}")]
    InvalidCards(String),
    #[error("its list columns: {0}")]
    InvalidColumns(String),
    #[error("its assets: {0:?} isn't a file in assets/ (use a path such as styles/site.css)")]
    InvalidAsset(String),
    #[error("its assets: scripts need site = [\"scripts\"] in [permissions]")]
    ScriptsNotAllowed,
}

impl Manifest {
    pub fn parse(source: &str) -> Result<Self, ManifestError> {
        let manifest: Self =
            toml::from_str(source).map_err(|error| ManifestError::Syntax(error.message().to_owned()))?;
        manifest.check()?;

        Ok(manifest)
    }

    /// Whether it's handed posts or pages before they're published: by hooks such as `post.saved`, or by previews of
    /// its blocks and shortcodes. No permission stands for that, so the admin is told of it before turning the
    /// plugin on...
    pub fn hears_of_drafts(&self) -> bool {
        !self.blocks.is_empty()
            || !self.shortcodes.is_empty()
            || self.hooks.iter().any(|hook| {
                matches!(
                    hook.name.as_str(),
                    "content.render"
                        | "post.saving"
                        | "post.saved"
                        | "post.trashed"
                        | "post.restored"
                        | "post.deleted"
                        | "page.saving"
                        | "page.saved"
                        | "page.trashed"
                        | "page.restored"
                        | "page.deleted"
                )
            })
    }

    fn check(&self) -> Result<(), ManifestError> {
        if self.name.trim().is_empty() {
            return Err(ManifestError::NoName);
        }
        if self.version.trim().is_empty() {
            return Err(ManifestError::NoVersion);
        }
        if self.api != hooks::API_VERSION {
            return Err(ManifestError::UnsupportedApi(self.api));
        }

        let mut seen = Vec::new();
        for subscription in &self.hooks {
            if !anvilpress_plugin_api::hooks::exists(&subscription.name) {
                return Err(ManifestError::UnknownHook(subscription.name.clone()));
            }
            if seen.contains(&&subscription.name) {
                return Err(ManifestError::DuplicateHook(subscription.name.clone()));
            }
            seen.push(&subscription.name);
        }

        for host in &self.permissions.http {
            if !is_host_pattern(host) {
                return Err(ManifestError::InvalidHost(host.clone()));
            }
        }

        fields::check_all(&self.settings).map_err(ManifestError::InvalidSettings)?;
        self.check_blocks().map_err(ManifestError::InvalidBlocks)?;
        self.check_shortcodes().map_err(ManifestError::InvalidShortcodes)?;
        self.check_pages().map_err(ManifestError::InvalidPages)?;
        self.check_panels().map_err(ManifestError::InvalidPanels)?;
        check_named(self.cards.iter().map(|card| (&card.name, &card.title)), "card", 10)
            .map_err(ManifestError::InvalidCards)?;
        self.check_columns().map_err(ManifestError::InvalidColumns)?;

        for asset in self.assets.styles.iter().chain(&self.assets.scripts) {
            if !is_file_path(asset, &[".css", ".js"]) {
                return Err(ManifestError::InvalidAsset(asset.clone()));
            }
        }
        if !self.assets.scripts.is_empty() && !self.permissions.runs_scripts() {
            return Err(ManifestError::ScriptsNotAllowed);
        }

        Ok(())
    }

    fn check_blocks(&self) -> Result<(), String> {
        if self.blocks.len() > 50 {
            return Err("at most 50 blocks".to_owned());
        }
        for (index, block) in self.blocks.iter().enumerate() {
            if !is_identifier(&block.name, '_') {
                return Err(format!(
                    "{:?} isn't a block name: use lowercase letters, digits and _",
                    block.name
                ));
            }
            if self.blocks[..index].iter().any(|other| other.name == block.name) {
                return Err(format!("the block {} is declared twice", block.name));
            }
            if block.title.trim().is_empty() {
                return Err(format!("the block {} has no title", block.name));
            }
            if block.keywords.len() > 20 {
                return Err(format!("the block {} has more than 20 keywords", block.name));
            }
            fields::check_all(&block.fields).map_err(|error| format!("the block {}: {error}", block.name))?;
            if block.fields.iter().any(|field| field.secret) {
                return Err(format!(
                    "the block {} has a secret field, which only settings may have",
                    block.name
                ));
            }
        }

        Ok(())
    }

    fn check_pages(&self) -> Result<(), String> {
        if self.pages.len() > 20 {
            return Err("at most 20 pages".to_owned());
        }
        for (index, page) in self.pages.iter().enumerate() {
            if !is_identifier(&page.slug, '-') {
                return Err(format!(
                    "{:?} isn't a page's slug: use lowercase letters, digits and -",
                    page.slug
                ));
            }
            if self.pages[..index].iter().any(|other| other.slug == page.slug) {
                return Err(format!("the page {} is declared twice", page.slug));
            }
            if page.title.trim().is_empty() {
                return Err(format!("the page {} has no title", page.slug));
            }
            if let Some(frame) = &page.frame {
                if !is_file_path(frame, &[".html"]) {
                    return Err(format!(
                        "the page {}: {frame:?} isn't an .html file in admin/ (use a path such as index.html)",
                        page.slug
                    ));
                }
                if !self.permissions.has_admin_ui() {
                    return Err(format!(
                        "the page {} has a frame, which needs admin = [\"ui\"] in [permissions]",
                        page.slug
                    ));
                }
            }
            page.check_actions()
                .map_err(|error| format!("the page {}: {error}", page.slug))?;
        }

        Ok(())
    }

    fn check_panels(&self) -> Result<(), String> {
        check_named(self.panels.iter().map(|panel| (&panel.name, &panel.title)), "panel", 10)?;
        for (index, panel) in self.panels.iter().enumerate() {
            if panel.on.is_empty() {
                return Err(format!("the panel {} is on nothing", panel.name));
            }
            if panel.fields.is_empty() {
                return Err(format!("the panel {} has no fields", panel.name));
            }
            fields::check_all(&panel.fields).map_err(|error| format!("the panel {}: {error}", panel.name))?;
            for field in &panel.fields {
                if field.secret {
                    return Err(format!(
                        "the panel {} has a secret field, which only settings may have",
                        panel.name
                    ));
                }
                if self.panels[..index]
                    .iter()
                    .any(|other| other.fields.iter().any(|taken| taken.key == field.key))
                {
                    return Err(format!("the field {} is in two panels", field.key));
                }
            }
        }

        Ok(())
    }

    fn check_columns(&self) -> Result<(), String> {
        check_named(
            self.columns.iter().map(|column| (&column.name, &column.title)),
            "column",
            5,
        )?;
        for column in &self.columns {
            if column.on.is_empty() {
                return Err(format!("the column {} is on nothing", column.name));
            }
            if column.entries && !self.permissions.sees_drafts() {
                return Err(format!(
                    "the column {} asks for entries, which needs content = [\"drafts\"] in [permissions]",
                    column.name
                ));
            }
        }

        Ok(())
    }

    fn check_shortcodes(&self) -> Result<(), String> {
        if self.shortcodes.len() > 50 {
            return Err("at most 50 shortcodes".to_owned());
        }
        for (index, shortcode) in self.shortcodes.iter().enumerate() {
            if !is_identifier(&shortcode.name, '-') && !is_identifier(&shortcode.name, '_') {
                return Err(format!(
                    "{:?} isn't a shortcode name: use lowercase letters, digits, - and _",
                    shortcode.name
                ));
            }
            if self.shortcodes[..index]
                .iter()
                .any(|other| other.name == shortcode.name)
            {
                return Err(format!("the shortcode {} is declared twice", shortcode.name));
            }
        }

        Ok(())
    }
}

impl AdminPage {
    fn check_actions(&self) -> Result<(), String> {
        if self.actions.len() > 50 {
            return Err("at most 50 actions".to_owned());
        }
        for (index, action) in self.actions.iter().enumerate() {
            if !is_identifier(&action.name, '_') {
                return Err(format!(
                    "{:?} isn't an action's name: use lowercase letters, digits and _",
                    action.name
                ));
            }
            if self.actions[..index].iter().any(|other| other.name == action.name) {
                return Err(format!("the action {} is declared twice", action.name));
            }
            fields::check_all(&action.fields).map_err(|error| format!("the action {}: {error}", action.name))?;
            if action.fields.iter().any(|field| field.secret) {
                return Err(format!(
                    "the action {} has a secret field, which only settings may have",
                    action.name
                ));
            }
        }

        Ok(())
    }
}

/// Checks the names and titles of the plugin's panels, cards or columns...
fn check_named<'a>(
    declared: impl Iterator<Item = (&'a String, &'a String)>,
    what: &str,
    limit: usize,
) -> Result<(), String> {
    let mut seen = Vec::new();
    for (name, title) in declared {
        if !is_identifier(name, '_') {
            return Err(format!(
                "{name:?} isn't a {what}'s name: use lowercase letters, digits and _"
            ));
        }
        if seen.contains(&name) {
            return Err(format!("the {what} {name} is declared twice"));
        }
        if title.trim().is_empty() {
            return Err(format!("the {what} {name} has no title"));
        }
        seen.push(name);
    }
    if seen.len() > limit {
        return Err(format!("at most {limit} {what}s"));
    }

    Ok(())
}

/// Lowercase letters and digits with `separator`, starting with a letter, up to 64 characters...
fn is_identifier(name: &str, separator: char) -> bool {
    name.len() <= 64
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .chars()
            .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == separator)
}

/// A relative path to a file with one of these extensions, with no way out of its folder...
fn is_file_path(path: &str, extensions: &[&str]) -> bool {
    path.len() <= 200
        && extensions.iter().any(|extension| path.ends_with(extension))
        && !path.starts_with('/')
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
        })
}

/// A lowercase host name of two labels or more, optionally `*.` before it; no ports, paths, addresses or wildcards
/// elsewhere...
fn is_host_pattern(pattern: &str) -> bool {
    let host = pattern.strip_prefix("*.").unwrap_or(pattern);
    let labels: Vec<&str> = host.split('.').collect();

    host.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        })
        && !labels
            .last()
            .is_some_and(|tld| tld.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = "name = \"Hello\"\nversion = \"1.0.0\"\napi = 1\n";

    #[test]
    fn a_minimal_manifest_asks_for_nothing() {
        let manifest = Manifest::parse(MINIMAL).unwrap();

        assert_eq!(manifest.permissions, Permissions::default());
        assert!(manifest.permissions.list().is_empty());
        assert!(manifest.hooks.is_empty());
    }

    #[test]
    fn hooks_and_permissions_are_read() {
        let manifest = Manifest::parse(&format!(
            "{MINIMAL}[permissions]\ncontent = [\"read\"]\nstorage = true\nhttp = [\"api.example.com\", \"*.example.org\"]\n\
             [[hook]]\nname = \"content.render\"\n[[hook]]\nname = \"post.published\"\npriority = 5\n"
        ))
        .unwrap();

        assert_eq!(
            manifest.permissions.list(),
            ["content:read", "storage", "http:api.example.com", "http:*.example.org"]
        );
        assert_eq!(manifest.hooks[0].export(), "content_render");
        assert_eq!(manifest.hooks[0].priority, DEFAULT_PRIORITY);
        assert_eq!(manifest.hooks[1].priority, 5);
    }

    #[test]
    fn mistakes_are_refused() {
        let cases = [
            ("version = \"1\"\napi = 1\n", "missing field `name`"),
            ("name = \" \"\nversion = \"1\"\napi = 1\n", "name is empty"),
            (
                "name = \"x\"\nversion = \"1\"\napi = 2\n",
                "version 2 of the plugin API",
            ),
            (&format!("{MINIMAL}color = \"red\"\n"), "unknown field `color`"),
            (
                &format!("{MINIMAL}[permissions]\nfiles = true\n"),
                "unknown field `files`",
            ),
            (
                &format!("{MINIMAL}[permissions]\ncontent = [\"write\"]\n"),
                "unknown variant `write`",
            ),
            (
                &format!("{MINIMAL}[[hook]]\nname = \"post.exploded\"\n"),
                "no hook called post.exploded",
            ),
            (
                &format!("{MINIMAL}[[hook]]\nname = \"head\"\n[[hook]]\nname = \"head\"\n"),
                "listed twice",
            ),
        ];
        for (source, expected) in cases {
            let error = Manifest::parse(source).unwrap_err().to_string();
            assert!(error.contains(expected), "{source:?}: {error}");
        }

        for host in [
            "*",
            "*.com",
            "localhost",
            "127.0.0.1",
            "API.example.com",
            "example.com:8080",
            "a.*.com",
            "https://x.com",
            "-a.com",
        ] {
            let source = format!("{MINIMAL}[permissions]\nhttp = [\"{host}\"]\n");
            assert_eq!(
                Manifest::parse(&source).unwrap_err(),
                ManifestError::InvalidHost(host.to_owned()),
                "{host}"
            );
        }
    }

    #[test]
    fn admin_pages_are_read_and_checked() {
        let page = "[[page]]\nslug = \"stats\"\ntitle = \"Statistics\"\n";
        let manifest = Manifest::parse(&format!(
            "{MINIMAL}{page}icon = \"rocket\"\n[[page]]\nslug = \"tools\"\ntitle = \"Tools\"\nmenu = \"tools\"\n\
             role = \"author\"\nicon = \"clock\"\n[[page.action]]\nname = \"clear\"\n"
        ))
        .unwrap();
        assert_eq!(manifest.pages[0].role, Role::Admin);
        assert_eq!(manifest.pages[0].menu, MenuPlace::Plugin);
        assert_eq!(manifest.pages[0].icon(), "puzzle");
        assert_eq!(manifest.pages[1].role, Role::Author);
        assert_eq!(manifest.pages[1].icon(), "clock");
        assert!(manifest.pages[1].action("clear").is_some());

        for (pages, expected) in [
            (format!("{page}{page}"), "declared twice"),
            (page.replace("stats", "Stats"), "isn't a page's slug"),
            (page.replace("Statistics", " "), "has no title"),
            (format!("{page}role = \"guest\"\n"), "unknown variant `guest`"),
            (format!("{page}menu = \"top\"\n"), "unknown variant `top`"),
            (
                format!("{page}[[page.action]]\nname = \"a-b\"\n"),
                "isn't an action's name",
            ),
            (
                format!(
                    "{page}[[page.action]]\nname = \"a\"\n[[page.action.field]]\nkey = \"k\"\nlabel = \"K\"\n\
                     type = \"string\"\nsecret = true\n"
                ),
                "only settings may have",
            ),
            (format!("{page}frame = \"index.html\"\n"), "needs admin = [\"ui\"]"),
            (format!("{page}frame = \"../index.html\"\n"), "isn't an .html file"),
            (format!("{page}frame = \"app.js\"\n"), "isn't an .html file"),
        ] {
            let error = Manifest::parse(&format!("{MINIMAL}{pages}")).unwrap_err().to_string();
            assert!(error.contains(expected), "{pages}: {error}");
        }
    }

    #[test]
    fn a_page_in_a_frame_needs_its_permission() {
        let manifest = Manifest::parse(&format!(
            "{MINIMAL}[permissions]\nadmin = [\"ui\"]\n[[page]]\nslug = \"chart\"\ntitle = \"Chart\"\n\
             frame = \"chart/index.html\"\n[[page.action]]\nname = \"months\"\nread_only = true\n"
        ))
        .unwrap();

        assert_eq!(manifest.permissions.list(), ["admin:ui"]);
        assert_eq!(manifest.pages[0].frame.as_deref(), Some("chart/index.html"));
        assert!(manifest.pages[0].actions[0].read_only);
    }

    #[test]
    fn the_admin_has_every_icon() {
        let icons = std::fs::read_to_string("resources/views/admin/components/icons.html").unwrap();
        for icon in ICONS {
            assert!(
                icons.contains(&format!("\"{icon}\":")),
                "{icon}: add it to scripts/icons.mjs"
            );
        }
    }

    #[test]
    fn hosts_match_exactly_or_as_subdomains() {
        let permissions = Permissions {
            http: vec!["api.example.com".to_owned(), "*.example.org".to_owned()],
            ..Permissions::default()
        };

        assert!(permissions.allows_host("api.example.com"));
        assert!(!permissions.allows_host("example.com"));
        assert!(!permissions.allows_host("evil-api.example.com"));
        assert!(permissions.allows_host("cdn.example.org"));
        assert!(permissions.allows_host("a.b.example.org"));
        assert!(!permissions.allows_host("example.org"));
        assert!(!permissions.allows_host("badexample.org"));
    }

    #[test]
    fn columns_with_entries_need_the_permission_for_drafts() {
        let column = "[[column]]\nname = \"time\"\ntitle = \"Time\"\nentries = true\n";

        let error = Manifest::parse(&format!("{MINIMAL}{column}")).unwrap_err();
        assert!(error.to_string().contains("needs content = [\"drafts\"]"), "{error}");

        let manifest = Manifest::parse(&format!("{MINIMAL}[permissions]\ncontent = [\"drafts\"]\n{column}")).unwrap();
        assert!(manifest.columns[0].entries);
        assert_eq!(manifest.permissions.list(), ["content:drafts"]);
        assert!(!manifest.permissions.reads_content() && !manifest.hears_of_drafts());

        for given in [
            "[[hook]]\nname = \"post.saved\"\n",
            "[[block]]\nname = \"b\"\ntitle = \"B\"\n",
        ] {
            assert!(Manifest::parse(&format!("{MINIMAL}{given}")).unwrap().hears_of_drafts());
        }
    }

    #[test]
    fn scripts_for_the_site_need_their_permission() {
        let scripts = "[assets]\nscripts = [\"site.js\"]\n";
        assert_eq!(
            Manifest::parse(&format!("{MINIMAL}{scripts}")).unwrap_err(),
            ManifestError::ScriptsNotAllowed
        );

        let allowed = Manifest::parse(&format!("{MINIMAL}[permissions]\nsite = [\"scripts\"]\n{scripts}")).unwrap();
        assert_eq!(allowed.permissions.list(), ["site:scripts"]);
        assert!(Manifest::parse(&format!("{MINIMAL}[assets]\nstyles = [\"site.css\"]\n")).is_ok());
    }

    #[test]
    fn panels_cards_and_columns_are_read_and_checked() {
        let panel = "[[panel]]\nname = \"seo\"\ntitle = \"SEO\"\n";
        let field = "[[panel.field]]\nkey = \"title\"\nlabel = \"Title\"\ntype = \"string\"\n";
        let parse = |rest: &str| Manifest::parse(&format!("{MINIMAL}{rest}"));

        let manifest = parse(&format!(
            "{panel}{field}[[card]]\nname = \"score\"\ntitle = \"Score\"\n[[column]]\nname = \"score\"\ntitle = \"Score\"\non = [\"page\"]\n"
        ))
        .unwrap();
        assert_eq!(manifest.panels[0].on, [Kind::Post, Kind::Page]);
        assert_eq!(manifest.panels[0].role, Role::Author);
        assert_eq!(manifest.cards[0].role, Role::Admin);
        assert_eq!(manifest.columns[0].on, [Kind::Page]);
        assert_eq!(manifest.columns[0].role, Role::Author);

        let error = |rest: &str| parse(rest).unwrap_err().to_string();
        assert!(error(panel).contains("has no fields"));
        assert!(error(&format!("{panel}on = []\n{field}")).contains("is on nothing"));
        assert!(error(&format!("{panel}on = [\"media\"]\n{field}")).contains("can't be read"));
        assert!(error(&format!("{panel}{field}secret = true\n")).contains("secret"));
        assert!(error(&format!("{panel}{field}{panel}{field}")).contains("declared twice"));
        let second = panel.replace("\"seo\"", "\"more\"");
        assert!(error(&format!("{panel}{field}{second}{field}")).contains("the field title is in two panels"));
        assert!(error("[[card]]\nname = \"The Score\"\ntitle = \"Score\"\n").contains("isn't a card's name"));
        assert!(error("[[card]]\nname = \"score\"\ntitle = \" \"\n").contains("has no title"));
        assert!(error("[[column]]\nname = \"score\"\ntitle = \"Score\"\non = []\n").contains("is on nothing"));
    }
}
