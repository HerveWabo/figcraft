//! HTML/CSS clipboard paste importer.
//!
//! Converts raw or browser-captured HTML+CSS (including inline SVGs, base64 images,
//! embedded `@font-face` fonts, gradients, shadows, and dry-run verified AutoLayout)
//! into native FigCraft layers.

mod build;
mod css;
mod dom;
mod fonts;
mod layout;
#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use figcraft_doc::{ImageData, Node, NodeId, NodeKind};
use serde_json::{Value, json};

use crate::Session;
use build::build_node;
use dom::{collect_style_rules, find_body_children, parse_html};
use fonts::load_embedded_fonts;

pub fn looks_like_html(text: &str) -> bool {
    let t = text.trim();
    if !t.starts_with('<') || crate::looks_like_svg(t) {
        return false;
    }
    let lower = t.get(..512).unwrap_or(t).to_ascii_lowercase();
    const TAGS: [&str; 32] = [
        "<!doctype",
        "<html",
        "<body",
        "<div",
        "<section",
        "<article",
        "<header",
        "<footer",
        "<nav",
        "<main",
        "<aside",
        "<span",
        "<p>",
        "<p ",
        "<h1",
        "<h2",
        "<h3",
        "<h4",
        "<h5",
        "<h6",
        "<ul",
        "<ol",
        "<button",
        "<form",
        "<img",
        "<a ",
        "<figure",
        "<picture",
        "<input",
        "<label",
        "<strong",
        "<em",
    ];
    TAGS.iter().any(|tag| lower.contains(tag))
}

/// Command `edit.pasteHtml`: parses HTML/CSS and inserts native FigCraft layers.
pub fn paste_html(session: &mut Session, params: &Value) -> Result<Value, String> {
    let html = params.get("html").and_then(Value::as_str).ok_or_else(|| "missing `html` parameter".to_string())?;
    let page = session.ds().map_err(|e| e.to_string())?.doc.pages.first().copied().ok_or_else(|| "no active page".to_string())?;
    let x = params.get("x").and_then(Value::as_f64).unwrap_or(0.0);
    let y = params.get("y").and_then(Value::as_f64).unwrap_or(0.0);
    let center = params.get("center").and_then(Value::as_bool).unwrap_or(false);

    let dom = parse_html(html);
    load_embedded_fonts(&dom);
    let css_rules = collect_style_rules(&dom);

    let mut nodes: Vec<Node> = Vec::new();
    let mut pending_images: Vec<(String, Vec<u8>, u32, u32)> = Vec::new();
    let mut root_indices: Vec<usize> = Vec::new();

    // If there is a <body>, convert its children; otherwise convert top-level elements.
    let targets = find_body_children(&dom);
    let empty_inherited = HashMap::new();
    for elem in targets {
        if let Some(idx) = build_node(elem, &css_rules, &empty_inherited, &mut nodes, &mut pending_images) {
            root_indices.push(idx);
        }
    }

    if root_indices.is_empty() {
        return Err("no renderable HTML elements found".to_string());
    }

    let doc = session.doc_mut().map_err(|e| e.to_string())?;
    for (key, bytes, w, h) in pending_images {
        doc.images.insert(key, ImageData::new(Arc::new(bytes), w, h));
    }
    let mut created_ids: Vec<NodeId> = Vec::with_capacity(root_indices.len());
    let mut stack_y = y;

    // Insert top-down using doc.insert(node, parent, None)
    fn insert_tree(doc: &mut figcraft_doc::Document, nodes: &[Node], idx: usize, parent: NodeId, pos: Option<(f64, f64)>) -> Result<NodeId, String> {
        let mut node = nodes[idx].clone();
        let child_indices: Vec<usize> = node.children.iter().map(|c| c.0 as usize).collect();
        node.children.clear();
        node.id = doc.alloc_id();
        if let Some((px, py)) = pos {
            node.transform = figcraft_geom::Affine::translate((px, py));
        }
        let real_id = doc.insert(node, parent, None).map_err(|e| e.to_string())?;
        for ci in child_indices {
            insert_tree(doc, nodes, ci, real_id, None)?;
        }
        Ok(real_id)
    }

    for &idx in &root_indices {
        let w = nodes[idx].size().0.max(1.0);
        let h = nodes[idx].size().1.max(1.0);
        let px = if center { (x - w / 2.0).round() } else { x };
        let py = if center && root_indices.len() == 1 { (stack_y - h / 2.0).round() } else { stack_y };
        let real_id = insert_tree(doc, &nodes, idx, page, Some((px, py)))?;
        stack_y += h + 24.0;
        created_ids.push(real_id);
    }

    session.set_selection(created_ids.clone());

    let mut seen_fonts: BTreeSet<String> = BTreeSet::new();
    let mut missing_fonts: Vec<String> = Vec::new();
    for node in &nodes {
        if let NodeKind::Text(td) = &node.kind {
            let fam = td.style.font_family.trim();
            if !fam.is_empty() && !figcraft_text::has_family(fam) && crate::fonts::source(fam).is_some() && seen_fonts.insert(fam.to_lowercase()) {
                missing_fonts.push(fam.to_string());
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    if crate::fonts::downloads_allowed() {
        for fam in &missing_fonts {
            crate::fonts::download::queue_download(fam);
        }
    }

    let mut out = json!({
        "ids": created_ids,
    });
    if !missing_fonts.is_empty() {
        out["missingFonts"] = json!(missing_fonts);
    }
    Ok(out)
}
