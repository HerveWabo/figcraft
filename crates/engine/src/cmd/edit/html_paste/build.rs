use std::collections::HashMap;

use base64::Engine as _;
use figcraft_color::{Color, ImageScaleMode, Paint};
use figcraft_doc::{LetterSpacing, LineHeight, Node, NodeId, NodeKind, TextAlignH, TextAutoResize, TextData};

use super::css::{
    apply_borders, apply_box_shadows, apply_text_transform, parse_border, parse_corner_radii, parse_css_color, parse_linear_gradient, parse_px,
};
use super::dom::{DomNode, resolve_styles};
use super::fonts::{fit_fallback_text_to_browser_box, looks_condensed_font_name, resolve_font_family_and_style, try_condensed_metric_match};
use super::layout::refine_and_attach_auto_layout;

const TYPOGRAPHY: &[&str] = &[
    "color",
    "font-size",
    "font-weight",
    "font-style",
    "font-family",
    "text-align",
    "line-height",
    "letter-spacing",
    "text-transform",
    "text-decoration-line",
];

type Styles = HashMap<String, String>;

/// Animation wrappers often contain a positioned span per word. Only collapse
/// plain, uniformly styled spans, never decorated boxes or mixed typography.
fn collect_words<'a>(
    children: &'a [DomNode],
    rules: &HashMap<String, Styles>,
    inherited: &Styles,
    top: f64,
    words: &mut Vec<(&'a str, f64)>,
) -> Option<()> {
    for child in children {
        let DomNode::Element { tag, attrs, children, .. } = child else { return None };
        if tag != "span" || children.is_empty() || !attrs.contains_key("data-fc-x") {
            return None;
        }
        let y = top + attrs.get("data-fc-y")?.parse::<f64>().ok()?;
        let css = resolve_styles(tag, attrs, rules, inherited);
        if has_visible_box_style(&css)
            || css.get("display").is_some_and(|v| v == "none")
            || TYPOGRAPHY.iter().any(|&key| css.get(key).is_some_and(|v| Some(v) != inherited.get(key)))
        {
            return None;
        }
        if let [DomNode::Text(word)] = children.as_slice() {
            if word.contains(char::is_whitespace) {
                return None;
            }
            words.push((word, y));
        } else {
            collect_words(children, rules, inherited, y, words)?;
        }
    }
    Some(())
}

