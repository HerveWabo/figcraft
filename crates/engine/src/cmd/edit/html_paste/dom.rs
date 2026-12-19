use std::collections::HashMap;

#[derive(Debug, Clone)]
pub(super) enum DomNode {
    Element { tag: String, attrs: HashMap<String, String>, children: Vec<DomNode>, raw_outer: Option<String> },
    Text(String),
}

/// Flatten document wrappers while retaining their inherited CSS.
pub(super) fn document_content<'a>(
    mut nodes: &'a [DomNode],
    rules: &HashMap<String, HashMap<String, String>>,
) -> (&'a [DomNode], HashMap<String, String>) {
    let mut styles = rules.get(":root").cloned().unwrap_or_default();
    styles.retain(|k, _| k.starts_with("--"));
    for wrapper in ["html", "body"] {
        if let Some(DomNode::Element { attrs, children, .. }) = nodes.iter().find(|n| matches!(n, DomNode::Element {tag,..} if tag == wrapper)) {
            styles.extend(resolve_styles(wrapper, attrs, rules, &styles));
            nodes = children;
        }
    }
    (nodes, styles)
}

pub(super) fn parse_html(input: &str) -> Vec<DomNode> {
    let mut pos = 0;
    parse_nodes(input, &mut pos, None)
}

fn parse_nodes(input: &str, pos: &mut usize, stop_tag: Option<&str>) -> Vec<DomNode> {
    let mut out = Vec::new();
    let bytes = input.as_bytes();
    while *pos < bytes.len() {
        if bytes[*pos] == b'<' {
            // Comment
            if input[*pos..].starts_with("<!--") {
                if let Some(end) = input[*pos + 4..].find("-->") {
                    *pos += 4 + end + 3;
                } else {
                    *pos = bytes.len();
                }
                continue;
            }
            // Doctype
            if input[*pos..].get(..9).is_some_and(|s| s.eq_ignore_ascii_case("<!doctype")) {
                if let Some(end) = input[*pos..].find('>') {
                    *pos += end + 1;
                } else {
                    *pos = bytes.len();
                }
                continue;
            }
            // Closing tag
            if input[*pos..].starts_with("</") {
                if let Some(end) = input[*pos..].find('>') {
                    let close_name = input[*pos + 2..*pos + end].trim().to_ascii_lowercase();
                    *pos += end + 1;
                    if stop_tag == Some(close_name.as_str()) {
                        return out;
                    }
                } else {
                    *pos = bytes.len();
                }
                continue;
            }
            // Opening tag
            if let Some(gt) = find_tag_end(input, *pos + 1) {
                let raw_tag = &input[*pos + 1..gt];
                let self_closing = raw_tag.trim_end().ends_with('/');
                let clean = raw_tag.trim_end_matches('/').trim();
                let start_tag_pos = *pos;
                let (tag, attrs) = parse_tag_and_attrs(clean);
                *pos = gt + 1;

                if matches!(tag.as_str(), "script" | "noscript" | "meta" | "link") {
                    if !self_closing && !is_void_tag(&tag) {
                        skip_until_close(input, pos, &tag);
                    }
                    continue;
                }

                if tag == "svg" {
                    if !self_closing {
                        skip_until_close(input, pos, "svg");
                    }
                    let raw = input[start_tag_pos..*pos].to_string();
                    out.push(DomNode::Element { tag, attrs, children: Vec::new(), raw_outer: Some(raw) });
                    continue;
                }

                let children = if self_closing || (is_void_tag(&tag) && !(tag == "input" && input[*pos..].to_ascii_lowercase().contains("</input>")))
                {
                    Vec::new()
                } else {
                    parse_nodes(input, pos, Some(tag.as_str()))
                };
                out.push(DomNode::Element { tag, attrs, children, raw_outer: None });
            } else {
                *pos = bytes.len();
            }
        } else {
            let next_lt = input[*pos..].find('<').map_or(bytes.len(), |i| *pos + i);
            let text = decode_entities(&input[*pos..next_lt]);
            *pos = next_lt;
            if !text.trim().is_empty() {
                out.push(DomNode::Text(text.trim().to_string()));
            }
        }
    }
    out
}

fn find_tag_end(input: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn skip_until_close(input: &str, pos: &mut usize, tag: &str) {
    let needle = format!("</{tag}");
    let lower = input[*pos..].to_ascii_lowercase();
    if let Some(idx) = lower.find(&needle) {
        *pos += idx;
        if let Some(gt) = input[*pos..].find('>') {
            *pos += gt + 1;
        } else {
            *pos = input.len();
        }
    } else {
        *pos = input.len();
    }
}

fn is_void_tag(tag: &str) -> bool {
    matches!(tag, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr")
}

fn parse_tag_and_attrs(raw: &str) -> (String, HashMap<String, String>) {
    let mut attrs = HashMap::new();
    let mut parts = raw.splitn(2, char::is_whitespace);
    let tag = parts.next().unwrap_or("").to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim();
    let mut i = 0;
    let bytes = rest.as_bytes();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len() && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name = rest[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut val = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                val = rest[v_start..i].to_string();
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                val = rest[v_start..i].to_string();
            }
        }
        if !name.is_empty() {
            attrs.insert(name, decode_entities(&val));
        }
    }
    (tag, attrs)
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ")
}

