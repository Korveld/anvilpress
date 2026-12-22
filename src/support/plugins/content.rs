//! A document's HTML with plugins' parts in it: their blocks, and shortcodes in classic blocks. The core renders its
//! own blocks first (`blocks::render_blocks`), so plugins can be told the headings and their ids; a block or a
//! shortcode whose plugin is off, gone or failing shows nothing or stays text, and the rest renders as without plugins.
//!
//! Pages also link the stylesheets and scripts of the plugins that showed something on them: rendering records each
//! plugin it used in the request's context, and `hooks::head` and the `scripts` slot read it.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use anvilpress_plugin_api::{BlockRequest, RENDER_BLOCK, RENDER_SHORTCODE, Rendered, Rendering, ShortcodeRequest};
use laravel::context;
use serde_json::Map;

use super::shortcodes::{self, Piece, Shortcode};
use super::{InstalledPlugin, Plugins, fields};
use crate::support::blocks::{self, Block, Document, Placeholders};
use crate::support::hooks::{self, catalog};

const USED: &str = "plugins.used";

/// The document's HTML, plugins' blocks and shortcodes included...
pub async fn render(document: &Document, rendering: &Rendering) -> laravel::Result<String> {
    let installed = laravel::resolve::<Plugins>().await?;
    let enabled: Vec<Arc<InstalledPlugin>> = installed
        .installed()
        .into_iter()
        .filter(|plugin| plugin.is_enabled())
        .collect();
    if enabled.is_empty() {
        return Ok(blocks::render(document));
    }

    let shortcode_owner = |name: &str| {
        enabled.iter().find(|plugin| {
            plugin
                .manifest
                .shortcodes
                .iter()
                .any(|shortcode| shortcode.name == name)
        })
    };

    let mut placeholders = Placeholders::default();
    let mut shortcodes = HashMap::new();
    for (index, block) in document.blocks.iter().enumerate() {
        let Block::Classic(classic) = block else {
            continue;
        };
        if !classic.markdown.contains('[') {
            continue;
        }
        let pieces = shortcodes::find(&classic.markdown, |name| shortcode_owner(name).is_some());
        if !pieces.is_empty() {
            let (markdown, found) = with_tokens(index, &classic.markdown, pieces);
            placeholders.markdown.insert(index, markdown);
            placeholders.tokens.extend(found.iter().map(|(token, _)| token.clone()));
            shortcodes.insert(index, found);
        }
    }

    let mut rendered = blocks::render_blocks(document, &placeholders);
    let mut api_document = None;

    for (index, block) in document.blocks.iter().enumerate() {
        match block {
            Block::Plugin(block) => {
                let Some(plugin) = enabled.iter().find(|plugin| plugin.slug == block.plugin) else {
                    continue;
                };
                let Some(declared) = plugin
                    .manifest
                    .blocks
                    .iter()
                    .find(|declared| declared.name == block.name)
                else {
                    continue;
                };
                let request = BlockRequest {
                    name: block.name.clone(),
                    attrs: fields::effective(&declared.fields, &block.attrs),
                    document: document_for(&mut api_document, document)?,
                    headings: rendered.headings.clone(),
                    context: plugin.rendering(rendering).await?,
                };
                if let Some(html) = plugin.render(RENDER_BLOCK, &request).await {
                    used(&plugin.slug);
                    rendered.blocks[index] = html;
                }
            }
            Block::Classic(classic) => {
                for (token, shortcode) in shortcodes.remove(&index).unwrap_or_default() {
                    let output = match shortcode_owner(&shortcode.name) {
                        Some(plugin) => {
                            let request = ShortcodeRequest {
                                name: shortcode.name.clone(),
                                attrs: shortcode.attrs.clone(),
                                content: shortcode.content.clone(),
                                document: document_for(&mut api_document, document)?,
                                headings: rendered.headings.clone(),
                                context: plugin.rendering(rendering).await?,
                            };
                            let output = plugin.render(RENDER_SHORTCODE, &request).await;
                            if output.is_some() {
                                used(&plugin.slug);
                            }
                            output
                        }
                        None => None,
                    };
                    // A shortcode its plugin couldn't render stays as it was written...
                    let output = output.unwrap_or_else(|| escape(&classic.markdown[shortcode.span.clone()]));
                    let html = &mut rendered.blocks[index];
                    // One alone in its paragraph takes the paragraph's place, so a plugin's block-level HTML isn't
                    // wrapped in `<p>`...
                    let paragraph = format!("<p>{token}</p>");
                    *html = if html.contains(&paragraph) {
                        html.replace(&paragraph, &output)
                    } else {
                        html.replace(&token, &output)
                    };
                }
            }
            _ => {}
        }
    }

    Ok(rendered.into_html())
}

fn document_for(
    cache: &mut Option<anvilpress_plugin_api::Document>,
    document: &Document,
) -> laravel::Result<anvilpress_plugin_api::Document> {
    if cache.is_none() {
        *cache = Some(catalog::document(document)?);
    }

    Ok(cache.clone().unwrap_or_default())
}

