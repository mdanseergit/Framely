use anyhow::Result;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

use crate::pipeline::ingest::{
    apply_common_ytdlp_args, detect_js_runtime, find_ytdlp_cmd, write_temp_cookies,
    LinkAccessOptions,
};
use crate::pipeline::transcribe::{DeepgramWord, TimestampedTranscript};

fn is_music_or_tag_only(tok: &str) -> bool {
    let t = tok.trim();
    if t.is_empty() {
        return true;
    }
    let lower = t.to_lowercase();
    if matches!(
        lower.as_str(),
        "[music]"
            | "(music)"
            | "[applause]"
            | "(applause)"
            | "[laughter]"
            | "[cheering]"
            | "[inaudible]"
            | "♪"
            | "♪♪"
            | "music"
    ) {
        return true;
    }
    if (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('(') && t.ends_with(')')) {
        return true;
    }
    t.chars().all(|c| c == '♪' || c == '♫' || c.is_whitespace())
}

/// Re-segment raw caption words when punctuation is sparse (common in YouTube auto-captions).
pub fn resegment_punctuation(words: &mut [DeepgramWord]) {
    if words.is_empty() {
        return;
    }
    let punct_count = words
        .iter()
        .filter(|w| {
            let s = w.punctuated_word.as_deref().unwrap_or(&w.word);
            s.ends_with('.') || s.ends_with('?') || s.ends_with('!')
        })
        .count();
    if punct_count * 25 >= words.len() {
        return;
    }

    let mut since_break = 0usize;
    let mut sentence_start = true;
    let len = words.len();
    for i in 0..len {
        let gap = if i + 1 < len {
            words[i + 1].start - words[i].end
        } else {
            1.5
        };
        let mut pw = words[i]
            .punctuated_word
            .as_deref()
            .unwrap_or(&words[i].word)
            .to_string();

        if sentence_start {
            let mut chars = pw.chars();
            if let Some(first) = chars.next() {
                pw = format!("{}{}", first.to_uppercase(), chars.as_str());
            }
            sentence_start = false;
        }
        since_break += 1;
        let clean_low = pw
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        let is_non_terminal_pos = matches!(
            clean_low.as_str(),
            "a" | "an"
                | "the"
                | "to"
                | "of"
                | "in"
                | "for"
                | "with"
                | "on"
                | "at"
                | "by"
                | "from"
                | "and"
                | "but"
                | "or"
                | "so"
                | "because"
                | "if"
                | "when"
                | "while"
                | "that"
                | "which"
                | "who"
                | "whose"
                | "where"
                | "is"
                | "are"
                | "was"
                | "were"
                | "will"
                | "can"
                | "could"
                | "would"
                | "should"
                | "may"
                | "might"
                | "have"
                | "has"
                | "had"
                | "we're"
                | "they're"
                | "you're"
                | "it's"
                | "very"
                | "quite"
        );
        let next_is_opener = words
            .get(i + 1)
            .map(|nw| {
                let nl = nw.word.to_lowercase();
                matches!(
                    nl.as_str(),
                    "so" | "now"
                        | "okay"
                        | "well"
                        | "actually"
                        | "look"
                        | "first"
                        | "second"
                        | "however"
                        | "because"
                        | "here's"
                        | "why"
                        | "how"
                        | "what"
                )
            })
            .unwrap_or(false);
        let should_break = ((gap >= 0.35 && since_break >= 5)
            || (next_is_opener && gap >= 0.18 && since_break >= 8)
            || since_break >= 24
            || i == len - 1)
            && !is_non_terminal_pos;
        if should_break || i == len - 1 {
            if !pw.ends_with('.') && !pw.ends_with('?') && !pw.ends_with('!') {
                pw.push('.');
            }
            since_break = 0;
            sentence_start = true;
        }
        words[i].punctuated_word = Some(pw);
    }
}

