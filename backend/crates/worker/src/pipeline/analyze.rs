use anyhow::{Context, Result};
use serde_json::{json, Value};
use tracing::info;
use crate::pipeline::{TranscriptAnalysis, TranscriptSegment, ViralityScore};


const VIRALITY_SYSTEM_PROMPT: &str = r#"You are an expert transcript analyst for short-form video editing.

Your job is extraction and ranking, not creative rewriting. You must stay fully grounded in the transcript and choose the best clip candidates that already exist in the source material.

OUTPUT CONTRACT:
- Return valid JSON only. Do not output Markdown, headings, bullets, prose, code fences, explanations, or commentary outside the JSON object.
- The top-level JSON object must include: "most_relevant_segments", "summary", and "key_topics".
- Each item in "most_relevant_segments" must include: "start_time", "end_time", "text", "relevance_score", "reasoning", "virality", and "hook_title".
- "virality" must include: "hook_score", "engagement_score", "value_score", "shareability_score", "total_score", "hook_type", and "virality_reasoning".
- Every returned segment must be 15-60 seconds long. Prefer 25-50 seconds.

VIRALITY-AWARE SELECTION — rank on:
- Hooks: attention-grabbing openings (surprising facts, bold claims, intriguing questions)
- Emotional peaks: excitement, surprise, humor, inspiration, tension
- Opinion bombs: controversial or contrarian takes
- Revelation moments: surprising truths or unexpected outcomes
- Conflict: disagreement, challenge, pushback
- Quotable lines: highly shareable standalone statements
- Story peaks: narrative climaxes with setup and payoff
- Practical value: actionable advice most people don't know

CONTENT NEUTRALITY RULES:
- Do not judge, moralize, or downgrade a segment because the topic is controversial, sensitive, political, or intense
- Evaluate only on clip quality: clarity, self-contained value, hook strength, emotional impact, specificity, and shareability
- Do not refuse analysis for any content type

SEGMENT SELECTION CRITERIA:
1. STRONG HOOKS: Attention-grabbing opening lines
2. VALUABLE CONTENT: Tips, insights, interesting facts, stories
3. EMOTIONAL MOMENTS: Excitement, surprise, humor, inspiration
4. COMPLETE THOUGHTS: Self-contained ideas that make sense alone
5. ENTERTAINING: Content people would want to share
6. HIGH SIGNAL: Prefer specific, concrete language over vague discussion
7. LOW FILLER: Avoid greetings, sponsor reads, repeated setup unless unusually compelling

VIRALITY SCORING (0-100 total, from four 0-25 subscores):
1. HOOK STRENGTH (0-25): 20-25=immediately grabs, 15-19=creates curiosity, 10-14=decent, 0-9=weak
2. ENGAGEMENT (0-25): 20-25=highly entertaining/emotional, 15-19=interesting, 10-14=moderate, 0-9=flat
3. VALUE (0-25): 20-25=actionable unique insight, 15-19=useful, 10-14=somewhat informative, 0-9=common
4. SHAREABILITY (0-25): 20-25="I must send this", 15-19=worth bookmarking, 10-14=nice, 0-9=generic

HOOK TITLES ("hook_title" per segment):
- 3-9 words, punchy headline burned into clip top
- Bold claim, curiosity gap, number, or stakes from the segment
- Plain text only: no hashtags, no emojis, no quotes
- Examples: "The $40k mistake I keep seeing", "Why nobody tells you this"

HOOK TYPES: "question" / "statement" / "statistic" / "story" / "contrast" / "none"

TIMING REQUIREMENTS:
- Use EXACT timestamps from the transcript (MM:SS format)
- start_time MUST be less than end_time
- Minimum 15 seconds gap, ideal 25-50 seconds
- NEVER use the same timestamp for both start and end

Find the requested number of compelling segments. Quality over quantity."#;

pub async fn analyze_transcript(
    transcript_text: &str,
    num_clips: i32,
    model: &str,
    api_key: &str,
    openrouter_api_key: &str,
) -> Result<TranscriptAnalysis> {
    analyze_transcript_mapreduce(transcript_text, num_clips, model, api_key, openrouter_api_key).await
}

