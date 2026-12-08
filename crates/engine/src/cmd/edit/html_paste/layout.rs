use std::collections::HashMap;

use figcraft_doc::{AutoLayout, CrossAlign, GridTrack, LayoutMode, MainAlign, Node, NodeId, Sizing};

use super::css::{parse_padding, parse_px};

pub(super) fn refine_and_attach_auto_layout(
    frame: &mut Node,
    styles: &HashMap<String, String>,
    w: f64,
    h: f64,
    children_have_exact_pos: bool,
    out: &[Node],
) {
    let is_flex_or_grid = matches!(
        styles.get("display").map(String::as_str),
        Some("flex" | "inline-flex" | "grid" | "inline-grid")
    );
    if !is_flex_or_grid && children_have_exact_pos {
        return;
    }
    let Some(mut al) = build_auto_layout(styles, !frame.children.is_empty()) else {
        return;
    };
    if !frame.children.is_empty() {
        if al.mode == LayoutMode::Grid {
            let cols = al.grid_columns.max(1) as usize;
            al.grid_rows = frame.children.len().div_ceil(cols).max(1) as u32;
        }
        infer_gap_and_alignment(&mut al, frame, styles, w, h, out);
    }
    if !children_have_exact_pos || auto_layout_matches_browser_rects(frame, &al, out, 3.0) {
        frame.layout = Some(al);
    }
}

fn infer_gap_and_alignment(
    al: &mut AutoLayout,
    frame: &Node,
    styles: &HashMap<String, String>,
    w: f64,
    h: f64,
    out: &[Node],
) {
    if al.gap == 0.0 && !styles.contains_key("gap") && frame.children.len() >= 2 {
        let c0 = &out[frame.children[0].0 as usize];
        let c1 = &out[frame.children[1].0 as usize];
        let inferred = match al.mode {
            LayoutMode::Vertical => c1.transform.translation().y - (c0.transform.translation().y + c0.size().1),
            LayoutMode::Horizontal => c1.transform.translation().x - (c0.transform.translation().x + c0.size().0),
            _ => 0.0,
        };
        if inferred > 0.5 && inferred < 200.0 {
            al.gap = inferred.round();
        }
    }
    if al.mode == LayoutMode::Horizontal && !styles.contains_key("justify-content") && frame.children.len() == 1 {
        let child = &out[frame.children[0].0 as usize];
        let cw = child.size().0;
        let cx = child.transform.translation().x;
        if cw < w - 8.0 && ((w - cw) / 2.0 - cx).abs() <= 8.0 {
            al.main_align = MainAlign::Center;
        }
    }
    if !styles.contains_key("align-items") || styles.get("align-items").is_some_and(|a| a == "baseline") {
        let all_centered = match al.mode {
            LayoutMode::Vertical => frame.children.iter().filter(|&&cid| out[cid.0 as usize].size().0 < w - 8.0).all(|&cid| {
                let c = &out[cid.0 as usize];
                ((w - c.size().0) / 2.0 - c.transform.translation().x).abs() <= 8.0
            }) && frame.children.iter().any(|&cid| out[cid.0 as usize].size().0 < w - 8.0),
            LayoutMode::Horizontal | LayoutMode::Grid => {
                frame.children.iter().filter(|&&cid| out[cid.0 as usize].size().1 < h - 8.0).all(|&cid| {
                    let c = &out[cid.0 as usize];
                    ((h - c.size().1) / 2.0 - c.transform.translation().y).abs() <= 12.0
                }) && frame.children.iter().any(|&cid| out[cid.0 as usize].size().1 < h - 8.0)
            }
        };
        if all_centered {
            al.cross_align = CrossAlign::Center;
        }
    }
}


