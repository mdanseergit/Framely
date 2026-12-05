use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: &'static str, // "openai_compatible" | "anthropic" | "gemini"
    pub default_base_url: &'static str,
    pub default_model: &'static str,
    pub requires_key: bool,
}

pub fn builtin_provider_presets() -> Vec<ProviderPreset> {
    vec![
        ProviderPreset {
            id: "openrouter",
            label: "OpenRouter",
            kind: "openai_compatible",
            default_base_url: "https://openrouter.ai/api/v1",
            default_model: "openrouter/free",
            requires_key: true,
        },
        ProviderPreset {
            id: "openai",
            label: "OpenAI",
            kind: "openai_compatible",
            default_base_url: "https://api.openai.com/v1",
            default_model: "gpt-4o-mini",
            requires_key: true,
        },
        ProviderPreset {
            id: "anthropic",
            label: "Anthropic Claude",
            kind: "anthropic",
            default_base_url: "https://api.anthropic.com/v1",
            default_model: "claude-3-5-sonnet-latest",
            requires_key: true,
        },
        ProviderPreset {
            id: "gemini",
            label: "Google Gemini",
            kind: "gemini",
            default_base_url: "https://generativelanguage.googleapis.com/v1beta",
            default_model: "gemini-3.1-flash-lite",
            requires_key: true,
        },
        ProviderPreset {
            id: "groq",
            label: "Groq",
            kind: "openai_compatible",
            default_base_url: "https://api.groq.com/openai/v1",
            default_model: "llama-3.3-70b-versatile",
            requires_key: true,
        },
        ProviderPreset {
            id: "deepseek",
            label: "DeepSeek",
            kind: "openai_compatible",
            default_base_url: "https://api.deepseek.com/v1",
            default_model: "deepseek-chat",
            requires_key: true,
        },
        ProviderPreset {
            id: "mistral",
            label: "Mistral AI",
            kind: "openai_compatible",
            default_base_url: "https://api.mistral.ai/v1",
            default_model: "mistral-small-latest",
            requires_key: true,
        },
        ProviderPreset {
            id: "together",
            label: "Together AI",
            kind: "openai_compatible",
            default_base_url: "https://api.together.xyz/v1",
            default_model: "meta-llama/Llama-3.3-70B-Instruct-Turbo",
            requires_key: true,
        },
        ProviderPreset {
            id: "xai",
            label: "xAI Grok",
            kind: "openai_compatible",
            default_base_url: "https://api.x.ai/v1",
            default_model: "grok-2-latest",
            requires_key: true,
        },
        ProviderPreset {
            id: "ollama",
            label: "Ollama (Local)",
            kind: "openai_compatible",
            default_base_url: "http://127.0.0.1:11434/v1",
            default_model: "llama3.2",
            requires_key: false,
        },
        ProviderPreset {
            id: "lmstudio",
            label: "LM Studio / vLLM / llama.cpp",
            kind: "openai_compatible",
            default_base_url: "http://127.0.0.1:1234/v1",
            default_model: "local-model",
            requires_key: false,
        },
        ProviderPreset {
            id: "custom",
            label: "Custom OpenAI-Compatible",
            kind: "openai_compatible",
            default_base_url: "",
            default_model: "",
            requires_key: true,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub kind: String, // "openai_compatible" | "anthropic" | "gemini"
    pub label: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
    #[serde(default)]
    pub custom_headers: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCapabilities {
    pub id: String,
    pub label: String,
    pub supports_vision: bool,
    pub supports_json: bool,
    pub context_window: usize,
    pub tier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub model: String,
    pub capabilities: ModelCapabilities,
    pub error: Option<String>,
}

/// Mask any sensitive tokens/keys so secrets NEVER appear in logs, responses, or error messages.
pub fn redact_secrets(raw: &str, secrets: &[&str]) -> String {
    let mut out = raw.to_string();
    for &sec in secrets {
        let trimmed = sec.trim();
        if trimmed.len() >= 6 {
            out = out.replace(trimmed, "***REDACTED***");
        }
    }
    // Scrub query param `?key=...`
    if let Some(idx) = out.find("?key=") {
        let rest = &out[idx + 5..];
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '&' || c == '"')
            .unwrap_or(rest.len());
        let tok = &rest[..end];
        if tok.len() >= 6 {
            out = out.replace(tok, "***REDACTED***");
        }
    }
    out
}

pub fn infer_model_capabilities(model_id: &str) -> ModelCapabilities {
    let lower = model_id.to_lowercase();
    let supports_vision = lower.contains("4o")
        || lower.contains("gemini")
        || lower.contains("claude-3")
        || lower.contains("claude-4")
        || lower.contains("vision")
        || lower.contains("vl")
        || lower.contains("pixtral")
        || lower.contains("grok-2-vision");
    let context_window = if lower.contains("gemini") {
        1_000_000
    } else if lower.contains("claude") || lower.contains("gpt-4o") || lower.contains("128k") {
        128_000
    } else {
        32_000
    };
    let tier = if lower.contains("free")
        || lower.contains("ollama")
        || lower.contains("flash-lite")
        || lower.contains("mini")
        || lower.contains("haiku")
        || lower.contains("small")
    {
        "fast_or_free"
    } else {
        "flagship"
    };
    ModelCapabilities {
        id: model_id.to_string(),
        label: model_id.to_string(),
        supports_vision,
        supports_json: true,
        context_window,
        tier: tier.to_string(),
    }
}

pub fn prompt_cache_key(provider_id: &str, model: &str, system: &str, user: &str) -> String {
    let mut h = Sha256::new();
    h.update(provider_id.as_bytes());
    h.update(b"|");
    h.update(model.as_bytes());
    h.update(b"|");
    h.update(system.as_bytes());
    h.update(b"|");
    h.update(user.as_bytes());
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

pub async fn fetch_provider_models(cfg: &ProviderConfig) -> Result<Vec<ModelCapabilities>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()?;
    let base = cfg.base_url.trim_end_matches('/');

    match cfg.kind.as_str() {
        "gemini" => {
            let url = format!("{}/models?key={}", base, cfg.api_key.trim());
            let resp =
                client.get(&url).send().await.map_err(|e| {
                    anyhow::anyhow!(redact_secrets(&e.to_string(), &[&cfg.api_key]))
                })?;
            if !resp.status().is_success() {
                let txt = resp.text().await.unwrap_or_default();
                bail!(
                    "Gemini models HTTP error: {}",
                    redact_secrets(&txt, &[&cfg.api_key])
                );
            }
            let val: Value = resp.json().await?;
            let list = val["models"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|m| {
                    m["name"]
                        .as_str()
                        .map(|n| n.strip_prefix("models/").unwrap_or(n).to_string())
                })
                .take(80)
                .map(|id| infer_model_capabilities(&id))
                .collect();
            Ok(list)
        }
        "anthropic" => {
            let url = format!("{}/models", base);
            let resp = client
                .get(&url)
                .header("x-api-key", cfg.api_key.trim())
                .header("anthropic-version", "2023-06-01")
                .send()
                .await
                .map_err(|e| anyhow::anyhow!(redact_secrets(&e.to_string(), &[&cfg.api_key])))?;
            if !resp.status().is_success() {
                let txt = resp.text().await.unwrap_or_default();
                bail!(
                    "Anthropic models error: {}",
                    redact_secrets(&txt, &[&cfg.api_key])
                );
            }
            let val: Value = resp.json().await?;
            let list = val["data"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|m| m["id"].as_str().map(infer_model_capabilities))
                .collect();
            Ok(list)
        }
        _ => {
            // OpenAI-compatible `/models`
            let url = if base.ends_with("/v1") || base.contains("/api/v1") {
                format!("{}/models", base)
            } else {
                format!("{}/v1/models", base)
            };
            let mut req = client.get(&url);
            if !cfg.api_key.trim().is_empty() {
                req = req.header("Authorization", format!("Bearer {}", cfg.api_key.trim()));
            }
            for (k, v) in &cfg.custom_headers {
                req = req.header(k.as_str(), v.as_str());
            }
            let resp = req
                .send()
                .await
                .map_err(|e| anyhow::anyhow!(redact_secrets(&e.to_string(), &[&cfg.api_key])))?;
            if !resp.status().is_success() {
                let txt = resp.text().await.unwrap_or_default();
                bail!(
                    "Provider models HTTP error: {}",
                    redact_secrets(&txt, &[&cfg.api_key])
                );
            }
            let val: Value = resp.json().await?;
            let list = val["data"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|m| m["id"].as_str().map(infer_model_capabilities))
                .take(120)
                .collect();
            Ok(list)
        }
    }
}

pub async fn complete_text(
    cfg: &ProviderConfig,
    system_prompt: &str,
    user_prompt: &str,
    json_mode: bool,
) -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()?;
    let base = cfg.base_url.trim_end_matches('/');

    match cfg.kind.as_str() {
        "gemini" => {
            let url = format!(
                "{}/models/{}:generateContent?key={}",
                base,
                cfg.model,
                cfg.api_key.trim()
            );
            let mut gen_cfg = json!({ "temperature": 0.2, "maxOutputTokens": 4096 });
            if json_mode {
                gen_cfg["responseMimeType"] = json!("application/json");
            }
            let body = json!({
                "systemInstruction": { "parts": [{ "text": system_prompt }] },
                "contents": [{ "role": "user", "parts": [{ "text": user_prompt }] }],
                "generationConfig": gen_cfg,
            });
            let resp =
                client.post(&url).json(&body).send().await.map_err(|e| {
                    anyhow::anyhow!(redact_secrets(&e.to_string(), &[&cfg.api_key]))
                })?;
            if !resp.status().is_success() {
                let s = resp.status();
                let t = resp.text().await.unwrap_or_default();
                bail!("Gemini HTTP {}: {}", s, redact_secrets(&t, &[&cfg.api_key]));
            }
            let v: Value = resp.json().await?;
            v.pointer("/candidates/0/content/parts/0/text")
                .and_then(|x| x.as_str())
                .map(str::to_string)
                .context("Empty Gemini response")
        }
        "anthropic" => {
            let url = format!("{}/messages", base);
            let mut req = client
                .post(&url)
                .header("x-api-key", cfg.api_key.trim())
                .header("anthropic-version", "2023-06-01")
                .json(&json!({
                    "model": cfg.model,
                    "max_tokens": 4096,
                    "system": system_prompt,
                    "messages": [{ "role": "user", "content": user_prompt }],
                    "temperature": 0.2
                }));
            for (k, v) in &cfg.custom_headers {
                req = req.header(k.as_str(), v.as_str());
            }
            let resp = req
                .send()
                .await
                .map_err(|e| anyhow::anyhow!(redact_secrets(&e.to_string(), &[&cfg.api_key])))?;
            if !resp.status().is_success() {
                let s = resp.status();
                let t = resp.text().await.unwrap_or_default();
                bail!(
                    "Anthropic HTTP {}: {}",
                    s,
                    redact_secrets(&t, &[&cfg.api_key])
                );
            }
            let v: Value = resp.json().await?;
            v.pointer("/content/0/text")
                .and_then(|x| x.as_str())
                .map(str::to_string)
                .context("Empty Anthropic content")
        }
        _ => {
            let url = if base.ends_with("/v1") || base.contains("/api/v1") {
                format!("{}/chat/completions", base)
            } else {
                format!("{}/v1/chat/completions", base)
            };
            let mut body = json!({
                "model": cfg.model,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ],
                "temperature": 0.2,
                "max_tokens": 4096
            });
            if json_mode {
                body["response_format"] = json!({ "type": "json_object" });
            }
            let mut req = client.post(&url).json(&body);
            if !cfg.api_key.trim().is_empty() {
                req = req.header("Authorization", format!("Bearer {}", cfg.api_key.trim()));
            }
            for (k, v) in &cfg.custom_headers {
                req = req.header(k.as_str(), v.as_str());
            }
            let mut resp = req
                .send()
                .await
                .map_err(|e| anyhow::anyhow!(redact_secrets(&e.to_string(), &[&cfg.api_key])))?;
            // Some OpenAI-compatible servers reject response_format: json_object -> retry once without it
            if !resp.status().is_success() && json_mode && resp.status().as_u16() == 400 {
                body.as_object_mut().map(|m| m.remove("response_format"));
                let mut req2 = client.post(&url).json(&body);
                if !cfg.api_key.trim().is_empty() {
                    req2 = req2.header("Authorization", format!("Bearer {}", cfg.api_key.trim()));
                }
                resp = req2.send().await.map_err(|e| {
                    anyhow::anyhow!(redact_secrets(&e.to_string(), &[&cfg.api_key]))
                })?;
            }
            if !resp.status().is_success() {
                let s = resp.status();
                let t = resp.text().await.unwrap_or_default();
                bail!("LLM HTTP {}: {}", s, redact_secrets(&t, &[&cfg.api_key]));
            }
            let v: Value = resp.json().await?;
            v.pointer("/choices/0/message/content")
                .and_then(|x| x.as_str())
                .or_else(|| {
                    v.pointer("/choices/0/message/reasoning")
                        .and_then(|x| x.as_str())
                })
                .map(str::to_string)
                .context("Empty OpenAI-compatible response")
        }
    }
}