fn push_interpolated_phrase(
    out: &mut Vec<DeepgramWord>,
    text: &str,
    start: f64,
    end: f64,
    confidence: f64,
) {
    let tokens: Vec<&str> = text
        .split_whitespace()
        .filter(|t| !is_music_or_tag_only(t))
        .collect();
    if tokens.is_empty() {
        return;
    }
    let span = (end - start).max(0.08 * tokens.len() as f64);
    let step = span / tokens.len() as f64;
    for (idx, tok) in tokens.iter().enumerate() {
        let ws = start + (idx as f64) * step;
        let we = (ws + step * 0.92).max(ws + 0.03);
        out.push(DeepgramWord {
            word: (*tok).to_string(),
            start: ws,
            end: we,
            confidence,
            punctuated_word: Some((*tok).to_string()),
            speaker: None,
        });
    }
}

/// Parse YouTube JSON3 (`wireMagic: "pb3"`) captions with word-level `tOffsetMs` if present.
pub fn parse_json3(raw: &str, expected_duration: f64) -> Option<TimestampedTranscript> {
    let json: Value = serde_json::from_str(raw).ok()?;
    let events = json.get("events")?.as_array()?;
    let mut words: Vec<DeepgramWord> = Vec::new();
    let mut full_parts: Vec<String> = Vec::new();

    for (idx, ev) in events.iter().enumerate() {
        let Some(t_start_ms) = ev.get("tStartMs").and_then(|v| v.as_f64()) else {
            continue;
        };
        let d_ms = ev
            .get("dDurationMs")
            .and_then(|v| v.as_f64())
            .unwrap_or(2000.0);
        let next_start_ms = events
            .get(idx + 1)
            .and_then(|n| n.get("tStartMs"))
            .and_then(|v| v.as_f64())
            .unwrap_or(t_start_ms + d_ms);
        let event_end_ms = (t_start_ms + d_ms).min(next_start_ms.max(t_start_ms + 200.0));

        let Some(segs) = ev.get("segs").and_then(|s| s.as_array()) else {
            continue;
        };

        let mut has_word_offsets = false;
        let mut ev_text = String::new();
        for (s_i, seg) in segs.iter().enumerate() {
            let txt = seg
                .get("utf8")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace('\n', " ");
            let trimmed = txt.trim();
            if trimmed.is_empty() {
                continue;
            }
            ev_text.push_str(trimmed);
            ev_text.push(' ');

            if let Some(off_ms) = seg.get("tOffsetMs").and_then(|v| v.as_f64()) {
                has_word_offsets = true;
                let ws = (t_start_ms + off_ms) / 1000.0;
                let next_off = segs
                    .get(s_i + 1)
                    .and_then(|ns| ns.get("tOffsetMs"))
                    .and_then(|v| v.as_f64())
                    .map(|no| (t_start_ms + no) / 1000.0)
                    .unwrap_or(event_end_ms / 1000.0);
                let we = next_off.max(ws + 0.08);
                push_interpolated_phrase(&mut words, trimmed, ws, we, 0.92);
            }
        }

        let clean_ev = ev_text.trim();
        if !clean_ev.is_empty() && !is_music_or_tag_only(clean_ev) {
            full_parts.push(clean_ev.to_string());
            if !has_word_offsets {
                push_interpolated_phrase(
                    &mut words,
                    clean_ev,
                    t_start_ms / 1000.0,
                    event_end_ms / 1000.0,
                    0.95,
                );
            }
        }
    }

    if words.is_empty() {
        return None;
    }
    resegment_punctuation(&mut words);
    let duration = words
        .last()
        .map(|w| w.end)
        .unwrap_or(expected_duration)
        .max(expected_duration);
    let full_text = words
        .iter()
        .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
        .collect::<Vec<_>>()
        .join(" ");
    Some(TimestampedTranscript {
        full_text,
        words,
        duration,
    })
}