/// A classic block's Markdown with a token of letters and digits in place of each shortcode, which Markdown leaves as
/// it is until the plugin's HTML takes its place...
fn with_tokens(block: usize, source: &str, pieces: Vec<Piece>) -> (String, Vec<(String, Shortcode)>) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let mut markdown = String::with_capacity(source.len());
    let mut shortcodes = Vec::new();
    let mut last = 0;

    for (number, piece) in pieces.into_iter().enumerate() {
        match piece {
            Piece::Escaped { span, text } => {
                markdown.push_str(&source[last..span.start]);
                markdown.push_str(&text);
                last = span.end;
            }
            Piece::Shortcode(shortcode) => {
                markdown.push_str(&source[last..shortcode.span.start]);
                let token = format!("ANVILPRESS{nonce:x}BLOCK{block}SHORTCODE{number}END");
                markdown.push_str(&token);
                last = shortcode.span.end;
                shortcodes.push((token, shortcode));
            }
        }
    }
    markdown.push_str(&source[last..]);

    (markdown, shortcodes)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl InstalledPlugin {
    /// Calls `render_block` or `render_shortcode` and returns the cleaned HTML; a failure counts like a hook's...
    pub async fn render(&self, export: &str, request: &impl serde::Serialize) -> Option<String> {
        self.ask(export, request, |rendered: Rendered| Ok(hooks::clean(&rendered.html)))
            .await
            .ok()
    }
}

/// Notes that `slug` showed something on the page being rendered...
pub fn used(slug: &str) {
    let mut slugs = used_plugins();
    if slugs.insert(slug.to_owned()) {
        context::add_hidden(USED, slugs);
    }
}

/// The plugins that showed something on this page...
pub fn used_plugins() -> BTreeSet<String> {
    context::get_hidden::<BTreeSet<String>>(USED).unwrap_or_default()
}

/// The plugins among `owners` (hooks' owners such as `plugin:toc`) as used...
pub fn used_by_owners(owners: &[String]) {
    for owner in owners {
        if let Some(slug) = owner.strip_prefix("plugin:") {
            used(slug);
        }
    }
}

/// `<script>` tags for the scripts of the plugins used on this page, for the theme's `hook("scripts")`...
pub async fn scripts() -> laravel::Result<String> {
    let installed = laravel::resolve::<Plugins>().await?;
    let mut html = String::new();
    for slug in used_plugins() {
        let Some(plugin) = installed.get(&slug) else {
            continue;
        };
        for script in &plugin.manifest.assets.scripts {
            html.push_str(&format!(
                r#"<script src="{}" defer></script>"#,
                escape(&plugin.asset_url(script))
            ));
        }
    }

    Ok(html)
}

/// The addresses of the stylesheets of the plugins used on this page...
pub async fn stylesheets() -> laravel::Result<Vec<String>> {
    let installed = laravel::resolve::<Plugins>().await?;

    Ok(used_plugins()
        .into_iter()
        .filter_map(|slug| installed.get(&slug))
        .flat_map(|plugin| {
            plugin
                .manifest
                .assets
                .styles
                .iter()
                .map(|style| plugin.asset_url(style))
                .collect::<Vec<_>>()
        })
        .collect())
}

/// Checks the attributes of blocks whose plugin is on against the fields it declares, as a form would: unknown
/// attributes go, missing ones take their defaults, values of the wrong kind are refused. Blocks of plugins that are
/// off or gone are kept as they are, to come back with their plugin.
pub async fn check_blocks(document: &mut Document) -> laravel::Result<Result<(), String>> {
    let installed = laravel::resolve::<Plugins>().await?;

    for (index, block) in document.blocks.iter_mut().enumerate() {
        let Block::Plugin(block) = block else {
            continue;
        };
        let Some(plugin) = installed.get(&block.plugin).filter(|plugin| plugin.is_enabled()) else {
            continue;
        };
        let Some(declared) = plugin
            .manifest
            .blocks
            .iter()
            .find(|declared| declared.name == block.name)
        else {
            return Ok(Err(format!(
                "Block {}: {} has no block called {}.",
                index + 1,
                plugin.manifest.name,
                block.name
            )));
        };

        let mut attrs = Map::new();
        for field in &declared.fields {
            match field.accept(block.attrs.get(&field.key)) {
                Ok(Some(value)) => {
                    attrs.insert(field.key.clone(), value);
                }
                Ok(None) => {}
                Err(message) => return Ok(Err(format!("Block {}: {message}", index + 1))),
            }
        }
        block.attrs = attrs;
    }

    Ok(Ok(()))
}

/// Whether `document` holds a block of a plugin, for callers that can skip the work when it doesn't...
pub fn has_plugin_blocks(document: &Document) -> bool {
    document.blocks.iter().any(|block| matches!(block, Block::Plugin(_)))
}