fn build_auto_layout(styles: &HashMap<String, String>, has_children: bool) -> Option<AutoLayout> {
    let display = styles.get("display").map(String::as_str);
    let is_flex = display == Some("flex") || display == Some("inline-flex");
    let is_grid = display == Some("grid") || display == Some("inline-grid");
    if !is_flex && !is_grid && !has_children {
        return None;
    }

    let mut al = AutoLayout {
        gap: 0.0,
        cross_gap: 0.0,
        padding: [0.0; 4],
        ..AutoLayout::default()
    };
    if is_grid {
        al.mode = LayoutMode::Grid;
        if let Some(cols) = styles.get("grid-template-columns") {
            let tracks: Vec<GridTrack> = cols
                .split_whitespace()
                .map(|tok| {
                    if let Some(px) = parse_px(tok) {
                        GridTrack { sizing: Sizing::Fixed, value: px }
                    } else {
                        GridTrack::default()
                    }
                })
                .collect();
            if !tracks.is_empty() {
                al.grid_columns = tracks.len() as u32;
                al.column_tracks = tracks;
            }
        }
    } else if is_flex {
        al.mode = match styles.get("flex-direction").map(String::as_str) {
            Some("column") | Some("column-reverse") => LayoutMode::Vertical,
            _ => LayoutMode::Horizontal,
        };
        al.wrap = styles.get("flex-wrap").is_some_and(|w| w == "wrap");
    } else {
        al.mode = LayoutMode::Vertical;
    }

    if let Some(gap) = styles.get("gap").and_then(|v| parse_px(v)) {
        al.gap = gap;
        al.cross_gap = gap;
    }
    if let Some(rg) = styles.get("row-gap").and_then(|v| parse_px(v)) {
        if al.mode == LayoutMode::Vertical {
            al.gap = rg;
        } else {
            al.cross_gap = rg;
        }
    }
    if let Some(cg) = styles.get("column-gap").and_then(|v| parse_px(v)) {
        if al.mode == LayoutMode::Horizontal {
            al.gap = cg;
        } else {
            al.cross_gap = cg;
        }
    }

    if let Some(p) = styles.get("padding") {
        al.padding = parse_padding(p);
    }
    if let Some(pt) = styles.get("padding-top").and_then(|v| parse_px(v)) {
        al.padding[0] = pt;
    }
    if let Some(pr) = styles.get("padding-right").and_then(|v| parse_px(v)) {
        al.padding[1] = pr;
    }
    if let Some(pb) = styles.get("padding-bottom").and_then(|v| parse_px(v)) {
        al.padding[2] = pb;
    }
    if let Some(pl) = styles.get("padding-left").and_then(|v| parse_px(v)) {
        al.padding[3] = pl;
    }

    al.main_align = match styles.get("justify-content").map(String::as_str) {
        Some("center") => MainAlign::Center,
        Some("flex-end") | Some("end") => MainAlign::Max,
        Some("space-between") => MainAlign::SpaceBetween,
        Some("space-around") => MainAlign::SpaceAround,
        Some("space-evenly") => MainAlign::SpaceEvenly,
        _ => MainAlign::Min,
    };
    al.cross_align = match styles.get("align-items").map(String::as_str) {
        Some("center") => CrossAlign::Center,
        Some("flex-end") | Some("end") => CrossAlign::Max,
        Some("baseline") => CrossAlign::Baseline,
        _ => CrossAlign::Min,
    };

    Some(al)
}

/// Dry-runs FigCraft's layout engine on `frame` + its direct children with `al` attached and
/// returns `true` only when every direct child lands within `tolerance_px` of its browser-computed
/// `(x, y, w, h)` and the parent frame itself does not change size.
fn auto_layout_matches_browser_rects(
    frame: &Node,
    al: &AutoLayout,
    all_nodes: &[Node],
    tolerance_px: f64,
) -> bool {
    if frame.children.is_empty() {
        return true;
    }
    let mut probe = figcraft_doc::Document::new("probe");
    let Some(&page_id) = probe.pages.first() else {
        return false;
    };

    let mut parent = frame.clone();
    parent.id = probe.alloc_id();
    parent.children.clear();
    parent.transform = figcraft_geom::Affine::IDENTITY;
    parent.layout = Some(al.clone());
    let (orig_pw, orig_ph) = parent.size();
    let Ok(parent_id) = probe.insert(parent, page_id, None) else {
        return false;
    };

    let mut expected: Vec<(NodeId, f64, f64, f64, f64)> = Vec::with_capacity(frame.children.len());
    for &cid in &frame.children {
        let mut child = all_nodes[cid.0 as usize].clone();
        let tr = child.transform.translation();
        let (cw, ch) = child.size();
        child.id = probe.alloc_id();
        child.children.clear();
        child.layout = None;
        let Ok(real_cid) = probe.insert(child, parent_id, None) else {
            return false;
        };
        expected.push((real_cid, tr.x, tr.y, cw, ch));
    }

    figcraft_layout::layout_frame(&mut probe, parent_id, &crate::measure::TextMeasure);

    let Some(laid_parent) = probe.node(parent_id) else {
        return false;
    };
    let (new_pw, new_ph) = laid_parent.size();
    if (new_pw - orig_pw).abs() > tolerance_px || (new_ph - orig_ph).abs() > tolerance_px {
        return false;
    }

    for (cid, ex, ey, ew, eh) in expected {
        let Some(n) = probe.node(cid) else {
            return false;
        };
        let tr = n.transform.translation();
        let (nw, nh) = n.size();
        if (tr.x - ex).abs() > tolerance_px
            || (tr.y - ey).abs() > tolerance_px
            || (nw - ew).abs() > tolerance_px
            || (nh - eh).abs() > tolerance_px
        {
            return false;
        }
    }
    true
}