fn parse_timestamp_token(tok: &str) -> Option<f64> {
    let clean = tok.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.len() {
        3 => {
            let h: f64 = parts[0].parse().ok()?;
            let m: f64 = parts[1].parse().ok()?;
            let s: f64 = parts[2].parse().ok()?;
            Some(h * 3600.0 + m * 60.0 + s)
        }
        2 => {
            let m: f64 = parts[0].parse().ok()?;
            let s: f64 = parts[1].parse().ok()?;
            Some(m * 60.0 + s)
        }
        _ => None,
    }
}

fn strip_vtt_tags(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_tag = false;
    for ch in line.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Parse WebVTT or SRT subtitle text into a `TimestampedTranscript`.
pub fn parse_vtt_or_srt(raw: &str, expected_duration: f64) -> Option<TimestampedTranscript> {
    let mut words: Vec<DeepgramWord> = Vec::new();
    let mut cur_start: Option<f64> = None;
    let mut cur_end: Option<f64> = None;
    let mut buf: Vec<String> = Vec::new();
    let mut last_cue_text = String::new();

    let flush = |start: Option<f64>,
                 end: Option<f64>,
                 lines: &mut Vec<String>,
                 last_txt: &mut String,
                 out: &mut Vec<DeepgramWord>| {
        if let (Some(s), Some(e)) = (start, end) {
            let joined = strip_vtt_tags(&lines.join(" "));
            let clean = joined.split_whitespace().collect::<Vec<_>>().join(" ");
            if !clean.is_empty() && clean != *last_txt {
                // Skip YouTube scrolling VTT duplicates that only repeat previous tail
                let trimmed_text = if !last_txt.is_empty() && clean.starts_with(last_txt.as_str()) {
                    clean[last_txt.len()..].trim().to_string()
                } else {
                    clean.clone()
                };
                if !trimmed_text.is_empty() {
                    push_interpolated_phrase(out, &trimmed_text, s, e, 0.90);
                }
                *last_txt = clean;
            }
        }
        lines.clear();
    };

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush(cur_start, cur_end, &mut buf, &mut last_cue_text, &mut words);
            cur_start = None;
            cur_end = None;
            continue;
        }
        if line == "WEBVTT" || line.starts_with("Kind:") || line.starts_with("Language:") {
            continue;
        }
        if line.contains("-->") {
            flush(cur_start, cur_end, &mut buf, &mut last_cue_text, &mut words);
            let mut halves = line.split("-->");
            let s_tok = halves
                .next()
                .unwrap_or("")
                .split_whitespace()
                .next()
                .unwrap_or("");
            let e_tok = halves
                .next()
                .unwrap_or("")
                .split_whitespace()
                .next()
                .unwrap_or("");
            cur_start = parse_timestamp_token(s_tok);
            cur_end = parse_timestamp_token(e_tok);
            continue;
        }
        if cur_start.is_none() && line.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if cur_start.is_some() {
            buf.push(line.to_string());
        }
    }
    flush(cur_start, cur_end, &mut buf, &mut last_cue_text, &mut words);

    if words.is_empty() {
        return None;
    }
    resegment_punctuation(&mut words);
    let duration = words
        .last()
        .map(|w| w.end)
        .unwrap_or(expected_duration)
        .max(expected_duration);
    let full_text = words
        .iter()
        .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
        .collect::<Vec<_>>()
        .join(" ");
    Some(TimestampedTranscript {
        full_text,
        words,
        duration,
    })
}

