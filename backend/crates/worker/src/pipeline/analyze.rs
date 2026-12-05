use crate::pipeline::dedup::{format_timestamp_mmss, timestamp_to_seconds};
use crate::pipeline::{TranscriptAnalysis, TranscriptSegment, ViralityScore};
use anyhow::{Context, Result};
use futures::stream::{self, StreamExt};
use serde_json::{json, Value};
use tracing::info;

/// Auto clip count policy (Step L2): ~1 strong clip per 3.5 minutes, min 3, max 30.
pub fn resolve_auto_clip_count(duration_s: f64) -> i32 {
    if duration_s <= 0.0 {
        return 8;
    }
    ((duration_s / 210.0).round() as i32).clamp(3, 30)
}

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
- Copy EXACT start/end timestamps verbatim from the transcript brackets (`[MM:SS - MM:SS]` or `[HH:MM:SS - HH:MM:SS]`)
- start_time MUST be less than end_time
- Minimum 15 seconds gap, ideal 25-50 seconds
- NEVER truncate hours on long videos; never emit identical start/end

Find the requested number of compelling segments. Quality over quantity."#;

pub async fn analyze_transcript(
    transcript_text: &str,
    num_clips: i32,
    model: &str,
    api_key: &str,
    openrouter_api_key: &str,
) -> Result<TranscriptAnalysis> {
    analyze_transcript_mapreduce(
        transcript_text,
        num_clips,
        model,
        api_key,
        openrouter_api_key,
    )
    .await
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
        return analyze_single_window(
            transcript_text,
            num_clips,
            model,
            api_key,
            openrouter_api_key,
        )
        .await;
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

    // Over-generate ~2x candidates (up to 60) across concurrent windows, then globally rerank cleanly.
    let overgen_target = (num_clips * 2).clamp(6, 60);
    info!(
        "Parallel map-reduce scoring across {} transcript windows for {} clips (pool={})",
        windows.len(),
        num_clips,
        overgen_target
    );
    let per_window = ((overgen_target as usize / windows.len().max(1)) + 2).clamp(2, 8) as i32;

    let mut all_segments: Vec<TranscriptSegment> = Vec::new();
    let mut summaries: Vec<String> = Vec::new();
    let mut topics: Vec<String> = Vec::new();

    let results: Vec<(usize, Result<TranscriptAnalysis>)> =
        stream::iter(windows.into_iter().enumerate())
            .map(|(idx, w)| async move {
                let r =
                    analyze_single_window(&w, per_window, model, api_key, openrouter_api_key).await;
                (idx, r)
            })
            .buffer_unordered(4)
            .collect()
            .await;

    for (idx, res) in results {
        match res {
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

    if all_segments.len() < (num_clips as usize).min(6) {
        let fallback = heuristic_fallback_segments(transcript_text, overgen_target);
        all_segments.extend(fallback.most_relevant_segments);
    }

    if all_segments.is_empty() {
        return Ok(heuristic_fallback_segments(transcript_text, overgen_target));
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
    let ollama_url =
        std::env::var("OLLAMA_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:11434".into());
    let is_ollama =
        model.starts_with("ollama/") || model.starts_with("llama") || model.starts_with("qwen");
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
        if let Ok(res) =
            call_ollama_json(&ollama_url, &ollama_model, transcript_text, num_clips).await
        {
            return Ok(res);
        }
        info!("No paid LLM key or Ollama server reachable — using local zero-key heuristic clip scorer");
        return Ok(heuristic_fallback_segments(transcript_text, num_clips));
    }

    let target_model = if is_openrouter {
        if model.is_empty() {
            "openrouter/free"
        } else {
            model
        }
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
            let key = if api_key.starts_with("sk-or-") {
                api_key
            } else {
                &openrouter_key
            };
            info!(
                "Analyzing transcript with OpenRouter {} (attempt {})",
                target_model,
                attempt + 1
            );
            let body = json!({
                "model": target_model,
                "messages": [
                    {"role": "system", "content": VIRALITY_SYSTEM_PROMPT},
                    {"role": "user", "content": user_prompt}
                ],
                "temperature": 0.3,
                "max_tokens": 4096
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
                let scrubbed = crate::pipeline::llm_gateway::redact_secrets(&text, &[api_key, key]);
                anyhow::bail!("OpenRouter error {}: {}", status, scrubbed);
            }
            let resp: Value = response
                .json()
                .await
                .context("Failed to parse OpenRouter response")?;
            resp.pointer("/choices/0/message/content")
                .and_then(|v| v.as_str())
                .or_else(|| {
                    resp.pointer("/choices/0/message/reasoning")
                        .and_then(|v| v.as_str())
                })
                .context("No text in OpenRouter response")?
                .to_string()
        } else {
            info!(
                "Analyzing transcript with Gemini {} (attempt {})",
                target_model,
                attempt + 1
            );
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
                let scrubbed = crate::pipeline::llm_gateway::redact_secrets(&text, &[api_key]);
                anyhow::bail!("Gemini error {}: {}", status, scrubbed);
            }
            let resp: Value = response
                .json()
                .await
                .context("Failed to parse Gemini response")?;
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

/// Execute transcript analysis through any configured Step M `ProviderConfig` using structured JSON + 2-retry repair.
pub async fn analyze_with_gateway_provider(
    cfg: &crate::pipeline::llm_gateway::ProviderConfig,
    transcript_text: &str,
    num_clips: i32,
) -> Result<TranscriptAnalysis> {
    let user_prompt = format!(
        "Analyze this transcript and find the {} most viral clip candidates.\n\nTranscript:\n{}",
        num_clips, transcript_text
    );
    let val = crate::pipeline::llm_gateway::complete_structured_json(
        cfg,
        VIRALITY_SYSTEM_PROMPT,
        &user_prompt,
        &["most_relevant_segments", "summary"],
    )
    .await?;
    serde_json::from_value(val).context("Failed to deserialize gateway TranscriptAnalysis")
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
    let analysis: Value =
        serde_json::from_str(&clean[start..end]).context("Failed to parse LLM JSON output")?;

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

    Ok(TranscriptAnalysis {
        most_relevant_segments: segments,
        summary,
        key_topics,
    })
}

/// Deterministic zero-key hybrid heuristic over-generator (up to 60 candidates across 20-45s complete windows).
/// Uses signal density (hooks, questions, digits, specificity, pacing) so 2h+ sources yield >=30 distinct clips
/// while short 10m sources reject low-density filler instead of padding junk.
pub fn heuristic_fallback_segments(transcript_text: &str, num_clips: i32) -> TranscriptAnalysis {
    let mut parsed_lines: Vec<(f64, f64, String)> = Vec::new();
    for line in transcript_text.lines() {
        if let Some(rest) = line.strip_prefix('[') {
            if let Some((range, text)) = rest.split_once(']') {
                if let Some((s, e)) = range.split_once(" - ") {
                    let s_sec = timestamp_to_seconds(s);
                    let e_sec = timestamp_to_seconds(e);
                    if e_sec > s_sec {
                        parsed_lines.push((s_sec, e_sec, text.trim().to_string()));
                    }
                }
            }
        }
    }

    let pool_target = (num_clips as usize * 2).clamp(6, 60);
    let mut segments = Vec::new();
    if !parsed_lines.is_empty() {
        let stride = (parsed_lines.len() / pool_target.max(1)).max(1);
        let mut idx = 0usize;
        while idx < parsed_lines.len() && segments.len() < pool_target {
            let start_s = parsed_lines[idx].0;
            let mut end_idx = idx;
            let mut end_s = parsed_lines[idx].1;
            let mut joined = String::new();
            while end_idx < parsed_lines.len() {
                if !joined.is_empty() {
                    joined.push(' ');
                }
                joined.push_str(&parsed_lines[end_idx].2);
                end_s = parsed_lines[end_idx].1;
                if end_s - start_s >= 26.0 || end_idx - idx >= 6 {
                    break;
                }
                end_idx += 1;
            }
            if end_s - start_s >= 14.0 {
                let lower = joined.to_lowercase();
                let words_cnt = joined.split_whitespace().count();
                let dur = (end_s - start_s).max(1.0);
                let wps = words_cnt as f64 / dur;
                let q_hits = joined.matches('?').count();
                let ex_hits = joined.matches('!').count();
                let hook_kw = [
                    "why",
                    "how",
                    "secret",
                    "never",
                    "mistake",
                    "truth",
                    "surpris",
                    "important",
                    "worst",
                    "best",
                    "stop",
                    "actually",
                ]
                .iter()
                .filter(|k| lower.contains(*k))
                .count();
                let digit_hits = joined.chars().filter(|c| c.is_ascii_digit()).count().min(6);
                let filler_penalty = if words_cnt < 25 { 14 } else { 0 };
                let score = (58
                    + (hook_kw * 5)
                    + (q_hits * 5)
                    + (ex_hits * 4)
                    + (digit_hits * 2)
                    + if wps >= 2.1 { 7 } else { 2 }
                    - filler_penalty)
                    .clamp(40, 96) as i32;
                let hook_words: String = joined
                    .split_whitespace()
                    .take(6)
                    .collect::<Vec<_>>()
                    .join(" ");
                segments.push(TranscriptSegment {
                    start_time: format_timestamp_mmss(start_s),
                    end_time: format_timestamp_mmss(end_s),
                    text: joined,
                    relevance_score: (score as f64) / 100.0,
                    reasoning:
                        "Selected by local pacing, question/hook density, and timeline diversity"
                            .into(),
                    hook_title: Some(if hook_words.is_empty() {
                        "Highlight moment".into()
                    } else {
                        hook_words
                    }),
                    virality: ViralityScore {
                        hook_score: (score / 4).min(25),
                        engagement_score: (score / 4).min(25),
                        value_score: (score / 4).min(25),
                        shareability_score: (score - 3 * (score / 4)).min(25),
                        total_score: score,
                        hook_type: if q_hits > 0 {
                            "question".into()
                        } else if digit_hits > 0 {
                            "statistic".into()
                        } else {
                            "statement".into()
                        },
                        virality_reasoning: "Hybrid local signal scoring".into(),
                    },
                });
            }
            idx += stride.max(end_idx - idx + 1).min(stride.max(2));
        }
    }

    TranscriptAnalysis {
        most_relevant_segments: segments,
        summary: "Local transcript summary generated without paid LLM keys.".into(),
        key_topics: vec!["highlights".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::dedup::select_diverse_segments;

    #[test]
    fn auto_clip_count_scales_and_caps_at_30() {
        assert_eq!(resolve_auto_clip_count(600.0), 3);
        assert!(resolve_auto_clip_count(3600.0) >= 15);
        assert_eq!(resolve_auto_clip_count(7200.0), 30);
    }

    #[test]
    fn two_hour_fixture_yields_at_least_25_diverse_clips() {
        let mut lines = Vec::new();
        for i in 0..480 {
            let s = i as f64 * 15.0;
            let e = s + 14.5;
            lines.push(format!(
                "[{} - {}] Why step {} changes how developers ship 10x faster software without wasted latency!",
                format_timestamp_mmss(s),
                format_timestamp_mmss(e),
                i + 1
            ));
        }
        let transcript = lines.join("\n");
        let a = heuristic_fallback_segments(&transcript, 30);
        let sel = select_diverse_segments(a.most_relevant_segments, 30, 7200.0, 58);
        assert!(
            sel.clips.len() >= 25,
            "Expected >=25 clips from 2h fixture, got {}",
            sel.clips.len()
        );
    }

    #[test]
    fn short_video_enforces_quality_bar_no_junk_padding() {
        let mut lines = Vec::new();
        for i in 0..6 {
            let s = i as f64 * 30.0;
            let e = s + 25.0;
            lines.push(format!(
                "[{} - {}] uh ok yeah",
                format_timestamp_mmss(s),
                format_timestamp_mmss(e)
            ));
        }
        let a = heuristic_fallback_segments(&lines.join("\n"), 30);
        let sel = select_diverse_segments(a.most_relevant_segments, 30, 180.0, 62);
        assert!(
            sel.clips.len() < 10,
            "Short low-signal video must not be padded to 30"
        );
        assert!(sel.quality_bar_note.is_some());
    }
}

fn parse_segment(seg: &Value) -> Option<TranscriptSegment> {
    let start_time = seg["start_time"].as_str()?.to_string();
    let end_time = seg["end_time"].as_str()?.to_string();
    let text = seg
        .get("text")
        .or_else(|| seg.get("segment"))
        .and_then(|v| v.as_str())?
        .to_string();

    let relevance_score = seg["relevance_score"]
        .as_f64()
        .unwrap_or(0.75)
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

    Some(TranscriptSegment {
        start_time,
        end_time,
        text,
        relevance_score,
        reasoning,
        hook_title,
        virality,
    })
}