pub(super) fn build_node(
    dom: &DomNode,
    rules: &HashMap<String, HashMap<String, String>>,
    inherited: &HashMap<String, String>,
    out: &mut Vec<Node>,
    pending_images: &mut Vec<(String, Vec<u8>, u32, u32)>,
) -> Option<usize> {
    match dom {
        DomNode::Text(txt) => {
            let idx = out.len();
            let mut node = make_text_node(txt, inherited, "Text", None, None);
            node.id = NodeId(idx as u64);
            out.push(node);
            Some(idx)
        }
        DomNode::Element { tag, attrs, children, raw_outer } => {
            if matches!(tag.as_str(), "head" | "style" | "title") || attrs.contains_key("data-fc-font-src") {
                return None;
            }
            let styles = resolve_styles(tag, attrs, rules, inherited);
            if styles.get("display").is_some_and(|d| d == "none") {
                return None;
            }

            let fc_x = attrs.get("data-fc-x").and_then(|v| v.parse::<f64>().ok());
            let fc_y = attrs.get("data-fc-y").and_then(|v| v.parse::<f64>().ok());
            let fc_w = attrs.get("data-fc-w").and_then(|v| v.parse::<f64>().ok()).filter(|&v| v > 0.0);
            let fc_h = attrs.get("data-fc-h").and_then(|v| v.parse::<f64>().ok()).filter(|&v| v > 0.0);

            // Build inherited typography map for children
            let mut next_inherited = inherited.clone();
            next_inherited.extend(styles.iter().filter(|(k, _)| k.starts_with("--")).map(|(k, v)| (k.clone(), v.clone())));
            // Only apply semantic HTML tag defaults (`<em>`, `<strong>`) to raw hand-written HTML.
            // Browser-captured elements (`data-fc-x`) already carry exact computed `font-style`/`font-weight`,
            // so `<i>`/`<em>` styled with `font-style: normal` must stay upright.
            if !attrs.contains_key("data-fc-x") {
                apply_semantic_text_defaults(tag, &mut next_inherited);
            }
            for &prop in TYPOGRAPHY {
                if let Some(v) = styles.get(prop) {
                    next_inherited.insert(prop.to_string(), v.clone());
                }
            }

            // Inline <svg> -> import full vector subtree into FigCraft
            if tag == "svg"
                && let Some(svg_src) = raw_outer
                && let Some(idx) = build_svg_node(svg_src, fc_x, fc_y, out)
            {
                return Some(idx);
            }

            // <img> with data:image/...;base64,... (WebP, PNG, JPEG, GIF, AVIF, etc.)
            if tag == "img"
                && let Some(idx) = build_img_node(tag, attrs, &styles, (fc_x, fc_y, fc_w, fc_h), out, pending_images)
            {
                return Some(idx);
            }

            // <input> / <textarea> -> Frame with icon children + placeholder/value text child
            if matches!(tag.as_str(), "input" | "textarea") {
                let input_ctx =
                    InputBuildCtx { tag, attrs, children, rules, styles: &styles, next_inherited: &next_inherited, geom: (fc_x, fc_y, fc_w, fc_h) };
                return Some(build_input_node(&input_ctx, out, pending_images));
            }

            let mut words = Vec::new();
            let paragraph = if fc_w.is_some()
                && fc_h.is_some()
                && (matches!(tag.as_str(), "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
                    || (matches!(tag.as_str(), "div" | "span") && !styles.get("display").is_some_and(|d| d.contains("flex") || d.contains("grid"))))
                && collect_words(children, rules, &next_inherited, 0.0, &mut words).is_some()
                && (words.len() >= 3 || (tag == "p" && words.len() >= 2))
                && words.iter().any(|(word, _)| word.chars().count() > 1 && word.chars().any(char::is_alphabetic))
            {
                Some(words.iter().map(|(word, _)| *word).collect::<Vec<_>>().join(" "))
            } else {
                None
            };
            let text = match children.as_slice() {
                [DomNode::Text(txt)] => Some(txt.as_str()),
                _ => paragraph.as_deref(),
            };
            if !has_visible_box_style(&styles)
                && let Some(txt) = text
            {
                let idx = out.len();
                let mut text_styles = next_inherited.clone();
                apply_heading_defaults(tag, &mut text_styles);
                let w = fc_w.or_else(|| styles.get("width").and_then(|v| parse_px(v)));
                let h = fc_h.or_else(|| styles.get("height").and_then(|v| parse_px(v)));
                let mut node = make_text_node(txt, &text_styles, tag, w, h);
                if let (Some(width), Some(height), NodeKind::Text(td)) = (fc_w, fc_h, &mut node.kind) {
                    if paragraph.is_some() {
                        let mut starts = Vec::new();
                        let mut offset = 0;
                        let mut row = words[0].1;
                        for (word, y) in words {
                            if y > row + td.style.font_size * 0.5 {
                                starts.push(offset);
                                row = y;
                            }
                            offset += word.chars().count() + 1;
                        }
                        td.save_breaks_in(starts, width, height);
                    } else {
                        fit_captured_word(td, width, height);
                    }
                }
                node.id = NodeId(idx as u64);
                if let (Some(x), Some(y)) = (fc_x, fc_y) {
                    node.transform = figcraft_geom::Affine::translate((x, y));
                }
                out.push(node);
                return Some(idx);
            }

            let mut child_indices = Vec::new();
            let mut children_have_exact_pos = false;
            for c in children {
                if let DomNode::Element { attrs: ca, .. } = c
                    && ca.contains_key("data-fc-x")
                {
                    children_have_exact_pos = true;
                }
                if let Some(ci) = build_node(c, rules, &next_inherited, out, pending_images) {
                    child_indices.push(NodeId(ci as u64));
                }
            }

            let idx = out.len();
            let w = fc_w.or_else(|| styles.get("width").and_then(|v| parse_px(v))).unwrap_or(320.0);
            let h = fc_h.or_else(|| styles.get("height").and_then(|v| parse_px(v))).unwrap_or(120.0);
            let mut frame = Node::new(NodeId(idx as u64), NodeKind::Frame, tag_display_name(tag, attrs), w, h);
            frame.fills.clear();
            if let (Some(x), Some(y)) = (fc_x, fc_y) {
                frame.transform = figcraft_geom::Affine::translate((x, y));
            }
            frame.children = child_indices;

            apply_frame_visuals(&mut frame, attrs, &styles, w, h, pending_images);
            refine_and_attach_auto_layout(&mut frame, &styles, w, h, children_have_exact_pos, out);

            out.push(frame);
            Some(idx)
        }
    }
}

fn has_visible_box_style(styles: &HashMap<String, String>) -> bool {
    let has_visible_bg =
        styles.get("background-color").or_else(|| styles.get("background")).and_then(|v| parse_css_color(v)).is_some_and(|c| c.a > 0.0)
            || styles.get("background-image").or_else(|| styles.get("background")).is_some_and(|v| v.contains("gradient("));
    let has_visible_border = ["border", "border-top", "border-right", "border-bottom", "border-left"].iter().any(|k| {
        styles.get(*k).is_some_and(|b| {
            let (bw, bc) = parse_border(b);
            bc.is_some() && bw.unwrap_or(0.0) > 0.0
        })
    });
    has_visible_bg || has_visible_border
}

fn normalize_svg_translate(input: &str, fn_name: &str) -> String {
    let needle = format!("{fn_name}(");
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find(&needle) {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + needle.len()..];
        if let Some(close) = after.find(')') {
            let args: Vec<&str> = after[..close].split(',').map(str::trim).collect();
            let x_val = args.first().and_then(|a| a.trim_end_matches("px").trim().parse::<f64>().ok()).unwrap_or(0.0);
            let y_val = args.get(1).and_then(|a| a.trim_end_matches("px").trim().parse::<f64>().ok()).unwrap_or(0.0);
            out.push_str(&format!("translate({x_val}, {y_val})"));
            rest = &after[close + 1..];
        } else {
            out.push_str(&needle);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Converts CSS 3D/pixel-unit transforms (e.g. `translate3d(0px, 0px, 0px)` and
/// `translate(0px, 0px)`) on `<svg>` elements into unitless 2D SVG `translate(x, y)` so `usvg`
/// imports them cleanly without warnings.
fn sanitize_svg_for_usvg(svg: &str) -> String {
    let step1 = normalize_svg_translate(svg, "translate3d");
    normalize_svg_translate(&step1, "translate")
}

fn build_svg_node(svg_src: &str, fc_x: Option<f64>, fc_y: Option<f64>, out: &mut Vec<Node>) -> Option<usize> {
    fn copy_svg_tree(svg_doc: &figcraft_doc::Document, id: NodeId, out: &mut Vec<Node>) -> Option<usize> {
        let src = svg_doc.node(id)?;
        let mut child_ids = Vec::new();
        for &cid in &src.children {
            if let Some(ci) = copy_svg_tree(svg_doc, cid, out) {
                child_ids.push(NodeId(ci as u64));
            }
        }
        let idx = out.len();
        let mut node = src.clone();
        node.id = NodeId(idx as u64);
        node.children = child_ids;
        out.push(node);
        Some(idx)
    }

    let cleaned_svg = sanitize_svg_for_usvg(svg_src);
    let mut svg_doc = figcraft_doc::Document::new("svg");
    let &page_id = svg_doc.pages.first()?;
    let root_id = figcraft_svg::import_svg(&mut svg_doc, cleaned_svg.as_bytes(), page_id, 0.0, 0.0, "svg").ok()?;
    let idx = copy_svg_tree(&svg_doc, root_id, out)?;
    if let (Some(x), Some(y)) = (fc_x, fc_y) {
        out[idx].transform = figcraft_geom::Affine::translate((x, y));
    }
    Some(idx)
}

fn build_img_node(
    tag: &str,
    attrs: &HashMap<String, String>,
    styles: &HashMap<String, String>,
    geom: (Option<f64>, Option<f64>, Option<f64>, Option<f64>),
    out: &mut Vec<Node>,
    pending_images: &mut Vec<(String, Vec<u8>, u32, u32)>,
) -> Option<usize> {
    let (fc_x, fc_y, fc_w, fc_h) = geom;
    let src = attrs.get("src")?;
    let (mime, b64) = src.strip_prefix("data:")?.split_once(";base64,")?;
    if !mime.starts_with("image/") {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    let w = fc_w.or_else(|| styles.get("width").and_then(|v| parse_px(v))).or_else(|| attrs.get("width").and_then(|v| parse_px(v))).unwrap_or(100.0);
    let h =
        fc_h.or_else(|| styles.get("height").and_then(|v| parse_px(v))).or_else(|| attrs.get("height").and_then(|v| parse_px(v))).unwrap_or(100.0);
    let iw = w.round().max(1.0) as u32;
    let ih = h.round().max(1.0) as u32;
    let key = image_content_key("html-img", &bytes);
    pending_images.push((key.clone(), bytes, iw, ih));
    let idx = out.len();
    let mut rect = Node::new(NodeId(idx as u64), NodeKind::Rectangle, tag_display_name(tag, attrs), w, h);
    rect.fills.clear();
    if let (Some(x), Some(y)) = (fc_x, fc_y) {
        rect.transform = figcraft_geom::Affine::translate((x, y));
    }
    let scale_mode = match styles.get("object-fit").map(String::as_str) {
        Some("contain") | Some("scale-down") => ImageScaleMode::Fit,
        _ => ImageScaleMode::Fill,
    };
    rect.fills.push(Paint::image(key, scale_mode));
    rect.corners.radii = parse_corner_radii(styles, w, h);
    apply_box_shadows(&mut rect, styles);
    out.push(rect);
    Some(idx)
}

struct InputBuildCtx<'a> {
    tag: &'a str,
    attrs: &'a HashMap<String, String>,
    children: &'a [DomNode],
    rules: &'a HashMap<String, HashMap<String, String>>,
    styles: &'a HashMap<String, String>,
    next_inherited: &'a HashMap<String, String>,
    geom: (Option<f64>, Option<f64>, Option<f64>, Option<f64>),
}

fn build_input_node(ctx: &InputBuildCtx<'_>, out: &mut Vec<Node>, pending_images: &mut Vec<(String, Vec<u8>, u32, u32)>) -> usize {
    let &InputBuildCtx { tag, attrs, children, rules, styles, next_inherited, geom: (fc_x, fc_y, fc_w, fc_h) } = ctx;
    let mut extra_children = Vec::new();
    for c in children {
        if let Some(ci) = build_node(c, rules, next_inherited, out, pending_images) {
            extra_children.push(NodeId(ci as u64));
        }
    }
    let idx = out.len();
    let w = fc_w.or_else(|| styles.get("width").and_then(|v| parse_px(v))).unwrap_or(280.0);
    let h = fc_h.or_else(|| styles.get("height").and_then(|v| parse_px(v))).unwrap_or(40.0);
    let mut frame = Node::new(NodeId(idx as u64), NodeKind::Frame, tag_display_name(tag, attrs), w, h);
    frame.fills.clear();
    frame.children = extra_children;
    if let (Some(x), Some(y)) = (fc_x, fc_y) {
        frame.transform = figcraft_geom::Affine::translate((x, y));
    }
    if let Some(bg) = styles.get("background-color").or_else(|| styles.get("background"))
        && let Some(color) = parse_css_color(bg)
    {
        frame.fills.push(Paint::solid(color));
    }
    apply_borders(&mut frame, styles);
    frame.corners.radii = parse_corner_radii(styles, w, h);
    apply_box_shadows(&mut frame, styles);
    out.push(frame);

    if let Some(ph) = attrs.get("value").or_else(|| attrs.get("placeholder"))
        && !ph.trim().is_empty()
    {
        let tidx = out.len();
        let pl = styles.get("padding-left").and_then(|v| parse_px(v)).unwrap_or(12.0);
        let fs = styles.get("font-size").and_then(|v| parse_px(v)).unwrap_or(14.0);
        let mut ph_styles = next_inherited.clone();
        if attrs.get("value").is_none() {
            ph_styles.insert("color".into(), "rgb(115, 115, 115)".into());
        }
        let mut tnode = make_text_node(ph.trim(), &ph_styles, "placeholder", Some((w - pl - 12.0).max(40.0)), Some(fs * 1.4));
        tnode.id = NodeId(tidx as u64);
        tnode.transform = figcraft_geom::Affine::translate((pl, ((h - fs * 1.3) / 2.0).max(4.0)));
        out.push(tnode);
        out[idx].children.push(NodeId(tidx as u64));
    }
    idx
}

fn apply_frame_visuals(
    frame: &mut Node,
    attrs: &HashMap<String, String>,
    styles: &HashMap<String, String>,
    w: f64,
    h: f64,
    pending_images: &mut Vec<(String, Vec<u8>, u32, u32)>,
) {
    if let Some(bg) = styles.get("background-color").or_else(|| styles.get("background"))
        && let Some(color) = parse_css_color(bg)
    {
        frame.fills.push(Paint::solid(color));
    }
    if let Some(bg_img) = styles.get("background-image").or_else(|| styles.get("background"))
        && let Some(grad) = parse_linear_gradient(bg_img, w, h)
    {
        frame.fills.push(Paint::gradient(grad));
    }
    if let Some(bg_img) = attrs.get("data-fc-bg-img")
        && let Some((mime, b64)) = bg_img.strip_prefix("data:").and_then(|s| s.split_once(";base64,"))
        && mime.starts_with("image/")
        && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64.trim())
    {
        let key = image_content_key("html-bg", &bytes);
        pending_images.push((key.clone(), bytes, w.round() as u32, h.round() as u32));
        frame.fills.push(Paint::image(key, ImageScaleMode::Fill));
    }
    frame.clip = styles.get("overflow").is_some_and(|o| o.contains("hidden") || o.contains("clip"));
    apply_borders(frame, styles);
    frame.corners.radii = parse_corner_radii(styles, w, h);
    apply_box_shadows(frame, styles);
    if let Some(op) = styles.get("opacity").and_then(|v| v.parse::<f32>().ok()) {
        frame.opacity = op.clamp(0.0, 1.0);
    }
}

fn tag_display_name(tag: &str, attrs: &HashMap<String, String>) -> String {
    if let Some(id) = attrs.get("id") {
        return format!("{tag}#{id}");
    }
    if let Some(cls) = attrs.get("class").and_then(|c| c.split_whitespace().next()) {
        return format!("{tag}.{cls}");
    }
    tag.to_string()
}

fn apply_semantic_text_defaults(tag: &str, styles: &mut HashMap<String, String>) {
    match tag {
        "strong" | "b" => {
            styles.insert("font-weight".into(), "700".into());
        }
        "em" | "i" | "cite" | "dfn" | "var" => {
            styles.insert("font-style".into(), "italic".into());
        }
        _ => {}
    }
}

fn apply_heading_defaults(tag: &str, styles: &mut HashMap<String, String>) {
    if !styles.contains_key("font-size") {
        let size = match tag {
            "h1" => "32px",
            "h2" => "24px",
            "h3" => "20px",
            "h4" => "18px",
            "h5" => "16px",
            "h6" => "14px",
            _ => return,
        };
        styles.insert("font-size".into(), size.into());
        styles.entry("font-weight".into()).or_insert_with(|| "700".into());
    }
}

/// Snapshot can position every word independently. A wrapped last glyph then
/// lands on the next row, which already has its own positioned words.
fn fit_captured_word(td: &mut TextData, width: f64, height: f64) {
    let size = td.style.font_size;
    let leading = td.style.line_height.resolve(size, 1.2);
    if td.characters.contains(char::is_whitespace) || height > leading * 1.5 || width < 1.0 {
        return;
    }
    let natural = figcraft_text::layout(td, None, None).width;
    if natural <= width || natural > width * 1.5 {
        return;
    }
    // Leave a fraction of a pixel for rounding. Fixed letter spacing doesn't
    // scale with the font, so recheck the actual shaped result.
    td.style.font_size *= (width - 0.25) / natural;
    for _ in 0..3 {
        if figcraft_text::layout(td, Some(width), None).lines.len() <= 1 {
            return;
        }
        td.style.font_size *= 0.98;
    }
}

fn make_text_node(text: &str, styles: &HashMap<String, String>, name: &str, explicit_w: Option<f64>, explicit_h: Option<f64>) -> Node {
    let font_size = styles.get("font-size").and_then(|v| parse_px(v)).unwrap_or(16.0);
    let weight = styles
        .get("font-weight")
        .and_then(|v| match v.trim().to_ascii_lowercase().as_str() {
            "bold" | "bolder" => Some(700),
            "lighter" => Some(300),
            "normal" => Some(400),
            other => other.parse::<f64>().ok().map(|n| n.round().clamp(100.0, 900.0) as u16),
        })
        .unwrap_or(400);
    let color = styles.get("color").and_then(|v| parse_css_color(v)).unwrap_or(Color::BLACK);
    let align = match styles.get("text-align").map(String::as_str) {
        Some("center") => TextAlignH::Center,
        Some("right") | Some("end") => TextAlignH::Right,
        Some("justify") => TextAlignH::Justified,
        _ => TextAlignH::Left,
    };

    let transformed = apply_text_transform(text, styles.get("text-transform").map(String::as_str));
    let mut data = TextData::new(transformed);
    let italic = styles.get("font-style").is_some_and(|s| {
        let l = s.trim().to_ascii_lowercase();
        l.starts_with("italic") || l.starts_with("oblique")
    });
    let (resolved_family, resolved_style, missing_primary, category) =
        resolve_font_family_and_style(styles.get("font-family").map(String::as_str), weight, italic);
    data.style.font_family = resolved_family;
    data.style.font_style = resolved_style;
    data.style.font_size = font_size;
    if let Some(lh) = styles.get("line-height") {
        data.style.line_height = if let Ok(scale) = lh.parse::<f64>() {
            LineHeight::Percent(scale * 100.0)
        } else if let Some(percent) = lh.strip_suffix('%').and_then(|v| v.parse().ok()) {
            LineHeight::Percent(percent)
        } else {
            parse_px(lh).map_or(LineHeight::Auto, LineHeight::Pixels)
        };
    }
    if let Some(ls) = styles.get("letter-spacing").and_then(|v| parse_px(v)) {
        data.style.letter_spacing = LetterSpacing::Pixels(ls);
    }
    data.align_h = align;
    if explicit_w.is_some() {
        data.auto_resize = TextAutoResize::Height;
    }

    let w = explicit_w.unwrap_or_else(|| (text.len() as f64 * font_size * 0.55).max(40.0));
    let h = explicit_h.unwrap_or(font_size * 1.4);
    let mut node = Node::new(NodeId(0), NodeKind::Text(data.into()), name.to_string(), w, h);
    node.fills.clear();
    node.fills.push(Paint::solid(color));
    if let Some(ref primary) = missing_primary {
        let name_hint_condensed = looks_condensed_font_name(primary);
        if let (Some(_), Some(bh)) = (explicit_w, explicit_h) {
            try_condensed_metric_match(&mut node, bh, weight, italic, name_hint_condensed, category);
            fit_fallback_text_to_browser_box(&mut node, bh);
        } else if name_hint_condensed {
            try_condensed_metric_match(&mut node, h, weight, italic, true, category);
        }
    }
    node
}

fn image_content_key(prefix: &str, bytes: &[u8]) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for &b in bytes {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0100_0000_01b3);
        h2 = h2.wrapping_mul(0x0100_0000_01b3);
        h2 ^= u64::from(b).wrapping_add(0x9e37_79b9);
    }
    format!("{prefix}-{h1:016x}{h2:016x}-{}", bytes.len())
}