pub(super) fn collect_style_rules(nodes: &[DomNode]) -> HashMap<String, HashMap<String, String>> {
    let mut rules = HashMap::new();
    for n in nodes {
        if let DomNode::Element { tag, children, .. } = n {
            if tag == "style" {
                for c in children {
                    if let DomNode::Text(css) = c {
                        parse_css_stylesheet(css, &mut rules);
                    }
                }
            } else {
                let sub = collect_style_rules(children);
                rules.extend(sub);
            }
        }
    }
    rules
}

fn parse_css_stylesheet(css: &str, out: &mut HashMap<String, HashMap<String, String>>) {
    for block in css.split('}') {
        let Some((sel_part, decl_part)) = block.split_once('{') else {
            continue;
        };
        let decls = parse_css_decls(decl_part);
        for sel in sel_part.split(',') {
            let key = sel.trim().to_string();
            if !key.is_empty() {
                out.entry(key).or_default().extend(decls.clone());
            }
        }
    }
}

/// Expand in declaration order so later longhands can override the shorthand.
fn expand_font(mut rest: &str, map: &mut HashMap<String, String>) {
    let (mut style, mut weight, mut leading) = ("normal", "normal", "normal");
    loop {
        let (word, tail) = rest.split_at(rest.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(rest.len()));
        rest = tail.trim_start();
        match word.to_ascii_lowercase().as_str() {
            "normal" | "small-caps" => continue,
            "italic" | "oblique" => style = word,
            "bold" | "bolder" | "lighter" => weight = word,
            _ if word.parse::<u16>().is_ok_and(|w| (1..=1000).contains(&w)) => weight = word,
            _ if super::css::parse_px(word).is_some() => {
                if let Some(after) = rest.strip_prefix('/') {
                    let Some((height, family)) = after.trim_start().split_once(char::is_whitespace) else { return };
                    leading = height;
                    rest = family.trim_start();
                }
                if !rest.is_empty() {
                    for (key, value) in
                        [("font-size", word), ("font-style", style), ("font-weight", weight), ("line-height", leading), ("font-family", rest)]
                    {
                        map.insert(key.into(), value.into());
                    }
                }
                return;
            }
            _ => return,
        }
    }
}

fn parse_css_decls(decls: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for item in super::css::split_css(decls, ';') {
        let Some((k, v)) = item.split_once(':') else {
            continue;
        };
        let key = k.trim();
        let key = if key.starts_with("--") { key.to_owned() } else { key.to_ascii_lowercase() };
        let val = v.trim().to_string();
        if key == "font" {
            expand_font(&val, &mut map);
        } else if !key.is_empty() && !val.is_empty() {
            map.insert(key, val);
        }
    }
    map
}

pub(super) fn resolve_styles(
    tag: &str,
    attrs: &HashMap<String, String>,
    rules: &HashMap<String, HashMap<String, String>>,
    inherited: &HashMap<String, String>,
) -> HashMap<String, String> {
    let mut merged = HashMap::new();
    if let Some(r) = rules.get(tag) {
        merged.extend(r.clone());
    }
    if let Some(classes) = attrs.get("class") {
        for cls in classes.split_whitespace() {
            let key = format!(".{cls}");
            if let Some(r) = rules.get(&key) {
                merged.extend(r.clone());
            }
        }
    }
    if let Some(id) = attrs.get("id") {
        let key = format!("#{id}");
        if let Some(r) = rules.get(&key) {
            merged.extend(r.clone());
        }
    }
    if let Some(inline) = attrs.get("style") {
        merged.extend(parse_css_decls(inline));
    }
    // Resolve against the winning declarations, independent of their order.
    let mut vars = inherited.iter().filter(|(k, _)| k.starts_with("--")).map(|(k, v)| (k.as_str(), v.as_str())).collect::<HashMap<_, _>>();
    vars.extend(merged.iter().filter(|(k, _)| k.starts_with("--")).map(|(k, v)| (k.as_str(), v.as_str())));
    let updates: Vec<_> = merged
        .iter()
        .filter(|(k, v)| v.starts_with("var(") || (*k == "font-family" && v.contains("var(")))
        .map(|(k, v)| {
            let mut budget = 32;
            let value = if k == "font-family" {
                super::css::split_css(v, ',')
                    .map(|part| resolve_var(part, &vars, &mut budget))
                    .collect::<Option<Vec<_>>>()
                    .map(|parts| parts.join(", "))
            } else {
                resolve_var(v, &vars, &mut budget).map(str::to_owned)
            };
            (k.clone(), value)
        })
        .collect();
    for (key, value) in updates {
        if let Some(value) = value {
            merged.insert(key, value);
        } else {
            merged.remove(&key);
        }
    }
    merged
}

/// Resolve whole-value references without expanding arbitrary CSS expressions.
fn resolve_var<'a>(value: &'a str, vars: &HashMap<&str, &'a str>, budget: &mut usize) -> Option<&'a str> {
    let Some(inner) = value.strip_prefix("var(").and_then(|v| v.strip_suffix(')')) else { return Some(value) };
    *budget = budget.checked_sub(1)?;
    let (name, fallback) = inner.split_once(',').map_or((inner, None), |(n, f)| (n, Some(f.trim())));
    vars.get(name.trim()).and_then(|v| resolve_var(v, vars, budget)).or_else(|| fallback.and_then(|v| resolve_var(v, vars, budget)))
}
