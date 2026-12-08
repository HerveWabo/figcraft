use base64::Engine as _;
use figcraft_doc::{Node, NodeKind};

use super::dom::DomNode;

pub(super) fn load_embedded_fonts(nodes: &[DomNode]) {
    for n in nodes {
        if let DomNode::Element { attrs, children, .. } = n {
            if let Some(src) = attrs.get("data-fc-font-src")
                && let Some((_, b64)) = src.strip_prefix("data:").and_then(|s| s.split_once(";base64,"))
                && let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64.trim())
                && bytes.len() >= 4096
            {
                let _ = figcraft_text::load_font_bytes(bytes);
            }
            load_embedded_fonts(children);
        }
    }
}

fn measure_text_node_size(node: &Node) -> Option<(f64, f64)> {
    use figcraft_layout::Measure as _;

    let mut probe = figcraft_doc::Document::new("text-probe");
    let &page_id = probe.pages.first()?;
    let mut test_node = node.clone();
    test_node.id = probe.alloc_id();
    test_node.transform = figcraft_geom::Affine::IDENTITY;
    let tid = probe.insert(test_node, page_id, None).ok()?;
    crate::measure::TextMeasure.text_size(&probe, tid)
}

pub(super) fn looks_condensed_font_name(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [
        "condensed",
        "narrow",
        "compact",
        "compressed",
        "anton",
        "bebas",
        "oswald",
        "druk",
        "tungsten",
        "impact",
        "fjalla",
        "league gothic",
        "big shoulders",
        "six caps",
        "pathway gothic",
    ]
    .iter()
    .any(|kw| l.contains(kw))
}

/// When a missing remote web font is narrower/more compact than standard sans (detected either by
/// its name or mathematically because the normal-width fallback wraps past `browser_h`), probe
/// installed condensed/compact faces at the original `font_size` and pick the closest metric match.
pub(super) fn try_condensed_metric_match(
    node: &mut Node,
    browser_h: f64,
    target_weight: u16,
    italic: bool,
    name_hint_condensed: bool,
) {
    let Some((_, base_h)) = measure_text_node_size(node) else {
        return;
    };
    let overflows = base_h > browser_h * 1.12;
    if !overflows && !name_hint_condensed {
        return;
    }

    let is_display_caps = match &node.kind {
        NodeKind::Text(td) => {
            td.style.font_size >= 32.0
                && !td.characters.is_empty()
                && td.characters.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase)
        }
        _ => return,
    };
    let effective_weight = if is_display_caps && target_weight <= 500 {
        700
    } else {
        target_weight
    };

    let condensed_families = [
        "Impact",
        "DIN Condensed",
        "Helvetica Neue",
        "Avenir Next Condensed",
        "Futura",
        "Arial Narrow",
        "PT Sans Narrow",
        "Roboto Condensed",
        "Barlow Condensed",
    ];

    let mut best: Option<(String, String, f64)> = None;
    for fam in condensed_families {
        if !figcraft_text::has_family(fam) {
            continue;
        }
        let styles = figcraft_text::family_style_weights(fam);
        let is_multi_width = matches!(fam, "Helvetica Neue" | "Futura");
        for (st_name, st_weight) in styles {
            let st_lower = st_name.to_ascii_lowercase();
            let is_ital = st_lower.contains("italic") || st_lower.contains("oblique");
            if is_ital != italic {
                continue;
            }
            if is_multi_width && !st_lower.contains("condensed") {
                continue;
            }
            let mut probe_node = node.clone();
            if let NodeKind::Text(ref mut td) = probe_node.kind {
                td.style.font_family = fam.to_string();
                td.style.font_style = st_name.clone();
            }
            let Some((_, mh)) = measure_text_node_size(&probe_node) else {
                continue;
            };
            let overflow_penalty = if mh > browser_h * 1.15 {
                (mh - browser_h) * 4.0 + 1_000.0
            } else {
                0.0
            };
            let height_err = (mh - browser_h).abs();
            // Impact reports weight 400 in OS/2 despite being heavy display; treat it as heavy for display caps.
            let visual_weight = if fam == "Impact" { 800 } else { st_weight };
            let weight_err = f64::from(visual_weight.abs_diff(effective_weight)) * 0.15;
            let score = overflow_penalty + height_err + weight_err;
            if best.as_ref().is_none_or(|(_, _, s)| score < *s) {
                best = Some((fam.to_string(), st_name, score));
            }
        }
    }

    if let Some((fam, style, _)) = best
        && let NodeKind::Text(ref mut td) = node.kind
    {
        td.style.font_family = fam;
        td.style.font_style = style;
    }
}