/// Strip markdown fences and parse JSON cleanly, checking required keys from schema.
pub fn extract_and_validate_json(raw: &str, required_keys: &[&str]) -> Result<Value> {
    let cleaned = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let s = cleaned.find('{').context("No JSON object found")?;
    let e = cleaned
        .rfind('}')
        .map(|i| i + 1)
        .context("Unclosed JSON object")?;
    let val: Value = serde_json::from_str(&cleaned[s..e]).context("Invalid JSON syntax")?;
    for &k in required_keys {
        if val.get(k).is_none() || val[k].is_null() {
            bail!("Missing required JSON key '{}'", k);
        }
    }
    Ok(val)
}

/// Complete with JSON Schema validation + automatic repair loop (up to 2 repair retries).
pub async fn complete_structured_json(
    cfg: &ProviderConfig,
    system_prompt: &str,
    user_prompt: &str,
    required_keys: &[&str],
) -> Result<Value> {
    let mut prompt = user_prompt.to_string();
    let mut last_err = String::new();
    for attempt in 0..3 {
        let raw = complete_text(cfg, system_prompt, &prompt, true).await?;
        match extract_and_validate_json(&raw, required_keys) {
            Ok(v) => return Ok(v),
            Err(e) => {
                last_err = e.to_string();
                if attempt < 2 {
                    prompt = format!(
                        "{}\n\nYour previous response failed JSON validation: {}.\nReturn strictly valid JSON only with required keys {:?}.",
                        user_prompt, last_err, required_keys
                    );
                }
            }
        }
    }
    bail!(
        "Structured JSON validation failed after repair retries: {}",
        last_err
    )
}

