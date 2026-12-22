# Example plugins

Three plugins written with the SDK, from the smallest to the largest. `docs/plugins.md` describes everything they use.

| Plugin | What it shows |
| --- | --- |
| [`reading-time`](reading-time) | "5 min read" above a post: a filter, a setting, a panel in the editor and a column that gets the posts in the list |
| [`table-of-contents`](table-of-contents) | A block for the editor and the shortcode `[toc]`, from the headings AnvilPress hands them |
| [`content-stats`](content-stats) | Actions that keep numbers in the storage, going through every published post, the site's clock, an admin page of components (a table, a form, buttons), a page of its own HTML with a chart, and a dashboard card |

## Build and install

From this folder, with a Rust toolchain:

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

A plugin is installed by copying its manifest, its module and its `assets/` and `admin/` folders, if it has them, into
AnvilPress's `plugins/`:

```sh
site=../..                      # where AnvilPress runs
plugin=reading-time

mkdir -p "$site/plugins/$plugin"
cp target/wasm32-unknown-unknown/release/"$(echo "$plugin" | tr - _)".wasm "$site/plugins/$plugin/plugin.wasm"
cp "$plugin/plugin.toml" "$site/plugins/$plugin/"
for folder in assets admin; do
    if [ -d "$plugin/$folder" ]; then cp -R "$plugin/$folder" "$site/plugins/$plugin/"; fi
done
```

Restart AnvilPress and turn the plugin on in **Plugins**.

## Start your own

Copy a folder out of the repository and add the `[profile.release]` section of this folder's `Cargo.toml` to its own. It
builds with [`anvilpress-plugin`](https://crates.io/crates/anvilpress-plugin) from crates.io. The examples are under MIT OR Apache-2.0, so
what you make of them may be under any license.