/// When a missing remote/condensed webfont falls back to a wider local font, the wider glyphs can
/// wrap onto extra lines and collide with sibling layers below. Measure the shaped box and
/// proportionally shrink `font_size` until it fits within the browser-computed height.
pub(super) fn fit_fallback_text_to_browser_box(node: &mut Node, browser_h: f64) {
    let max_allowed_h = (browser_h * 1.25).max(browser_h + 12.0);
    for _ in 0..8 {
        let Some((_mw, mh)) = measure_text_node_size(node) else {
            return;
        };
        if mh <= max_allowed_h {
            return;
        }
        if let NodeKind::Text(ref mut td) = node.kind {
            let next_size = (td.style.font_size * 0.88).max(8.0);
            if (td.style.font_size - next_size).abs() < 0.25 {
                return;
            }
            td.style.font_size = next_size;
        } else {
            return;
        }
    }
}

fn best_style_for_family(family: &str, target_weight: u16, italic: bool) -> Option<(String, u32)> {
    let styles = figcraft_text::family_style_weights(family);
    styles
        .into_iter()
        .map(|(name, w)| {
            let l = name.to_ascii_lowercase();
            let is_ital = l.contains("italic") || l.contains("oblique") || l.contains("slanted");
            let italic_penalty: u32 = if is_ital == italic { 0 } else { 10_000 };
            let condensed_penalty: u32 = if l.contains("condensed") { 500 } else { 0 };
            let score = italic_penalty + condensed_penalty + u32::from(w.abs_diff(target_weight));
            (name, score)
        })
        .min_by_key(|(_, score)| *score)
}

/// Resolves a CSS `font-family` list + numeric `font-weight` + `italic` flag against the actual
/// installed/embedded font database (`figcraft_text::has_family` + `family_style_weights`),
/// avoiding `find_face`'s silent Regular stand-in for missing remote web fonts.
/// Returns `(family, style, missing_primary_family)`.
pub(super) fn resolve_font_family_and_style(
    css_family: Option<&str>,
    target_weight: u16,
    italic: bool,
) -> (String, String, Option<String>) {
    figcraft_text::scan_system_fonts();

    let mut primary_requested: Option<String> = None;
    let mut css_fallbacks: Vec<String> = Vec::new();
    let mut is_mono = false;
    let mut is_serif = false;

    if let Some(raw) = css_family {
        for part in raw.split(',') {
            let clean = part.trim().trim_matches(|c| c == '"' || c == '\'').trim();
            if clean.is_empty() {
                continue;
            }
            let lower = clean.to_ascii_lowercase();
            match lower.as_str() {
                "monospace" | "ui-monospace" => {
                    is_mono = true;
                    continue;
                }
                "serif" | "ui-serif" => {
                    is_serif = true;
                    continue;
                }
                "sans-serif" | "system-ui" | "-apple-system" | "ui-sans-serif" => continue,
                _ => {}
            }
            if primary_requested.is_none() {
                primary_requested = Some(clean.to_string());
            } else {
                css_fallbacks.push(clean.to_string());
            }
        }
    }

    // 1. Exact primary match installed/loaded (including embedded @font-face fonts),
    //    provided it actually supplies the requested italic/upright slant.
    if let Some(ref primary) = primary_requested
        && figcraft_text::has_family(primary)
        && let Some((style, score)) = best_style_for_family(primary, target_weight, italic)
        && score < 10_000
    {
        return (primary.clone(), style, None);
    }

    // 2. Primary is missing: pick the fallback family that best preserves weight & italic style
    // (e.g. `Inter, Arial, sans-serif` weight 500 prefers SF Pro / Helvetica Neue Medium over Arial Regular).
    let mut candidates: Vec<String> = Vec::new();
    let system_fallbacks: &[&str] = if is_mono {
        &["SF Mono", "Menlo", "JetBrains Mono", "Monaco", "Courier New"]
    } else if is_serif {
        &["Georgia", "Times New Roman", "Baskerville", "Palatino"]
    } else {
        &["Inter", "SF Pro Display", "SF Pro Text", "Helvetica Neue", "Arial"]
    };
    for f in system_fallbacks {
        candidates.push((*f).to_string());
    }
    for f in css_fallbacks {
        if !candidates.iter().any(|c| c.eq_ignore_ascii_case(&f)) {
            candidates.push(f);
        }
    }

    let mut best: Option<(String, String, u32)> = None;
    for (idx, fam) in candidates.into_iter().enumerate() {
        if !figcraft_text::has_family(&fam) {
            continue;
        }
        if let Some((style, style_score)) = best_style_for_family(&fam, target_weight, italic) {
            let total_score = style_score + (idx as u32) * 15;
            if best.as_ref().is_none_or(|(_, _, s)| total_score < *s) {
                best = Some((fam, style, total_score));
            }
        }
    }

    if let Some((fam, style, _)) = best {
        return (fam, style, primary_requested);
    }

    let fallback_style = match (target_weight, italic) {
        (700.., true) => "Bold Italic",
        (700.., false) => "Bold",
        (600..700, true) => "SemiBold Italic",
        (600..700, false) => "SemiBold",
        (500..600, true) => "Medium Italic",
        (500..600, false) => "Medium",
        (_, true) => "Italic",
        (_, false) => "Regular",
    };
    ("Inter".to_string(), fallback_style.to_string(), primary_requested)
}