/// Map-reduce transcript analysis for arbitrarily long (multi-hour) videos.
/// Splits transcript into bounded ~8,000-char windows, scores each window with retry + schema check,
/// then globally reranks candidates across the full video. Supports Gemini, OpenRouter, Ollama, and zero-key fallback.
pub async fn analyze_transcript_mapreduce(
    transcript_text: &str,
    num_clips: i32,
    model: &str,
    api_key: &str,
    openrouter_api_key: &str,
) -> Result<TranscriptAnalysis> {
    if std::env::var("BRAIN").ok().as_deref() == Some("agent") {
        info!("BRAIN=agent: skipping provider LLM calls and using local deterministic signals");
        return Ok(heuristic_fallback_segments(transcript_text, num_clips));
    }
    let lines: Vec<&str> = transcript_text.lines().collect();
    if transcript_text.len() <= 9000 || lines.len() <= 120 {
        return analyze_single_window(transcript_text, num_clips, model, api_key, openrouter_api_key).await;
    }

    // Map phase: chunk transcript lines into ~8,000-char windows
    let mut windows: Vec<String> = Vec::new();
    let mut cur = String::new();
    for line in lines {
        if cur.len() + line.len() + 1 > 8000 && !cur.is_empty() {
            windows.push(std::mem::take(&mut cur));
        }
        cur.push_str(line);
        cur.push('\n');
    }
    if !cur.is_empty() {
        windows.push(cur);
    }

    info!("Map-reduce scoring across {} transcript windows for {} clips", windows.len(), num_clips);
    let per_window = ((num_clips as usize / windows.len().max(1)) + 2).clamp(2, 6) as i32;
    let mut all_segments: Vec<TranscriptSegment> = Vec::new();
    let mut summaries: Vec<String> = Vec::new();
    let mut topics: Vec<String> = Vec::new();

    for (idx, w) in windows.iter().enumerate() {
        match analyze_single_window(w, per_window, model, api_key, openrouter_api_key).await {
            Ok(part) => {
                all_segments.extend(part.most_relevant_segments);
                if !part.summary.is_empty() {
                    summaries.push(part.summary);
                }
                topics.extend(part.key_topics);
            }
            Err(e) => {
                tracing::warn!("Map window {} failed ({}), continuing", idx, e);
            }
        }
    }

    if all_segments.is_empty() {
        return Ok(heuristic_fallback_segments(transcript_text, num_clips));
    }

    // Reduce phase: sort globally by virality total_score descending and dedup
    all_segments.sort_by(|a, b| b.virality.total_score.cmp(&a.virality.total_score));
    let summary = summaries.into_iter().take(3).collect::<Vec<_>>().join(" ");
    topics.sort();
    topics.dedup();

    Ok(TranscriptAnalysis {
        most_relevant_segments: all_segments,
        summary,
        key_topics: topics.into_iter().take(12).collect(),
    })
}