pub async fn test_provider_connection(cfg: &ProviderConfig) -> ProviderTestResult {
    let t0 = Instant::now();
    let caps = infer_model_capabilities(&cfg.model);
    match complete_text(cfg, "Reply with OK only.", "Say OK", false).await {
        Ok(_) => ProviderTestResult {
            ok: true,
            latency_ms: t0.elapsed().as_millis() as u64,
            model: cfg.model.clone(),
            capabilities: caps,
            error: None,
        },
        Err(e) => ProviderTestResult {
            ok: false,
            latency_ms: t0.elapsed().as_millis() as u64,
            model: cfg.model.clone(),
            capabilities: caps,
            error: Some(redact_secrets(&e.to_string(), &[&cfg.api_key])),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_api_keys_from_errors() {
        let fake_openai = format!("{}{}", "sk-", "test".repeat(6));
        let fake_google = format!("{}{}", "AIzaSy", "TEST".repeat(4));
        let msg = format!(
            "HTTP 401 failed for {} and https://host?key={}",
            fake_openai, fake_google
        );
        let scrubbed = redact_secrets(&msg, &[fake_openai.as_str()]);
        assert!(!scrubbed.contains(&fake_openai));
        assert!(!scrubbed.contains(&fake_google));
        assert!(scrubbed.contains("***REDACTED***"));
    }

    #[test]
    fn json_extraction_validates_required_keys() {
        let ok = extract_and_validate_json(
            "```json\n{\"clips\":[1],\"summary\":\"ok\"}\n```",
            &["clips"],
        );
        assert!(ok.is_ok());
        let bad = extract_and_validate_json("{\"summary\":\"missing clips\"}", &["clips"]);
        assert!(bad.is_err());
    }
}
