use laravel::validation::invalid;
use serde::Serialize;
use serde_json::Value;

use crate::support::blocks::Document;

/// Where the content editor sends each action, built from the routes so a renamed route can't break it...
#[derive(Serialize)]
pub struct EditorUrls {
    pub index: String,
    pub save: String,
    pub preview: String,
    pub block_conversions: String,
    pub media_library: String,
    pub publication: Option<String>,
    pub restoration: Option<String>,
    pub trash: Option<String>,
    pub delete_forever: Option<String>,
    pub public: Option<String>,
}

/// The document the editor sent, checked and cleaned; a missing one is empty. A wrong block fails the `content`
/// field like any other validation error.
pub fn content(value: Option<Value>) -> laravel::Result<Document> {
    match value {
        None | Some(Value::Null) => Ok(Document::default()),
        Some(value) => match Document::parse(value) {
            Ok(document) => Ok(document),
            Err(error) => invalid!(content => error.to_string()),
        },
    }
}

/// The document the editor sent, checked like [`content`], with the attributes of plugin blocks checked against the
/// fields their plugin declares (`plugins::content::check_blocks`)...
pub async fn document(value: Option<Value>) -> laravel::Result<Document> {
    let mut document = content(value)?;
    match crate::support::plugins::content::check_blocks(&mut document).await? {
        Ok(()) => Ok(document),
        Err(message) => invalid!(content => message),
    }
}

/// A block of a plugin that's on, as the editor's block menu and the block's form need it...
#[derive(Serialize)]
pub struct PluginBlockType {
    pub plugin: String,
    pub plugin_name: String,
    pub name: String,
    pub title: String,
    pub description: String,
    pub icon: Option<String>,
    pub keywords: Vec<String>,
    pub fields: Vec<crate::support::plugins::fields::Field>,
}

/// The blocks of the plugins that are on, plus the names of every installed plugin, so a block whose plugin is off
/// still says whose it is...
#[derive(Serialize)]
pub struct PluginBlocks {
    pub available: Vec<PluginBlockType>,
    pub plugins: std::collections::BTreeMap<String, String>,
}

pub async fn plugin_blocks() -> laravel::Result<PluginBlocks> {
    let installed = laravel::resolve::<crate::support::plugins::Plugins>().await?;
    let mut available = Vec::new();
    let mut plugins = std::collections::BTreeMap::new();

    for plugin in installed.installed() {
        plugins.insert(plugin.slug.clone(), plugin.manifest.name.clone());
        if !plugin.is_enabled() {
            continue;
        }
        for block in &plugin.manifest.blocks {
            available.push(PluginBlockType {
                plugin: plugin.slug.clone(),
                plugin_name: plugin.manifest.name.clone(),
                name: block.name.clone(),
                title: block.title.clone(),
                description: block.description.clone(),
                icon: block.icon.clone(),
                keywords: block.keywords.clone(),
                fields: block.fields.clone(),
            });
        }
    }

    Ok(PluginBlocks { available, plugins })
}
