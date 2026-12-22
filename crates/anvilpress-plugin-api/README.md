# anvilpress-plugin-api

The data [AnvilPress](https://github.com/Korveld/anvilpress) exchanges with its plugins: the hooks with their values,
contexts and payloads, the components of admin pages, and the host functions' requests and answers. AnvilPress and the
plugin SDK share it, so the two never disagree on a shape.

To write a plugin, use [`anvilpress-plugin`](https://crates.io/crates/anvilpress-plugin), which re-exports what's here.

Version 0.1 is version 1 of the plugin API (`api = 1` in a plugin's manifest).

## License

MIT OR Apache-2.0. AnvilPress itself is under AGPL-3.0-or-later, with an exception for plugins.