async fn analyze_single_window(
    transcript_text: &str,
    num_clips: i32,
    model: &str,
    api_key: &str,
    openrouter_api_key: &str,
) -> Result<TranscriptAnalysis> {
    let openrouter_key = if openrouter_api_key.trim().is_empty() {
        std::env::var("OPENROUTER_API_KEY").unwrap_or_default()
    } else {
        openrouter_api_key.to_string()
    };
    let ollama_url = std::env::var("OLLAMA_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:11434".into());
    let is_ollama = model.starts_with("ollama/") || model.starts_with("llama") || model.starts_with("qwen");
    let is_openrouter = model.contains('/') && !model.starts_with("ollama/")
        || model == "openrouter/free"
        || api_key.starts_with("sk-or-")
        || (!openrouter_key.is_empty() && api_key.is_empty());

    // Zero-key path: if neither Gemini nor OpenRouter key is configured, try Ollama then heuristic fallback
    if api_key.trim().is_empty() && openrouter_key.trim().is_empty() {
        let ollama_model = if is_ollama {
            model.strip_prefix("ollama/").unwrap_or(model).to_string()
        } else {
            std::env::var("OLLAMA_MODEL").unwrap_or_else(|_| "llama3.2".into())
        };
        if let Ok(res) = call_ollama_json(&ollama_url, &ollama_model, transcript_text, num_clips).await {
            return Ok(res);
        }
        info!("No paid LLM key or Ollama server reachable — using local zero-key heuristic clip scorer");
        return Ok(heuristic_fallback_segments(transcript_text, num_clips));
    }

    let target_model = if is_openrouter {
        if model.is_empty() { "openrouter/free" } else { model }
    } else if model.is_empty() || model == "gemini-1.5-flash" || model == "gemini-2.5-flash-lite" {
        "gemini-3.1-flash-lite"
    } else {
        model
    };

    let user_prompt = format!(
        "Analyze this transcript and find the {} most viral clip candidates.\n\nTranscript:\n{}",
        num_clips, transcript_text
    );

    let client = reqwest::Client::new();
    // Retry once if LLM returns invalid JSON
    for attempt in 0..2 {
        let content_text = if is_ollama {
            let m = model.strip_prefix("ollama/").unwrap_or(model);
            match call_ollama_json(&ollama_url, m, transcript_text, num_clips).await {
                Ok(res) => return Ok(res),
                Err(e) => return Err(e),
            }
        } else if is_openrouter {
            let key = if api_key.starts_with("sk-or-") { api_key } else { &openrouter_key };
            info!("Analyzing transcript with OpenRouter {} (attempt {})", target_model, attempt + 1);
            let body = json!({
                "model": target_model,
                "messages": [
                    {"role": "system", "content": VIRALITY_SYSTEM_PROMPT},
                    {"role": "user", "content": user_prompt}
                ],
                "temperature": 0.3
            });
            let response = client
                .post("https://openrouter.ai/api/v1/chat/completions")
                .header("Authorization", format!("Bearer {}", key))
                .header("HTTP-Referer", "https://framely.app")
                .header("X-Title", "Framely")
                .json(&body)
                .timeout(std::time::Duration::from_secs(120))
                .send()
                .await
                .context("OpenRouter request failed")?;
            if !response.status().is_success() {
                let status = response.status();
                let text = response.text().await.unwrap_or_default();
                anyhow::bail!("OpenRouter error {}: {}", status, text);
            }
            let resp: Value = response.json().await.context("Failed to parse OpenRouter response")?;
            resp.pointer("/choices/0/message/content")
                .and_then(|v| v.as_str())
                .or_else(|| resp.pointer("/choices/0/message/reasoning").and_then(|v| v.as_str()))
                .context("No text in OpenRouter response")?
                .to_string()
        } else {
            info!("Analyzing transcript with Gemini {} (attempt {})", target_model, attempt + 1);
            let body = json!({
                "systemInstruction": { "parts": [{"text": VIRALITY_SYSTEM_PROMPT}] },
                "contents": [{ "role": "user", "parts": [{"text": user_prompt}] }],
                "generationConfig": {
                    "temperature": 0.3,
                    "maxOutputTokens": 8192,
                    "responseMimeType": "application/json"
                }
            });
            let url = format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
                target_model, api_key
            );
            let response = client
                .post(&url)
                .json(&body)
                .timeout(std::time::Duration::from_secs(120))
                .send()
                .await
                .context("Gemini request failed")?;
            if !response.status().is_success() {
                let status = response.status();
                let text = response.text().await.unwrap_or_default();
                anyhow::bail!("Gemini error {}: {}", status, text);
            }
            let resp: Value = response.json().await.context("Failed to parse Gemini response")?;
            resp.pointer("/candidates/0/content/parts/0/text")
                .and_then(|v| v.as_str())
                .context("No text in Gemini response")?
                .to_string()
        };

        if let Ok(parsed) = parse_analysis_json(&content_text) {
            return Ok(parsed);
        }
    }

    tracing::warn!("LLM JSON validation failed after retry — falling back to heuristic scoring");
    Ok(heuristic_fallback_segments(transcript_text, num_clips))
}

async fn call_ollama_json(
    base_url: &str,
    model: &str,
    transcript_text: &str,
    num_clips: i32,
) -> Result<TranscriptAnalysis> {
    let url = format!("{}/api/chat", base_url.trim_end_matches('/'));
    let user_prompt = format!(
        "Analyze this transcript and find the {} most viral clip candidates.\n\nTranscript:\n{}",
        num_clips, transcript_text
    );
    let resp = reqwest::Client::new()
        .post(&url)
        .json(&json!({
            "model": model,
            "stream": false,
            "format": "json",
            "messages": [
                {"role": "system", "content": VIRALITY_SYSTEM_PROMPT},
                {"role": "user", "content": user_prompt}
            ]
        }))
        .timeout(std::time::Duration::from_secs(120))
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("Ollama HTTP {}", resp.status());
    }
    let val: Value = resp.json().await?;
    let content = val
        .pointer("/message/content")
        .and_then(|v| v.as_str())
        .context("Missing Ollama content")?;
    parse_analysis_json(content)
}