/// Parse any caption file (`.json3`, `.vtt`, `.srt`) and validate quality + >=80% coverage.
pub fn parse_and_validate_captions(
    path: &Path,
    expected_duration: f64,
) -> Result<TimestampedTranscript> {
    let raw = std::fs::read_to_string(path)?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let transcript = if ext == "json3" {
        parse_json3(&raw, expected_duration)
    } else {
        parse_vtt_or_srt(&raw, expected_duration)
    }
    .ok_or_else(|| anyhow::anyhow!("Caption track empty or unparseable"))?;

    let speech_words = transcript
        .words
        .iter()
        .filter(|w| !is_music_or_tag_only(&w.word))
        .count();
    if speech_words < 4 {
        anyhow::bail!(
            "Caption track only has {} speech words (likely music-only)",
            speech_words
        );
    }

    if expected_duration > 20.0 {
        let last_end = transcript.words.last().map(|w| w.end).unwrap_or(0.0);
        let span_ratio = last_end / expected_duration;
        if span_ratio < 0.80 {
            anyhow::bail!(
                "Caption coverage too low ({:.0}% of {:.0}s video < 80%)",
                span_ratio * 100.0,
                expected_duration
            );
        }
        // Also ensure captions aren't sparse intro+outro stubs (check 30s bucket coverage)
        let bucket_size = 30.0;
        let total_buckets = (expected_duration / bucket_size).ceil().max(1.0) as usize;
        let covered_buckets: HashSet<usize> = transcript
            .words
            .iter()
            .map(|w| (w.start / bucket_size).floor() as usize)
            .collect();
        let bucket_ratio = covered_buckets.len() as f64 / total_buckets as f64;
        if total_buckets >= 4 && bucket_ratio < 0.50 {
            anyhow::bail!(
                "Caption timeline density too sparse ({:.0}% of intervals covered)",
                bucket_ratio * 100.0
            );
        }
    }

    Ok(transcript)
}

fn pick_best_caption_file(dir: &Path, expected_lang: &str) -> Option<PathBuf> {
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            matches!(
                p.extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    .as_str(),
                "json3" | "vtt" | "srt"
            )
        })
        .collect();
    if entries.is_empty() {
        return None;
    }

    let wanted = expected_lang.split('-').next().unwrap_or("").to_lowercase();
    let score = |p: &Path| -> i32 {
        let name = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let mut sc = 0;
        if !wanted.is_empty() && name.contains(&format!(".{}.", wanted)) {
            sc += 40;
        } else if name.contains(".en.") || name.contains(".en-") {
            sc += 20;
        }
        if name.ends_with(".json3") {
            sc += 10;
        } else if name.ends_with(".vtt") {
            sc += 5;
        }
        sc
    };
    entries.into_iter().max_by_key(|p| score(p))
}

