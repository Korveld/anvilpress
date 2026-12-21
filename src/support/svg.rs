//! SVG uploads, cleaned: an SVG is XML that may carry scripts, event handlers, links to other sites and HTML in a
//! `foreignObject`. The library keeps only drawing: elements and attributes from fixed lists, links only to the
//! file's own fragments (`#id`), and no DTD, so no entities to expand (XXE, "billion laughs"). The file is written
//! anew from what is kept, never copied from the upload.

use std::fmt::Write;

use roxmltree::{Document, Node, NodeType, ParsingOptions};

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

/// More nodes than any drawing needs; the limit keeps a crafted file from taking the parser's memory.
const MAX_NODES: u32 = 200_000;

/// Static drawing. Left out with everything inside them: `script`, `foreignObject`, `image` (another file or a
/// `data:` address), animation (`set` and `animate` can turn an attribute into a `javascript:` link), `metadata` and
/// anything outside the SVG namespace...
#[rustfmt::skip]
const ELEMENTS: &[&str] = &[
    "svg", "g", "defs", "symbol", "use", "switch", "title", "desc", "style", "path", "rect", "circle", "ellipse",
    "line", "polyline", "polygon", "text", "tspan", "textPath", "linearGradient", "radialGradient", "stop", "pattern",
    "clipPath", "mask", "marker", "filter", "feBlend", "feColorMatrix", "feComponentTransfer", "feComposite",
    "feConvolveMatrix", "feDiffuseLighting", "feDisplacementMap", "feDistantLight", "feDropShadow", "feFlood",
    "feFuncA", "feFuncB", "feFuncG", "feFuncR", "feGaussianBlur", "feMerge", "feMergeNode", "feMorphology", "feOffset",
    "fePointLight", "feSpecularLighting", "feSpotLight", "feTile", "feTurbulence",
];

/// Links are kept as their content: the text and shapes stay, the address goes.
const UNWRAPPED: &[&str] = &["a"];

/// Geometry and presentation; no `on…` handler is among them...
#[rustfmt::skip]
const ATTRIBUTES: &[&str] = &[
    "id", "class", "style", "transform", "viewBox", "preserveAspectRatio", "version", "lang", "width", "height", "x",
    "y", "x1", "y1", "x2", "y2", "cx", "cy", "r", "rx", "ry", "fx", "fy", "fr", "d", "points", "pathLength", "fill",
    "fill-opacity", "fill-rule", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "stroke-miterlimit",
    "stroke-dasharray", "stroke-dashoffset", "stroke-opacity", "opacity", "color", "display", "visibility", "overflow",
    "clip-path", "clip-rule", "mask", "filter", "marker-start", "marker-mid", "marker-end", "paint-order",
    "vector-effect", "shape-rendering", "text-rendering", "image-rendering", "color-interpolation",
    "color-interpolation-filters", "mix-blend-mode", "isolation", "enable-background", "markerWidth", "markerHeight",
    "markerUnits", "refX", "refY", "orient", "gradientUnits", "gradientTransform", "spreadMethod", "offset",
    "stop-color", "stop-opacity", "patternUnits", "patternContentUnits", "patternTransform", "clipPathUnits",
    "maskUnits", "maskContentUnits", "filterUnits", "primitiveUnits", "in", "in2", "result", "stdDeviation", "dx", "dy",
    "mode", "operator", "k1", "k2", "k3", "k4", "values", "type", "tableValues", "slope", "intercept", "amplitude",
    "exponent", "flood-color", "flood-opacity", "lighting-color", "radius", "scale", "xChannelSelector",
    "yChannelSelector", "baseFrequency", "numOctaves", "seed", "stitchTiles", "kernelMatrix", "order", "divisor",
    "bias", "targetX", "targetY", "edgeMode", "preserveAlpha", "surfaceScale", "diffuseConstant", "specularConstant",
    "specularExponent", "azimuth", "elevation", "z", "pointsAtX", "pointsAtY", "pointsAtZ", "limitingConeAngle",
    "font-family", "font-size", "font-style", "font-weight", "font-variant", "font-stretch", "text-anchor",
    "dominant-baseline", "alignment-baseline", "baseline-shift", "letter-spacing", "word-spacing", "text-decoration",
    "writing-mode", "startOffset", "method", "spacing", "lengthAdjust", "textLength", "rotate", "requiredFeatures",
    "systemLanguage",
];

/// Why an upload isn't an SVG the library takes.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not well-formed XML, or XML with a DTD.
    NotXml,
    /// XML, but its root isn't an SVG `<svg>`.
    NotSvg,
}