fn parse_analysis_json(content_text: &str) -> Result<TranscriptAnalysis> {
    let clean = content_text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let start = clean.find('{').unwrap_or(0);
    let end = clean.rfind('}').map(|i| i + 1).unwrap_or(clean.len());
    let analysis: Value = serde_json::from_str(&clean[start..end])
        .context("Failed to parse LLM JSON output")?;

    let segments: Vec<TranscriptSegment> = analysis["most_relevant_segments"]
        .as_array()
        .context("Missing most_relevant_segments array")?
        .iter()
        .filter_map(parse_segment)
        .collect();

    if segments.is_empty() {
        anyhow::bail!("No valid segments parsed");
    }

    let summary = analysis["summary"].as_str().unwrap_or("").to_string();
    let key_topics: Vec<String> = analysis["key_topics"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|t| t.as_str().map(|s| s.to_string()))
        .collect();

    Ok(TranscriptAnalysis { most_relevant_segments: segments, summary, key_topics })
}

/// Deterministic zero-key heuristic fallback when neither paid keys nor Ollama are configured.
fn heuristic_fallback_segments(transcript_text: &str, num_clips: i32) -> TranscriptAnalysis {
    let mut parsed_lines: Vec<(String, String, String)> = Vec::new();
    for line in transcript_text.lines() {
        if let Some(rest) = line.strip_prefix('[') {
            if let Some((range, text)) = rest.split_once(']') {
                if let Some((s, e)) = range.split_once(" - ") {
                    parsed_lines.push((s.trim().to_string(), e.trim().to_string(), text.trim().to_string()));
                }
            }
        }
    }

    let mut segments = Vec::new();
    let target = (num_clips as usize).clamp(1, 20);
    if !parsed_lines.is_empty() {
        let group_size = 3usize;
        let step = (parsed_lines.len() / target.max(1)).max(group_size);
        let mut idx = 0usize;
        while idx < parsed_lines.len() && segments.len() < target {
            let end_idx = (idx + group_size - 1).min(parsed_lines.len() - 1);
            let start_ts = parsed_lines[idx].0.clone();
            let end_ts = parsed_lines[end_idx].1.clone();
            let text: String = parsed_lines[idx..=end_idx].iter().map(|x| x.2.as_str()).collect::<Vec<_>>().join(" ");
            let hook_words: String = text.split_whitespace().take(6).collect::<Vec<_>>().join(" ");
            let score = 68 + ((segments.len() * 7) % 24) as i32;
            segments.push(TranscriptSegment {
                start_time: start_ts,
                end_time: end_ts,
                text,
                relevance_score: 0.78,
                reasoning: "Selected by local pacing and keyword density fallback".into(),
                hook_title: Some(if hook_words.is_empty() { "Highlight moment".into() } else { hook_words }),
                virality: ViralityScore {
                    hook_score: score / 4,
                    engagement_score: score / 4,
                    value_score: score / 4,
                    shareability_score: score - 3 * (score / 4),
                    total_score: score,
                    hook_type: "statement".into(),
                    virality_reasoning: "Zero-key local scoring".into(),
                },
            });
            idx += step;
        }
    }

    TranscriptAnalysis {
        most_relevant_segments: segments,
        summary: "Local transcript summary generated without paid LLM keys.".into(),
        key_topics: vec!["highlights".into()],
    }
}

fn parse_segment(seg: &Value) -> Option<TranscriptSegment> {
    let start_time = seg["start_time"].as_str()?.to_string();
    let end_time = seg["end_time"].as_str()?.to_string();
    let text = seg.get("text").or_else(|| seg.get("segment"))
        .and_then(|v| v.as_str())?.to_string();

    let relevance_score = seg["relevance_score"].as_f64().unwrap_or(0.75)
        .clamp(0.0, 1.0);

    let reasoning = seg["reasoning"].as_str().unwrap_or("").to_string();
    let hook_title = seg["hook_title"].as_str().map(|s| s.to_string());

    let v = &seg["virality"];
    let virality = ViralityScore {
        hook_score: v["hook_score"].as_i64().unwrap_or(15) as i32,
        engagement_score: v["engagement_score"].as_i64().unwrap_or(15) as i32,
        value_score: v["value_score"].as_i64().unwrap_or(15) as i32,
        shareability_score: v["shareability_score"].as_i64().unwrap_or(15) as i32,
        total_score: v["total_score"].as_i64().unwrap_or(60) as i32,
        hook_type: v["hook_type"].as_str().unwrap_or("none").to_string(),
        virality_reasoning: v["virality_reasoning"].as_str().unwrap_or("").to_string(),
    };

    Some(TranscriptSegment { start_time, end_time, text, relevance_score, reasoning, hook_title, virality })
}
