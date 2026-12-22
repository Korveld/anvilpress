# anvilpress-plugin

Write plugins for [AnvilPress](https://github.com/Korveld/anvilpress), a CMS, in Rust. A plugin is a WebAssembly module
with a `plugin.toml` beside it; this crate writes the module's exports and wraps the functions AnvilPress offers it:
settings, published content, storage, HTTP, the time and the log.

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
anvilpress-plugin = "0.1"
```

```rust,ignore
use anvilpress_plugin::prelude::*;

// `post.after_content`: HTML after a post's content, starting empty...
filter!(post_after_content, |html, post| {
    let words = post.content.plain_text().split_whitespace().count();

    Ok(format!("{html}<p>{} min read</p>", words.div_ceil(200).max(1)))
});
```

```toml
# plugin.toml
name = "Reading time"
version = "1.0.0"
api = 1

[[hook]]
name = "post.after_content"
```

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

Copy the manifest to `plugins/{slug}/plugin.toml` in AnvilPress and the module next to it as `plugin.wasm`, restart
AnvilPress and turn the plugin on in **Plugins**.

The [plugin guide](https://github.com/Korveld/anvilpress/blob/main/docs/plugins.md) describes the manifest, the hooks,
blocks, admin pages, permissions and limits, and the
[example plugins](https://github.com/Korveld/anvilpress/tree/main/examples/plugins) are a place to start from.

Version 0.1 is for version 1 of the plugin API.

## License

MIT OR Apache-2.0, so a plugin built with it may be under any license.