/// The upload as a clean SVG, with its size in pixels when it gives one.
#[derive(Debug)]
pub struct Cleaned {
    pub svg: String,
    pub size: Option<(i32, i32)>,
}

pub fn sanitize(bytes: &[u8]) -> Result<Cleaned, Refused> {
    let text = std::str::from_utf8(bytes).map_err(|_| Refused::NotXml)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options).map_err(|_| Refused::NotXml)?;

    let root = document.root_element();
    if !is_svg(root, "svg") {
        return Err(Refused::NotSvg);
    }

    let mut svg = String::with_capacity(text.len());
    write_element(&mut svg, root, true);

    Ok(Cleaned { svg, size: size(root) })
}

fn is_svg(node: Node<'_, '_>, name: &str) -> bool {
    node.tag_name().namespace() == Some(SVG_NAMESPACE) && node.tag_name().name() == name
}

fn write_element(out: &mut String, node: Node<'_, '_>, root: bool) {
    let name = node.tag_name().name();

    out.push('<');
    out.push_str(name);
    if root {
        out.push_str(r#" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#);
    }
    for attribute in node.attributes() {
        let Some(written) = attribute_name(attribute.namespace(), attribute.name()) else {
            continue;
        };
        if is_kept(&written, attribute.value()) {
            let _ = write!(out, r#" {written}="{}""#, escape(attribute.value()));
        }
    }

    if name == "style" {
        let css: String = node.children().filter_map(|child| child.text()).collect();
        out.push('>');
        if is_safe_css(&css) {
            out.push_str(&escape(&css));
        }
        let _ = write!(out, "</{name}>");
        return;
    }

    out.push('>');
    write_children(out, node);
    let _ = write!(out, "</{name}>");
}

fn write_children(out: &mut String, node: Node<'_, '_>) {
    for child in node.children() {
        match child.node_type() {
            NodeType::Element if child.tag_name().namespace() != Some(SVG_NAMESPACE) => {}
            NodeType::Element if ELEMENTS.contains(&child.tag_name().name()) => write_element(out, child, false),
            NodeType::Element if UNWRAPPED.contains(&child.tag_name().name()) => write_children(out, child),
            NodeType::Text => out.push_str(&escape(child.text().unwrap_or_default())),
            _ => {}
        }
    }
}

/// The attribute's name as written, when it's one the library keeps.
fn attribute_name(namespace: Option<&str>, name: &str) -> Option<String> {
    match namespace {
        None if ATTRIBUTES.contains(&name) || name == "href" => Some(name.to_owned()),
        Some(XLINK_NAMESPACE) if name == "href" => Some("xlink:href".to_owned()),
        Some(XML_NAMESPACE) if name == "space" || name == "lang" => Some(format!("xml:{name}")),
        _ => None,
    }
}

/// Links only to the file's own fragments, and styles only within the file...
fn is_kept(name: &str, value: &str) -> bool {
    if name == "href" || name == "xlink:href" {
        return value.trim_start().starts_with('#');
    }

    is_safe_css(value)
}

/// CSS that loads nothing from elsewhere and runs nothing: `url(..)` only to `#fragments`, no `@import`, and no
/// escapes that could spell either in disguise.
fn is_safe_css(css: &str) -> bool {
    let squeezed: String = css
        .chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();

    if squeezed.contains('\\')
        || squeezed.contains("@import")
        || squeezed.contains("expression(")
        || squeezed.contains("javascript:")
        || squeezed.contains("-moz-binding")
        || squeezed.contains("behavior:")
    {
        return false;
    }

    squeezed.match_indices("url(").all(|(at, _)| {
        let target = squeezed[at + "url(".len()..].trim_start_matches(['"', '\'']);
        target.starts_with('#')
    })
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            _ => escaped.push(character),
        }
    }

    escaped
}

/// The drawing's size: its `width` and `height` in pixels, or its `viewBox`.
fn size(root: Node<'_, '_>) -> Option<(i32, i32)> {
    let pixels = |name: &str| {
        let value = root.attribute(name)?.trim();
        let number = value.strip_suffix("px").unwrap_or(value);
        number
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite() && *number > 0.0)
    };

    let (width, height) = match (pixels("width"), pixels("height")) {
        (Some(width), Some(height)) => (width, height),
        _ => {
            let view_box: Vec<f64> = root
                .attribute("viewBox")?
                .split([' ', ','])
                .filter(|part| !part.is_empty())
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            match view_box[..] {
                [_, _, width, height] if width > 0.0 && height > 0.0 => (width, height),
                _ => return None,
            }
        }
    };

    Some((to_pixels(width)?, to_pixels(height)?))
}

