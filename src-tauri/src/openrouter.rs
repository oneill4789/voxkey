//! OpenRouter API calls.
//! Docs: https://openrouter.ai/docs/guides/overview/multimodal/stt

use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;

const BASE: &str = "https://openrouter.ai/api/v1";

fn client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| e.to_string())
}

fn with_headers(req: reqwest::RequestBuilder, key: &str) -> reqwest::RequestBuilder {
    req.bearer_auth(key.trim())
        .header("HTTP-Referer", "https://github.com/oneill4789/voxkey")
        .header("X-Title", "VoxKey")
}

fn error_message(status: reqwest::StatusCode, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| body.chars().take(300).collect());
    match status.as_u16() {
        401 => format!("OpenRouter rejected the API key. {detail}"),
        402 => format!("Out of OpenRouter credits. {detail}"),
        429 => format!("Rate limited by OpenRouter. {detail}"),
        404 if detail.contains("ZDR") || detail.contains("data policy") => format!(
            "Your OpenRouter privacy settings block every provider for this model (Zero Data Retention). Either allow non-ZDR providers at openrouter.ai/settings/privacy or pick a different model in VoxKey. Details: {detail}"
        ),
        _ => format!("OpenRouter error {}: {detail}", status.as_u16()),
    }
}

pub struct Transcript {
    pub text: String,
    pub cost: Option<f64>,
}

pub async fn transcribe(
    key: &str,
    model: &str,
    wav: Vec<u8>,
    language: &str,
    prompt: &str,
) -> Result<Transcript, String> {
    if key.trim().is_empty() {
        return Err("Add your OpenRouter API key in VoxKey settings first.".into());
    }
    let data = base64::engine::general_purpose::STANDARD.encode(wav);
    let mut body = json!({
        "model": model,
        "input_audio": { "data": data, "format": "wav" },
    });
    if !language.trim().is_empty() {
        body["language"] = json!(language.trim());
    }
    if !prompt.trim().is_empty() {
        body["prompt"] = json!(prompt.trim());
    }

    let resp = with_headers(client(180)?.post(format!("{BASE}/audio/transcriptions")), key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Could not reach OpenRouter: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(error_message(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("Unexpected response: {e}"))?;
    let out = v["text"].as_str().unwrap_or_default().to_string();
    Ok(Transcript { text: out, cost: v["usage"]["cost"].as_f64() })
}

#[derive(Serialize)]
pub struct KeyInfo {
    pub label: Option<String>,
    pub usage: Option<f64>,
    pub limit: Option<f64>,
    pub limit_remaining: Option<f64>,
}

pub async fn key_info(key: &str) -> Result<KeyInfo, String> {
    let resp = with_headers(client(20)?.get(format!("{BASE}/key")), key)
        .send()
        .await
        .map_err(|e| format!("Could not reach OpenRouter: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(error_message(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let d = &v["data"];
    Ok(KeyInfo {
        label: d["label"].as_str().map(|s| s.to_string()),
        usage: d["usage"].as_f64(),
        limit: d["limit"].as_f64(),
        limit_remaining: d["limit_remaining"].as_f64(),
    })
}

#[derive(Serialize, Clone)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Raw OpenRouter pricing strings converted to numbers (USD). For
    /// token-priced models these are per token; for the rest `prompt` is the
    /// price per unit of audio (usually per second).
    pub prompt: Option<f64>,
    pub completion: Option<f64>,
}

fn num(v: &Value) -> Option<f64> {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_f64())
}

/// Speech-to-text models currently offered by OpenRouter, with pricing.
pub async fn stt_models(key: &str) -> Result<Vec<ModelInfo>, String> {
    let mut out: Vec<ModelInfo> = Vec::new();
    for url in [
        format!("{BASE}/models?output_modalities=transcription"),
        format!("{BASE}/audio/transcriptions/models"),
    ] {
        let mut req = client(20)?.get(url);
        if !key.trim().is_empty() {
            req = with_headers(req, key);
        }
        let Ok(resp) = req.send().await else { continue };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(v) = resp.json::<Value>().await else { continue };
        let list = v["data"].as_array().cloned().unwrap_or_default();
        for m in list {
            let Some(id) = m["id"].as_str() else { continue };
            if out.iter().any(|x| x.id == id) {
                continue;
            }
            out.push(ModelInfo {
                id: id.to_string(),
                name: m["name"].as_str().unwrap_or(id).to_string(),
                description: m["description"].as_str().unwrap_or_default().to_string(),
                prompt: num(&m["pricing"]["prompt"]),
                completion: num(&m["pricing"]["completion"]),
            });
        }
        if !out.is_empty() {
            break;
        }
    }
    if out.is_empty() {
        return Err("Could not load the model list from OpenRouter.".into());
    }
    Ok(out)
}
