//! Recraft image and SVG vector generation adapter (`POST /v1/images/generations`).

use std::io::Read as _;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine as _;
use serde_json::{Value, json};

use crate::config::Provider;
use crate::http::{Http, read_error, status_message};

/// Recraft models supported by `/v1/images/generations`.
pub const MODELS: &[&str] = &["recraftv4_1_vector", "recraftv4_1", "recraftv4_styles", "recraftv3", "recraftv2"];

pub const DEFAULT_MODEL: &str = "recraftv4_1_vector";

pub struct Generated {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub model: String,
    pub url: Option<String>,
}

pub fn generate(http: &Http, provider: &Provider, prompt: &str, images: &[&crate::neutral::Image], cancel: &AtomicBool) -> Result<Generated, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err(crate::openai::INTERRUPTED.to_string());
    }
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err("enter a prompt describing the image or design to generate".to_string());
    }
    let api_key = provider.api_key.trim();
    if api_key.is_empty() {
        return Err("Recraft requires an API key".to_string());
    }
    let model = if provider.model.trim().is_empty() { DEFAULT_MODEL } else { provider.model.trim() };
    let url = format!("{}/images/generations", provider.base_url.trim_end_matches('/'));
    let headers = [("authorization", format!("Bearer {api_key}"))];
    let style_id = if images.is_empty() { None } else { Some(create_style(http, provider, api_key, model, images)?) };
    let mut body = json!({
        "prompt": prompt,
        "model": model,
    });
    if let Some(id) = style_id {
        body["style_id"] = json!(id);
    }

    let mut reply = http.post(&url, &headers, &body)?;
    if reply.status >= 400 {
        return Err(read_error(reply.status, reply.body));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(crate::openai::INTERRUPTED.to_string());
    }

    let mut text = String::new();
    reply.body.read_to_string(&mut text).map_err(|e| format!("reading Recraft response failed: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("Recraft sent invalid JSON: {e}"))?;
    if let Some(err) = v.get("error").and_then(|e| e.get("message")).and_then(Value::as_str) {
        return Err(status_message(reply.status, err));
    }

    let first = v.get("data").and_then(Value::as_array).and_then(|a| a.first()).ok_or_else(|| "Recraft returned no generated images".to_string())?;

    let bytes = if let Some(b64) = first.get("b64_json").and_then(Value::as_str) {
        base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| format!("invalid base64 image from Recraft: {e}"))?
    } else if let Some(image_url) = first.get("url").and_then(Value::as_str) {
        http.get_bytes(image_url)?
    } else {
        return Err("Recraft response had neither `url` nor `b64_json`".to_string());
    };

    let url = first.get("url").and_then(Value::as_str).map(str::to_string);
    let ext = if is_svg(&bytes, model) { "svg" } else { "png" };
    Ok(Generated { bytes, ext, model: model.to_string(), url })
}

fn create_style(http: &Http, provider: &Provider, api_key: &str, model: &str, images: &[&crate::neutral::Image]) -> Result<String, String> {
    let url = format!("{}/styles", provider.base_url.trim_end_matches('/'));
    let boundary = "----figcraft-recraft-boundary";
    let base_style = if model.contains("vector") { "vector_illustration" } else { "digital_illustration" };
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"style\"\r\n\r\n{base_style}\r\n").as_bytes());
    for (i, img) in images.iter().take(5).enumerate() {
        let field = format!("file{}", i + 1);
        let ext = match img.mime.as_str() {
            "image/jpeg" => "jpg",
            "image/webp" => "webp",
            _ => "png",
        };
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"ref{i}.{ext}\"\r\nContent-Type: {}\r\n\r\n",
                img.mime
            )
            .as_bytes(),
        );
        let raw = base64::engine::general_purpose::STANDARD.decode(img.data.trim()).map_err(|e| format!("invalid attached image data: {e}"))?;
        body.extend_from_slice(&raw);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let headers = [("authorization", format!("Bearer {api_key}"))];
    let content_type = format!("multipart/form-data; boundary={boundary}");
    let mut reply = http.post_bytes(&url, &headers, &content_type, &body)?;
    if reply.status >= 400 {
        return Err(read_error(reply.status, reply.body));
    }
    let mut text = String::new();
    reply.body.read_to_string(&mut text).map_err(|e| format!("reading Recraft style response failed: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("Recraft sent invalid JSON: {e}"))?;
    v.get("id").and_then(Value::as_str).map(str::to_string).ok_or_else(|| "Recraft style response had no `id`".to_string())
}

fn is_svg(bytes: &[u8], model: &str) -> bool {
    let trimmed = bytes.iter().copied().skip_while(|b| b.is_ascii_whitespace()).take(16).collect::<Vec<u8>>();
    if trimmed.starts_with(b"<svg") || trimmed.starts_with(b"<?xml") {
        return true;
    }
    model.contains("vector")
}

#[cfg(test)]
mod tests {
    use super::is_svg;

    #[test]
    fn detects_svg_by_content_or_model() {
        assert!(is_svg(b"  <svg xmlns=\"http://www.w3.org/2000/svg\"></svg>", "recraftv4_1"));
        assert!(is_svg(b"<?xml version=\"1.0\"?><svg/>", "recraftv3"));
        assert!(is_svg(b"anything", "recraftv4_1_vector"));
        assert!(!is_svg(b"\x89PNG\r\n\x1a\n", "recraftv4_1"));
    }
}
