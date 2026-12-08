use std::collections::HashMap;

use figcraft_color::{Color, ColorStop, Gradient, GradientKind, Paint};
use figcraft_doc::{Effect, EffectKind, Node, Shadow, StrokeAlign};

pub(super) fn parse_px(v: &str) -> Option<f64> {
    let s = v.trim();
    if let Some(n) = s.strip_suffix("px") {
        n.trim().parse::<f64>().ok()
    } else if let Some(n) = s.strip_suffix("rem") {
        n.trim().parse::<f64>().ok().map(|r| r * 16.0)
    } else if let Some(n) = s.strip_suffix("em") {
        n.trim().parse::<f64>().ok().map(|r| r * 16.0)
    } else {
        s.parse::<f64>().ok()
    }
}

pub(super) fn parse_padding(v: &str) -> [f64; 4] {
    let nums: Vec<f64> = v.split_whitespace().filter_map(parse_px).collect();
    match nums.as_slice() {
        [a] => [*a, *a, *a, *a],
        [a, b] => [*a, *b, *a, *b],
        [a, b, c] => [*a, *b, *c, *b],
        [a, b, c, d, ..] => [*a, *b, *c, *d],
        _ => [0.0; 4],
    }
}

pub(super) fn parse_border(v: &str) -> (Option<f64>, Option<Color>) {
    let lower = v.to_ascii_lowercase();
    if lower.contains(" none") || lower.starts_with("none") {
        return (Some(0.0), None);
    }
    let mut width = None;
    let mut color = None;
    // Handle `rgb(...)` / `rgba(...)` which contain spaces inside parentheses
    if let Some(rgb_start) = lower.find("rgb") {
        color = parse_css_color(&v[rgb_start..]);
        let before = &v[..rgb_start];
        for part in before.split_whitespace() {
            if width.is_none()
                && let Some(w) = parse_px(part)
            {
                width = Some(w);
            }
        }
        return (width, color);
    }
    for part in v.split_whitespace() {
        if width.is_none()
            && let Some(w) = parse_px(part)
        {
            width = Some(w);
            continue;
        }
        if color.is_none()
            && let Some(c) = parse_css_color(part)
        {
            color = Some(c);
        }
    }
    (width, color)
}

pub(super) fn parse_css_color(v: &str) -> Option<Color> {
    let s = v.trim();
    if let Some(hex) = s.strip_prefix('#') {
        return Color::from_hex(hex);
    }
    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("rgba(").and_then(|x| x.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 4
            && let (Ok(r), Ok(g), Ok(b), Ok(a)) = (
                parts[0].trim().parse::<u8>(),
                parts[1].trim().parse::<u8>(),
                parts[2].trim().parse::<u8>(),
                parts[3].trim().parse::<f32>(),
            )
        {
            return Some(Color::new(
                r as f32 / 255.0,
                g as f32 / 255.0,
                b as f32 / 255.0,
                a.clamp(0.0, 1.0),
            ));
        }
    }
    if let Some(inner) = lower.strip_prefix("rgb(").and_then(|x| x.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 3
            && let (Ok(r), Ok(g), Ok(b)) = (
                parts[0].trim().parse::<u8>(),
                parts[1].trim().parse::<u8>(),
                parts[2].trim().parse::<u8>(),
            )
        {
            return Some(Color::from_rgba8(r, g, b, 255));
        }
    }
    match lower.as_str() {
        "white" => Some(Color::WHITE),
        "black" => Some(Color::BLACK),
        "red" => Some(Color::from_rgba8(255, 0, 0, 255)),
        "blue" => Some(Color::from_rgba8(0, 0, 255, 255)),
        "green" => Some(Color::from_rgba8(0, 128, 0, 255)),
        "gray" | "grey" => Some(Color::from_rgba8(128, 128, 128, 255)),
        "transparent" => Some(Color::new(0.0, 0.0, 0.0, 0.0)),
        _ => None,
    }
}