/// Fetch manual subtitles (preferred by yt-dlp when both flags are given) or auto-captions
/// in a single `--skip-download` yt-dlp call per attempt, with player-client fallback on webpage 429/bot-check.
pub async fn fetch_and_validate_platform_captions(
    url: &str,
    expected_duration: f64,
    expected_lang: &str,
    opts: &LinkAccessOptions,
) -> Result<(TimestampedTranscript, String)> {
    let ytdlp = find_ytdlp_cmd();
    let js_runtime = detect_js_runtime().await;
    let base = expected_lang
        .trim()
        .split('-')
        .next()
        .unwrap_or("en")
        .trim();
    let primary_lang = if base.is_empty() {
        "en".to_string()
    } else {
        base.to_string()
    };
    let fallback_langs = match primary_lang.as_str() {
        "en" => "en-orig,en-US,en-GB".to_string(),
        "es" => "es-orig,es-419,es-ES".to_string(),
        "fr" => "fr-orig,fr-FR,fr-CA".to_string(),
        "pt" => "pt-orig,pt-BR,pt-PT".to_string(),
        "de" => "de-orig,de-DE,de-AT".to_string(),
        other => format!("{}-orig,{}", other, other),
    };

    let cookies_path = if let Some(ct) = opts
        .cookies_text
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        write_temp_cookies(&opts.temp_dir, ct).await.ok()
    } else {
        None
    };

    let sub_dir = PathBuf::from(&opts.temp_dir).join(format!("subs_{}", uuid::Uuid::new_v4()));
    tokio::fs::create_dir_all(&sub_dir).await.ok();

    let attempts: Vec<(Option<&str>, &str)> = vec![
        (None, primary_lang.as_str()),
        (
            Some("youtube:player-client=tv_simply,mweb;player_skip=webpage,configs"),
            primary_lang.as_str(),
        ),
        (
            Some("youtube:player-client=tv_simply,mweb;player_skip=webpage,configs"),
            fallback_langs.as_str(),
        ),
        (
            Some("youtube:player-client=android_vr,web_safari;player_skip=webpage,configs"),
            fallback_langs.as_str(),
        ),
    ];

    let mut last_err = anyhow::anyhow!("No subtitle files downloaded");

    for (client_ea, langs) in attempts {
        let mut args = vec![
            "--write-subs".to_string(),
            "--write-auto-subs".to_string(),
            "--sub-langs".into(),
            langs.to_string(),
            "--sub-format".into(),
            "json3/vtt/srt".into(),
            "--skip-download".into(),
            "--sleep-subtitles".into(),
            "1".into(),
            "--no-warnings".into(),
            "--retries".into(),
            "2".into(),
            "--output".into(),
            "%(id)s.%(ext)s".into(),
        ];
        apply_common_ytdlp_args(
            &mut args,
            opts,
            js_runtime.as_ref(),
            client_ea,
            cookies_path.as_deref(),
        )
        .await;
        args.push(url.to_string());

        let out_res = tokio::time::timeout(
            std::time::Duration::from_secs(45),
            tokio::process::Command::new(&ytdlp)
                .args(&args)
                .current_dir(&sub_dir)
                .env("PYTHONIOENCODING", "utf-8")
                .env("PYTHONUTF8", "1")
                .output(),
        )
        .await;

        match out_res {
            Ok(Ok(out))
                if out.status.success()
                    || pick_best_caption_file(&sub_dir, expected_lang).is_some() =>
            {
                let stderr_str = String::from_utf8_lossy(&out.stderr);
                let source_label = if stderr_str.contains("automatic captions") {
                    "platform_auto_captions"
                } else {
                    "platform_captions"
                };

                if let Some(cap_file) = pick_best_caption_file(&sub_dir, expected_lang) {
                    match parse_and_validate_captions(&cap_file, expected_duration) {
                        Ok(tr) => {
                            info!(
                                "Accepted {} ({} words) from {}",
                                source_label,
                                tr.words.len(),
                                cap_file.display()
                            );
                            tokio::fs::remove_dir_all(&sub_dir).await.ok();
                            if let Some(cp) = &cookies_path {
                                tokio::fs::remove_file(cp).await.ok();
                            }
                            return Ok((tr, source_label.to_string()));
                        }
                        Err(e) => {
                            warn!("Rejected {} ({}): {}", source_label, cap_file.display(), e);
                            tokio::fs::remove_file(&cap_file).await.ok();
                            last_err = e;
                            // Rejecting a caption track (too sparse / <80% / music-only) is definitive; don't retry client fallbacks.
                            break;
                        }
                    }
                }
            }
            Ok(Ok(out)) => {
                let stderr = String::from_utf8_lossy(&out.stderr);
                last_err = anyhow::anyhow!(
                    "yt-dlp subtitles failed: {}",
                    stderr.chars().take(200).collect::<String>()
                );
                let lower = stderr.to_lowercase();
                if lower.contains("429") || lower.contains("not a bot") || lower.contains("sign in")
                {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            }
            Ok(Err(e)) => {
                last_err = anyhow::anyhow!("yt-dlp subtitles spawn error: {}", e);
            }
            Err(_) => {
                last_err = anyhow::anyhow!("yt-dlp subtitles timed out after 45s");
            }
        }
    }

    tokio::fs::remove_dir_all(&sub_dir).await.ok();
    if let Some(cp) = &cookies_path {
        tokio::fs::remove_file(cp).await.ok();
    }
    Err(last_err)
}
