use serde::Serialize;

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
