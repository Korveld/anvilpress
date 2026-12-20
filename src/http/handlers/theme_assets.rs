use laravel::container::Inject;
use laravel::http::File;
use laravel::prelude::*;

use crate::support::themes::Themes;

/// `theme_asset` puts the file's modification time in `v`, so a versioned address never changes its contents...
#[laravel::query]
pub struct Version {
    v: Option<String>,
}

/// A theme's static file from its `assets/` folder; the templates and the manifest beside it are never served...
pub async fn show(
    Params((theme, path)): Params<(String, String)>,
    Query(version): Query<Version>,
    themes: Inject<Themes>,
) -> laravel::Result<File> {
    let theme = themes.get(&theme).or_abort(404)?;
    let file = theme.asset(&path).filter(|file| file.is_file()).or_abort(404)?;

    let cache = if version.v.is_some() {
        "public, max-age=31536000, immutable"
    } else {
        "public, max-age=300"
    };

    Ok(File::new(file).with_header("cache-control", cache))
}