fn to_pixels(value: f64) -> Option<i32> {
    let rounded = value.round();
    (rounded >= 1.0 && rounded <= f64::from(i32::MAX)).then_some(rounded as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(svg: &str) -> String {
        sanitize(svg.as_bytes()).expect("an SVG").svg
    }

    #[test]
    fn drawing_survives() {
        let svg = clean(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10">
                <defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs>
                <style>.a { fill: url(#g); }</style>
                <path class="a" d="M0 0h10v10z" fill="url(#g)"/><use xlink:href="#g"/><text x="1">A &amp; B</text>
            </svg>"##,
        );

        for kept in [
            r#"<linearGradient id="g">"#,
            r#"<stop offset="0" stop-color="red">"#,
            ".a { fill: url(#g); }",
            r#"<path class="a" d="M0 0h10v10z" fill="url(#g)">"#,
            r##"<use xlink:href="#g">"##,
            "A &amp; B",
        ] {
            assert!(svg.contains(kept), "{kept} is missing from {svg}");
        }
    }

    #[test]
    fn scripts_and_links_out_go() {
        let svg = clean(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" onload="alert(1)">
                <script>alert(2)</script>
                <foreignObject><body xmlns="http://www.w3.org/1999/xhtml"><script>alert(3)</script></body></foreignObject>
                <a href="javascript:alert(4)"><rect width="1" height="1" onclick="alert(5)"/></a>
                <a xlink:href="&#106;avascript:alert(6)"><circle r="1"/></a>
                <use href="https://evil.example/sprite.svg#x"/><use xlink:href="data:image/svg+xml,&lt;svg/&gt;"/>
                <image href="https://evil.example/pixel.png"/>
                <set attributeName="href" to="javascript:alert(7)"/>
                <animate attributeName="xlink:href" values="javascript:alert(8)"/>
                <style>@import url(https://evil.example/x.css); rect { background: url(https://evil.example/t) }</style>
                <rect style="fill: u\72l(https://evil.example/)"/>
                <h:script xmlns:h="http://www.w3.org/1999/xhtml">alert(9)</h:script>
                <?xml-stylesheet href="https://evil.example/x.css"?><!-- <script>alert(10)</script> -->
            </svg>"#,
        );

        for gone in [
            "alert",
            "javascript",
            "onload",
            "onclick",
            "script",
            "foreignObject",
            "evil.example",
            "data:",
            "<image",
            "<set",
            "<animate",
            "@import",
            "<a ",
        ] {
            assert!(!svg.contains(gone), "{gone} survived in {svg}");
        }
        assert!(svg.contains(r#"<rect width="1" height="1">"#), "{svg}");
        assert!(svg.contains(r#"<circle r="1">"#), "{svg}");
    }

    #[test]
    fn dtds_are_refused_so_entities_never_expand() {
        let xxe = r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY x SYSTEM "file:///etc/passwd">]>
            <svg xmlns="http://www.w3.org/2000/svg"><text>&x;</text></svg>"#;
        let laughs = r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;">
            <!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;&c;&c;">]>
            <svg xmlns="http://www.w3.org/2000/svg"><text>&d;</text></svg>"#;

        assert_eq!(sanitize(xxe.as_bytes()).unwrap_err(), Refused::NotXml);
        assert_eq!(sanitize(laughs.as_bytes()).unwrap_err(), Refused::NotXml);
    }

    #[test]
    fn only_svg_documents_pass() {
        assert_eq!(
            sanitize(b"<html><body><script>alert(1)</script></body></html>").unwrap_err(),
            Refused::NotSvg
        );
        assert_eq!(
            sanitize(b"<svg><rect/></svg>").unwrap_err(),
            Refused::NotSvg,
            "no SVG namespace"
        );
        assert_eq!(sanitize(b"not xml at all").unwrap_err(), Refused::NotXml);
        assert_eq!(
            sanitize(&[0x1f, 0x8b, 0x08, 0x00]).unwrap_err(),
            Refused::NotXml,
            "gzip (.svgz)"
        );
    }

    #[test]
    fn the_size_comes_from_width_and_height_or_the_view_box() {
        let size = |svg: &str| sanitize(svg.as_bytes()).unwrap().size;

        assert_eq!(
            size(r#"<svg xmlns="http://www.w3.org/2000/svg" width="120px" height="80"/>"#),
            Some((120, 80))
        );
        assert_eq!(
            size(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"/>"#),
            Some((24, 24))
        );
        assert_eq!(
            size(r#"<svg xmlns="http://www.w3.org/2000/svg" width="50%" height="1em"/>"#),
            None
        );
    }
}
