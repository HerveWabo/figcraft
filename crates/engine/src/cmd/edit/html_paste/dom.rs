use std::collections::HashMap;

#[derive(Debug, Clone)]
pub(super) enum DomNode {
    Element {
        tag: String,
        attrs: HashMap<String, String>,
        children: Vec<DomNode>,
        raw_outer: Option<String>,
    },
    Text(String),
}

pub(super) fn find_body_children(nodes: &[DomNode]) -> Vec<&DomNode> {
    for n in nodes {
        if let DomNode::Element { tag, children, .. } = n {
            if tag == "body" {
                return children.iter().collect();
            }
            if tag == "html" {
                let inner = find_body_children(children);
                if !inner.is_empty() {
                    return inner;
                }
            }
        }
    }
    nodes.iter().collect()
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
            if input[*pos..].to_ascii_lowercase().starts_with("<!doctype") {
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
                    out.push(DomNode::Element {
                        tag,
                        attrs,
                        children: Vec::new(),
                        raw_outer: Some(raw),
                    });
                    continue;
                }

                let children = if self_closing || (is_void_tag(&tag) && !(tag == "input" && input[*pos..].to_ascii_lowercase().contains("</input>"))) {
                    Vec::new()
                } else {
                    parse_nodes(input, pos, Some(tag.as_str()))
                };
                out.push(DomNode::Element {
                    tag,
                    attrs,
                    children,
                    raw_outer: None,
                });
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
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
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
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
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

fn parse_css_decls(decls: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for item in decls.split(';') {
        let Some((k, v)) = item.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().to_string();
        if !key.is_empty() && !val.is_empty() {
            map.insert(key, val);
        }
    }
    map
}

pub(super) fn resolve_styles(
    tag: &str,
    attrs: &HashMap<String, String>,
    rules: &HashMap<String, HashMap<String, String>>,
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
    merged
}