pub(super) fn apply_text_transform(text: &str, transform: Option<&str>) -> String {
    match transform.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("uppercase") => text.to_uppercase(),
        Some("lowercase") => text.to_lowercase(),
        Some("capitalize") => text
            .split_whitespace()
            .map(|w| {
                let mut chars = w.chars();
                match chars.next() {
                    Some(c) => format!("{}{}", c.to_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => text.to_string(),
    }
}

fn parse_radius_value(v: &str, max_r: f64) -> Option<f64> {
    let first = v.split_whitespace().next()?.trim();
    if let Some(pct) = first.strip_suffix('%') {
        let p = pct.trim().parse::<f64>().ok()?;
        return Some((max_r * 2.0 * (p / 100.0)).clamp(0.0, max_r));
    }
    parse_px(first).map(|px| px.clamp(0.0, max_r))
}

pub(super) fn parse_corner_radii(styles: &HashMap<String, String>, w: f64, h: f64) -> [f64; 4] {
    let max_r = (w.min(h) / 2.0).max(0.0);
    let mut radii = [0.0; 4];
    if let Some(shorthand) = styles.get("border-radius") {
        let vals: Vec<f64> = shorthand
            .split_whitespace()
            .filter_map(|tok| parse_radius_value(tok, max_r))
            .collect();
        radii = match vals.as_slice() {
            [a] => [*a; 4],
            [a, b] => [*a, *b, *a, *b],
            [a, b, c] => [*a, *b, *c, *b],
            [a, b, c, d, ..] => [*a, *b, *c, *d],
            _ => [0.0; 4],
        };
    }
    let keys = [
        "border-top-left-radius",
        "border-top-right-radius",
        "border-bottom-right-radius",
        "border-bottom-left-radius",
    ];
    for (i, k) in keys.iter().enumerate() {
        if let Some(v) = styles.get(*k).and_then(|s| parse_radius_value(s, max_r)) {
            radii[i] = v;
        }
    }
    radii
}

pub(super) fn apply_borders(node: &mut Node, styles: &HashMap<String, String>) {
    if let Some(border) = styles.get("border") {
        let (bw, bc) = parse_border(border);
        if let Some(c) = bc
            && bw.unwrap_or(0.0) > 0.0
        {
            node.strokes.push(Paint::solid(c));
            node.stroke.weight = bw.unwrap_or(1.0);
            node.stroke.align = StrokeAlign::Inside;
            return;
        }
    }

    let side_keys = ["border-top", "border-right", "border-bottom", "border-left"];
    let mut weights = [0.0_f64; 4];
    let mut chosen_color: Option<Color> = None;
    let mut any = false;
    for (i, k) in side_keys.iter().enumerate() {
        if let Some(val) = styles.get(*k) {
            let (bw, bc) = parse_border(val);
            let w = bw.unwrap_or(0.0);
            if w > 0.0 && let Some(c) = bc {
                weights[i] = w;
                if chosen_color.is_none() {
                    chosen_color = Some(c);
                }
                any = true;
            }
        }
    }
    if any && let Some(c) = chosen_color {
        node.strokes.push(Paint::solid(c));
        node.stroke.align = StrokeAlign::Inside;
        let max_w = weights.iter().copied().fold(0.0_f64, f64::max);
        node.stroke.weight = max_w;
        if weights.iter().any(|&w| (w - max_w).abs() > 0.01) {
            node.stroke.sides = Some(weights);
        }
    }
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (i, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            ',' if depth == 0 => {
                parts.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    if start <= s.len() {
        let tail = s[start..].trim();
        if !tail.is_empty() {
            parts.push(tail);
        }
    }
    parts
}

pub(super) fn parse_linear_gradient(bg: &str, w: f64, h: f64) -> Option<Gradient> {
    let lower = bg.to_ascii_lowercase();
    let start_idx = lower.find("linear-gradient(")?;
    let rest = &bg[start_idx + "linear-gradient(".len()..];
    let mut depth = 1i32;
    let mut end_idx = None;
    for (i, ch) in rest.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end_idx = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let inner = &rest[..end_idx?];
    let parts = split_top_level_commas(inner);
    if parts.len() < 2 {
        return None;
    }

    let mut angle_deg: f64 = 180.0; // CSS default: top to bottom
    let mut stop_start = 0usize;
    let first_lower = parts[0].to_ascii_lowercase();
    if let Some(deg_str) = first_lower.strip_suffix("deg") {
        if let Ok(d) = deg_str.trim().parse::<f64>() {
            angle_deg = d;
            stop_start = 1;
        }
    } else if first_lower.starts_with("to ") {
        angle_deg = match first_lower.as_str() {
            "to top" => 0.0,
            "to top right" | "to right top" => 45.0,
            "to right" => 90.0,
            "to bottom right" | "to right bottom" => 135.0,
            "to bottom" => 180.0,
            "to bottom left" | "to left bottom" => 225.0,
            "to left" => 270.0,
            "to top left" | "to left top" => 315.0,
            _ => 180.0,
        };
        stop_start = 1;
    }

    let raw_stops = &parts[stop_start..];
    if raw_stops.len() < 2 {
        return None;
    }

    let mut stops: Vec<(Color, Option<f64>)> = Vec::new();
    for s in raw_stops {
        // Extract color (either rgb(...)/rgba(...) or a single token) and optional trailing %
        let trimmed = s.trim();
        let (color_part, pos_part) = if let Some(rp) = trimmed.rfind(')') {
            (&trimmed[..=rp], trimmed[rp + 1..].trim())
        } else {
            let mut it = trimmed.split_whitespace();
            let c = it.next().unwrap_or("");
            let p = it.next().unwrap_or("");
            (c, p)
        };
        let Some(color) = parse_css_color(color_part) else {
            continue;
        };
        let pos = pos_part
            .strip_suffix('%')
            .and_then(|p| p.trim().parse::<f64>().ok())
            .map(|p| (p / 100.0).clamp(0.0, 1.0));
        stops.push((color, pos));
    }
    if stops.len() < 2 {
        return None;
    }
    let last_idx = (stops.len() - 1) as f64;
    let color_stops: Vec<ColorStop> = stops
        .into_iter()
        .enumerate()
        .map(|(i, (color, pos))| ColorStop {
            position: pos.unwrap_or(i as f64 / last_idx) as f32,
            color,
        })
        .collect();

    // CSS angle: 0deg = up (0, -1), 90deg = right (1, 0), 180deg = down (0, 1)
    let rad = angle_deg.to_radians();
    let dx = rad.sin();
    let dy = -rad.cos();
    let from = (0.5 - dx * 0.5, 0.5 - dy * 0.5);
    let to = (0.5 + dx * 0.5, 0.5 + dy * 0.5);
    let mut grad = Gradient {
        kind: GradientKind::Linear,
        stops: color_stops,
        from,
        to,
        width: (0.0, 0.0),
    };
    grad.square_linear_width(w, h);
    Some(grad)
}

pub(super) fn apply_box_shadows(node: &mut Node, styles: &HashMap<String, String>) {
    let Some(raw) = styles.get("box-shadow") else {
        return;
    };
    if raw.trim().eq_ignore_ascii_case("none") {
        return;
    }
    for part in split_top_level_commas(raw) {
        let mut inset = false;
        let mut color: Option<Color> = None;
        let mut rest = part.trim().to_string();

        // Extract rgb(...) / rgba(...) first since it contains spaces
        let lower = rest.to_ascii_lowercase();
        if let Some(rgb_start) = lower.find("rgb")
            && let Some(rp) = rest[rgb_start..].find(')')
        {
            let slice = &rest[rgb_start..=rgb_start + rp];
            color = parse_css_color(slice);
            rest = format!("{} {}", &rest[..rgb_start], &rest[rgb_start + rp + 1..]);
        }

        let mut lengths: Vec<f64> = Vec::new();
        for tok in rest.split_whitespace() {
            if tok.eq_ignore_ascii_case("inset") {
                inset = true;
            } else if let Some(px) = parse_px(tok) {
                lengths.push(px);
            } else if color.is_none()
                && let Some(c) = parse_css_color(tok)
            {
                color = Some(c);
            }
        }

        if lengths.len() >= 2 {
            let shadow = Shadow {
                color: color.unwrap_or_else(|| Color::new(0.0, 0.0, 0.0, 0.2)),
                offset: (lengths[0], lengths[1]),
                radius: lengths.get(2).copied().unwrap_or(0.0).max(0.0),
                spread: lengths.get(3).copied().unwrap_or(0.0),
                ..Shadow::default()
            };
            let kind = if inset {
                EffectKind::InnerShadow(shadow)
            } else {
                EffectKind::DropShadow(shadow)
            };
            node.effects.push(Effect { kind, visible: true });
        }
    }
}

