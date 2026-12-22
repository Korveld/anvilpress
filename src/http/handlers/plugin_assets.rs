use laravel::container::Inject;
use laravel::http::File;
use laravel::prelude::*;

use crate::support::plugins::Plugins;

const POLICY: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'";

/// `asset_url` puts the file's modification time in `v`, so a versioned address never changes its contents...
#[laravel::query]
pub struct Version {
    v: Option<String>,
}

/// A static file from a plugin's `assets/` folder, only while the plugin is on; its module and manifest beside it are
/// never served. Opened by its own address, a file is cut off from the site: a page among them would otherwise run
/// scripts the manifest doesn't name, as the site...
pub async fn show(
    Params((plugin, path)): Params<(String, String)>,
    Query(version): Query<Version>,
    plugins: Inject<Plugins>,
) -> laravel::Result<File> {
    let plugin = plugins
        .get(&plugin)
        .filter(|plugin| plugin.is_enabled())
        .or_abort(404)?;
    let file = plugin.asset(&path).filter(|file| file.is_file()).or_abort(404)?;

    let cache = if version.v.is_some() {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=300"
    };

    Ok(File::new(file)
        .with_header("cache-control", cache)
        .with_header("content-security-policy", POLICY))
}
