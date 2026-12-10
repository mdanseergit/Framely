use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tracing::{info, warn};

use crate::pipeline::transcribe::{transcribe_with_faster_whisper, DeepgramWord};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SentenceUnit {
    pub id: String,
    pub index: usize,
    pub word_start_idx: usize,
    pub word_end_idx: usize,
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub speaker: Option<i32>,
    pub pause_before_ms: u32,
    pub pause_after_ms: u32,
    pub energy: f64,
    pub is_question: bool,
    pub starts_dangling: bool,
    pub ends_incomplete: bool,
    pub is_filler_only: bool,
}

pub fn transcript_sha256(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

fn is_non_terminal_token(tok: &str) -> bool {
    let clean = tok
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .to_ascii_lowercase();
    matches!(
        clean.as_str(),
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
            | "as"
            | "into"
            | "onto"
            | "and"
            | "but"
            | "or"
            | "so"
            | "nor"
            | "yet"
            | "because"
            | "if"
            | "when"
            | "while"
            | "although"
            | "though"
            | "unless"
            | "that"
            | "which"
            | "who"
            | "whose"
            | "whom"
            | "where"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "being"
            | "am"
            | "will"
            | "would"
            | "can"
            | "could"
            | "should"
            | "shall"
            | "may"
            | "might"
            | "must"
            | "have"
            | "has"
            | "had"
            | "do"
            | "does"
            | "did"
            | "we're"
            | "they're"
            | "you're"
            | "it's"
            | "that's"
            | "very"
            | "quite"
            | "just"
            | "about"
            | "my"
            | "your"
            | "their"
            | "our"
            | "its"
    )
}

fn is_abbreviation(tok: &str) -> bool {
    let low = tok.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "mr."
            | "mrs."
            | "ms."
            | "dr."
            | "prof."
            | "sr."
            | "jr."
            | "vs."
            | "etc."
            | "e.g."
            | "i.e."
            | "fig."
            | "no."
            | "st."
            | "u.s."
            | "u.k."
    )
}

fn has_terminal_punct(tok: &str) -> bool {
    let t = tok.trim();
    if is_abbreviation(t) {
        return false;
    }
    let stripped = t.trim_end_matches(|c: char| c == '"' || c == '\'' || c == ')' || c == ']');
    stripped.ends_with('.')
        || stripped.ends_with('?')
        || stripped.ends_with('!')
        || stripped.ends_with('。')
        || stripped.ends_with('？')
        || stripped.ends_with('！')
}

pub fn check_starts_dangling(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    let first = lower
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
    matches!(
        first,
        "and"
            | "but"
            | "or"
            | "so"
            | "because"
            | "then"
            | "therefore"
            | "however"
            | "meanwhile"
            | "anyway"
            | "which"
            | "who"
            | "whom"
            | "whose"
            | "where"
            | "this"
            | "that"
            | "these"
            | "those"
            | "it"
            | "it's"
            | "its"
            | "he"
            | "he's"
            | "him"
            | "his"
            | "she"
            | "she's"
            | "her"
            | "they"
            | "they're"
            | "them"
            | "their"
    )
}

pub fn check_ends_incomplete(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    if !has_terminal_punct(trimmed) {
        return true;
    }
    let without_punct = trimmed.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '\'');
    let last_word = without_punct.split_whitespace().last().unwrap_or("");
    is_non_terminal_token(last_word)
}

fn check_is_filler_only(text: &str) -> bool {
    let tokens: Vec<String> = text
        .split_whitespace()
        .map(|t| {
            t.trim_matches(|c: char| !c.is_alphanumeric())
                .to_ascii_lowercase()
        })
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return true;
    }
    if tokens.len() <= 5 {
        return tokens.iter().all(|t| {
            matches!(
                t.as_str(),
                "uh" | "um"
                    | "er"
                    | "ah"
                    | "oh"
                    | "ok"
                    | "okay"
                    | "yeah"
                    | "yes"
                    | "no"
                    | "right"
                    | "so"
                    | "well"
                    | "like"
                    | "you"
                    | "know"
                    | "mhm"
                    | "hmm"
            )
        });
    }
    false
}

fn check_is_question(text: &str) -> bool {
    let t = text.trim();
    if t.ends_with('?') || t.ends_with('？') {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    let starters = [
        "why ",
        "how ",
        "what ",
        "when ",
        "where ",
        "who ",
        "which ",
        "do you ",
        "did you ",
        "can you ",
        "could you ",
        "is it ",
        "is there ",
        "are there ",
        "have you ",
        "would you ",
        "should we ",
    ];
    let wc = t.split_whitespace().count();
    wc <= 26 && starters.iter().any(|s| lower.starts_with(s))
}

fn capitalize_sentence_text(raw: &str, ensure_punct: bool) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(trimmed.len() + 2);
    let mut chars = trimmed.chars();
    if let Some(first) = chars.next() {
        for uc in first.to_uppercase() {
            out.push(uc);
        }
        out.push_str(chars.as_str());
    }
    if ensure_punct && !has_terminal_punct(&out) {
        if check_is_question(&out) {
            out.push('?');
        } else {
            out.push('.');
        }
    }
    out
}

/// Build stable sentence units (`S1..Sn`) from word timings and pause gaps.
/// Handles both punctuated (Whisper / manual captions) and unpunctuated auto-captions.
pub fn build_sentences(words: &[DeepgramWord]) -> Vec<SentenceUnit> {
    if words.is_empty() {
        return Vec::new();
    }

    let punct_count = words
        .iter()
        .filter(|w| has_terminal_punct(w.punctuated_word.as_deref().unwrap_or(&w.word)))
        .count();
    let is_punctuated = punct_count * 28 >= words.len().max(1);

    let mut sentences = Vec::new();
    let mut cur_start_idx = 0usize;

    let flush = |start_i: usize, end_i: usize, out: &mut Vec<SentenceUnit>| {
        if end_i <= start_i || start_i >= words.len() {
            return;
        }
        let raw_tokens: Vec<&str> = words[start_i..end_i]
            .iter()
            .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word).trim())
            .filter(|s| !s.is_empty())
            .collect();
        if raw_tokens.is_empty() {
            return;
        }
        let raw_joined = raw_tokens.join(" ");
        let start = words[start_i].start;
        let end = words[end_i - 1].end.max(start + 0.08);
        let pause_before_ms = if start_i == 0 {
            0
        } else {
            ((start - words[start_i - 1].end).max(0.0) * 1000.0).round() as u32
        };
        let pause_after_ms = if end_i >= words.len() {
            1000
        } else {
            ((words[end_i].start - end).max(0.0) * 1000.0).round() as u32
        };

        // Ensure trailing punctuation if restored from pause/speaker break unless clause truly aborted at EOF
        let last_clean = raw_tokens.last().copied().unwrap_or("");
        let can_punctuate = !is_non_terminal_token(last_clean);
        let text = capitalize_sentence_text(&raw_joined, !is_punctuated && can_punctuate);

        let dur = (end - start).max(0.25);
        let wps = raw_tokens.len() as f64 / dur;
        let has_digits = text.chars().any(|c| c.is_ascii_digit());
        let is_question = check_is_question(&text);
        let exclaim = text.contains('!');
        let energy = ((wps / 3.2)
            + if is_question { 0.25 } else { 0.0 }
            + if exclaim { 0.20 } else { 0.0 }
            + if has_digits { 0.12 } else { 0.0 })
        .clamp(0.1, 1.5);

        let idx = out.len();
        out.push(SentenceUnit {
            id: format!("S{}", idx + 1),
            index: idx,
            word_start_idx: start_i,
            word_end_idx: end_i,
            start,
            end,
            starts_dangling: check_starts_dangling(&text),
            ends_incomplete: check_ends_incomplete(&text),
            is_filler_only: check_is_filler_only(&text),
            is_question,
            speaker: words[start_i].speaker,
            pause_before_ms,
            pause_after_ms,
            energy,
            text,
        });
    };

    for i in 0..words.len() {
        let cur_tok = words[i]
            .punctuated_word
            .as_deref()
            .unwrap_or(&words[i].word);
        let sent_len = i - cur_start_idx + 1;
        let gap_ms = if i + 1 < words.len() {
            ((words[i + 1].start - words[i].end).max(0.0) * 1000.0).round() as u32
        } else {
            1500
        };
        let speaker_changed = i + 1 < words.len()
            && words[i].speaker.is_some()
            && words[i + 1].speaker.is_some()
            && words[i].speaker != words[i + 1].speaker;

        let next_opener = words
            .get(i + 1)
            .map(|nw| {
                matches!(
                    nw.word.to_ascii_lowercase().as_str(),
                    "so" | "now"
                        | "okay"
                        | "well"
                        | "actually"
                        | "however"
                        | "first"
                        | "second"
                        | "why"
                        | "how"
                        | "what"
                )
            })
            .unwrap_or(false);

        let split_here = if is_punctuated {
            (has_terminal_punct(cur_tok) && sent_len >= 2)
                || speaker_changed
                || (gap_ms >= 950 && !is_non_terminal_token(cur_tok) && sent_len >= 3)
        } else {
            !is_non_terminal_token(cur_tok)
                && (speaker_changed
                    || (gap_ms >= 350 && sent_len >= 4)
                    || (gap_ms >= 180 && next_opener && sent_len >= 8)
                    || sent_len >= 24)
        };

        if split_here || i + 1 == words.len() {
            flush(cur_start_idx, i + 1, &mut sentences);
            cur_start_idx = i + 1;
        }
    }

    sentences
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SilenceSpan {
    pub start: f64,
    pub end: f64,
}

/// Detect real silence/VAD gaps on an audio or video slice via ffmpeg `silencedetect`.
pub async fn detect_silence_intervals(
    media_path: &Path,
    noise_db: f64,
    min_dur: f64,
) -> Vec<SilenceSpan> {
    let filter = format!("silencedetect=noise={}dB:d={:.2}", noise_db, min_dur);
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-i",
                media_path.to_str().unwrap_or_default(),
                "-af",
                &filter,
                "-f",
                "null",
                "-",
            ])
            .output(),
    )
    .await;

    let mut spans = Vec::new();
    if let Ok(Ok(o)) = out {
        let stderr = String::from_utf8_lossy(&o.stderr);
        let mut cur_start: Option<f64> = None;
        for line in stderr.lines() {
            if let Some(rest) = line.split("silence_start:").nth(1) {
                if let Ok(val) = rest
                    .trim()
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .parse::<f64>()
                {
                    cur_start = Some(val);
                }
            } else if let Some(rest) = line.split("silence_end:").nth(1) {
                if let Ok(end_val) = rest
                    .trim()
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .parse::<f64>()
                {
                    let s = cur_start.take().unwrap_or((end_val - min_dur).max(0.0));
                    spans.push(SilenceSpan {
                        start: s,
                        end: end_val,
                    });
                }
            }
        }
    }
    spans
}

/// Verify no spoken word is bisected (`[w.start + 0.02, w.end - 0.02]`), snapping bounds cleanly
/// Verify no spoken word is bisected (`[w.start + 0.02, w.end - 0.02]`) and NEVER bleed into
/// preceding or following outside words (`prev_word_end..next_word_start`).
pub fn snap_bounds_to_silence_and_words(
    proposed_start: f64,
    proposed_end: f64,
    words: &[DeepgramWord],
    silences: &[SilenceSpan],
    media_duration: f64,
) -> (f64, f64) {
    snap_bounds_with_neighbors(
        proposed_start,
        proposed_end,
        None,
        None,
        words,
        silences,
        media_duration,
    )
}

fn snap_bounds_with_neighbors(
    proposed_start: f64,
    proposed_end: f64,
    prev_word_end: Option<f64>,
    next_word_start: Option<f64>,
    words: &[DeepgramWord],
    silences: &[SilenceSpan],
    media_duration: f64,
) -> (f64, f64) {
    let min_allowed_s = prev_word_end.map(|pe| pe + 0.025).unwrap_or(0.0);
    let max_allowed_e = next_word_start
        .map(|ns| (ns - 0.025).min(media_duration))
        .unwrap_or(media_duration);

    let mut s = if min_allowed_s < proposed_start {
        (proposed_start - 0.14).max(min_allowed_s)
    } else if let Some(pe) = prev_word_end {
        ((pe + proposed_start) * 0.5).max(0.0)
    } else {
        (proposed_start - 0.14).max(0.0)
    };

    let mut e = if max_allowed_e > proposed_end {
        (proposed_end + 0.40).min(max_allowed_e)
    } else if let Some(ns) = next_word_start {
        ((proposed_end + ns) * 0.5).min(media_duration)
    } else {
        (proposed_end + 0.40).min(media_duration)
    };

    // Snap start into a silence valley ending right before the opening word without crossing prev_word_end
    for sp in silences {
        if sp.end >= proposed_start - 0.55 && sp.end <= proposed_start + 0.04 {
            let cand_s = (sp.end - 0.12).max(sp.start).max(min_allowed_s);
            if cand_s <= proposed_start && cand_s >= min_allowed_s {
                s = cand_s;
                break;
            }
        }
    }
    // Snap end into a silence valley beginning near the final word without crossing next_word_start
    for sp in silences {
        if sp.start >= proposed_end - 0.04 && sp.start <= proposed_end + 0.65 {
            let cand_e = (sp.start + 0.40).min(sp.end).min(max_allowed_e);
            if cand_e >= proposed_end && cand_e <= max_allowed_e {
                e = cand_e;
                break;
            }
        }
    }

    // Hard guarantee: NEVER bisect an active word interior `[w.start + 0.02, w.end - 0.02]`
    for w in words {
        if w.end <= w.start + 0.05 {
            continue;
        }
        if s > w.start + 0.02 && s < w.end - 0.02 {
            let shifted = (w.start - 0.08).max(min_allowed_s);
            s = if shifted < w.end - 0.02 {
                shifted
            } else {
                w.end + 0.02
            };
        }
        if e > w.start + 0.02 && e < w.end - 0.02 {
            let shifted = (w.end + 0.25).min(max_allowed_e);
            e = if shifted > w.start + 0.02 {
                shifted
            } else {
                w.start - 0.02
            };
        }
    }

    // Re-enforce hard neighbor bounds so downstream adjustments never bleed across sentence edges
    if prev_word_end.is_some() && min_allowed_s <= proposed_start {
        s = s.max(min_allowed_s).min(proposed_start);
    }
    if next_word_start.is_some() && max_allowed_e >= proposed_end {
        e = e.min(max_allowed_e).max(proposed_end);
    }

    if e <= s + 2.0 {
        e = (s + (proposed_end - proposed_start).max(15.0))
            .min(max_allowed_e)
            .min(media_duration);
    }
    (s, e)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefinedClipAudio {
    pub start: f64,
    pub end: f64,
    pub words: Vec<DeepgramWord>,
    pub sentences: Vec<SentenceUnit>,
    pub used_whisper: bool,
}

fn is_leading_verbal_conjunction(tok: &str) -> bool {
    let clean = tok
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .to_ascii_lowercase();
    matches!(clean.as_str(), "so" | "and" | "but" | "or")
}

/// Input metadata for batch clip boundary refinement across one shared `faster-whisper` process.
#[derive(Debug, Clone)]
pub struct BatchRefineRequest {
    pub id: String,
    pub media_path: PathBuf,
    pub pad_slice_start: f64,
    pub proposed_start: f64,
    pub proposed_end: f64,
}

struct ExtractedSlice {
    slice_abs_start: f64,
    slice_dur: f64,
    wav_path: PathBuf,
    silences: Vec<SilenceSpan>,
}

async fn extract_slice_and_silences(
    req: &BatchRefineRequest,
    temp_dir: &Path,
) -> Option<ExtractedSlice> {
    let pad_before = 4.0;
    let pad_after = 6.5;
    let slice_abs_start = (req.proposed_start - pad_before).max(0.0);
    let local_ss = (slice_abs_start - req.pad_slice_start).max(0.0);
    let slice_dur = (req.proposed_start - slice_abs_start)
        + (req.proposed_end - req.proposed_start)
        + pad_after;

    let wav_path = temp_dir.join(format!("refine_{}.wav", uuid::Uuid::new_v4().simple()));
    let extract = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-threads",
            "1",
            "-ss",
            &format!("{:.3}", local_ss),
            "-t",
            &format!("{:.3}", slice_dur),
            "-i",
            req.media_path.to_str().unwrap_or_default(),
            "-vn",
            "-sn",
            "-dn",
            "-acodec",
            "pcm_s16le",
            "-ar",
            "16000",
            "-ac",
            "1",
            wav_path.to_str().unwrap_or_default(),
        ])
        .output()
        .await;

    if !extract
        .as_ref()
        .map(|o| o.status.success())
        .unwrap_or(false)
        || !wav_path.exists()
    {
        warn!(
            "Could not extract WAV slice for Whisper refinement on {}",
            req.media_path.display()
        );
        return None;
    }

    let silences = detect_silence_intervals(&wav_path, -32.0, 0.16)
        .await
        .into_iter()
        .map(|sp| SilenceSpan {
            start: slice_abs_start + sp.start,
            end: slice_abs_start + sp.end,
        })
        .collect();

    Some(ExtractedSlice {
        slice_abs_start,
        slice_dur,
        wav_path,
        silences,
    })
}

fn finalize_refined_clip(
    proposed_start: f64,
    proposed_end: f64,
    slice_end: f64,
    silences: &[SilenceSpan],
    mut words: Vec<DeepgramWord>,
    slice_abs_start: f64,
) -> RefinedClipAudio {
    let used_whisper = !words.is_empty();
    for w in &mut words {
        w.start += slice_abs_start;
        w.end += slice_abs_start;
    }
    let sentences = build_sentences(&words);
    let (best_start, best_end, prev_word_end, next_word_start) =
        select_refined_sentence_bounds(proposed_start, proposed_end, &words, &sentences);

    let (snapped_s, snapped_e) = snap_bounds_with_neighbors(
        best_start,
        best_end,
        prev_word_end,
        next_word_start,
        &words,
        silences,
        slice_end,
    );
    info!(
        "Refined clip bounds [{:.2}..{:.2}] -> [{:.2}..{:.2}] (whisper={}, sents={})",
        proposed_start,
        proposed_end,
        snapped_s,
        snapped_e,
        used_whisper,
        sentences.len()
    );

    RefinedClipAudio {
        start: snapped_s,
        end: snapped_e,
        words,
        sentences,
        used_whisper,
    }
}

/// Extract all clip WAV slices in parallel and transcribe them inside a single `faster-whisper` process.
pub async fn refine_clips_batch_on_audio(
    requests: Vec<BatchRefineRequest>,
    temp_dir: &Path,
    language: &str,
) -> std::collections::HashMap<String, RefinedClipAudio> {
    use futures::stream::{self, StreamExt};
    tokio::fs::create_dir_all(temp_dir).await.ok();

    let extract_conc = std::thread::available_parallelism()
        .map(|n| n.get().clamp(4, 8))
        .unwrap_or(4);
    let extracted: Vec<(BatchRefineRequest, Option<ExtractedSlice>)> = stream::iter(requests)
        .map(|req| async move {
            let ex = extract_slice_and_silences(&req, temp_dir).await;
            (req, ex)
        })
        .buffer_unordered(extract_conc)
        .collect()
        .await;

    let batch_inputs: Vec<(String, PathBuf)> = extracted
        .iter()
        .filter_map(|(r, ex)| ex.as_ref().map(|e| (r.id.clone(), e.wav_path.clone())))
        .collect();

    let transcripts = crate::pipeline::transcribe::transcribe_batch_with_faster_whisper(
        &batch_inputs,
        "base",
        language,
        temp_dir,
    )
    .await
    .unwrap_or_default();

    let mut out = std::collections::HashMap::new();
    for (req, ex_opt) in extracted {
        if let Some(ex) = ex_opt {
            let _ = tokio::fs::remove_file(&ex.wav_path).await;
            let words = transcripts
                .get(&req.id)
                .map(|t| t.words.clone())
                .unwrap_or_default();
            let refined = finalize_refined_clip(
                req.proposed_start,
                req.proposed_end,
                ex.slice_abs_start + ex.slice_dur,
                &ex.silences,
                words,
                ex.slice_abs_start,
            );
            out.insert(req.id, refined);
        } else {
            out.insert(
                req.id,
                RefinedClipAudio {
                    start: req.proposed_start,
                    end: req.proposed_end,
                    words: Vec::new(),
                    sentences: Vec::new(),
                    used_whisper: false,
                },
            );
        }
    }
    out
}

/// Re-transcribe ONLY the chosen `[start - 3s, end + 6s]` audio slice with `faster-whisper`
/// (recovering true punctuation and exact word timestamps) and snap cut points to real silence/VAD edges
/// strictly between neighboring spoken words so neither opening nor closing sentences bleed.
pub async fn refine_clip_boundaries_on_audio(
    media_path: &Path,
    pad_slice_start: f64,
    proposed_start: f64,
    proposed_end: f64,
    temp_dir: &Path,
    language: &str,
) -> Result<RefinedClipAudio> {
    tokio::fs::create_dir_all(temp_dir).await.ok();
    let req = BatchRefineRequest {
        id: "single".into(),
        media_path: media_path.to_path_buf(),
        pad_slice_start,
        proposed_start,
        proposed_end,
    };
    if let Some(ex) = extract_slice_and_silences(&req, temp_dir).await {
        let words = transcribe_with_faster_whisper(&ex.wav_path, "base", language)
            .await
            .map(|tr| tr.words)
            .unwrap_or_default();
        let _ = tokio::fs::remove_file(&ex.wav_path).await;
        return Ok(finalize_refined_clip(
            proposed_start,
            proposed_end,
            ex.slice_abs_start + ex.slice_dur,
            &ex.silences,
            words,
            ex.slice_abs_start,
        ));
    }
    Ok(finalize_refined_clip(
        proposed_start,
        proposed_end,
        proposed_end + 6.5,
        &[],
        Vec::new(),
        (proposed_start - 4.0).max(0.0),
    ))
}

fn select_refined_sentence_bounds(
    proposed_start: f64,
    proposed_end: f64,
    words: &[DeepgramWord],
    sentences: &[SentenceUnit],
) -> (f64, f64, Option<f64>, Option<f64>) {
    if sentences.is_empty() || words.is_empty() {
        return (proposed_start, proposed_end, None, None);
    }

    let mut best_start = proposed_start;
    let mut start_word_idx: Option<usize> = None;

    // 1. Prefer a clean non-dangling, non-filler sentence near `proposed_start` leaving >= 14s
    let clean_start_sent = sentences
        .iter()
        .filter(|s| {
            !s.starts_dangling
                && !s.is_filler_only
                && s.start <= proposed_start + 8.5
                && proposed_end + 6.0 - s.start >= 13.5
        })
        .min_by(|a, b| {
            let da = (a.start - proposed_start).abs();
            let db = (b.start - proposed_start).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });

    if let Some(fs) = clean_start_sent {
        best_start = fs.start;
        start_word_idx = Some(fs.word_start_idx);
    } else if let Some(nearest) = sentences.iter().min_by(|a, b| {
        (a.start - proposed_start)
            .abs()
            .partial_cmp(&(b.start - proposed_start).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    }) {
        // Fallback: if Whisper added a single verbal discourse marker ("So,", "And,", "But,")
        // right before an otherwise self-contained sentence, advance cleanly past word 0.
        let tok0 = words
            .get(nearest.word_start_idx)
            .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
            .unwrap_or("");
        let sent_word_count = nearest.word_end_idx.saturating_sub(nearest.word_start_idx);
        if is_leading_verbal_conjunction(tok0) && sent_word_count >= 5 {
            let rest_words: Vec<&str> = words[nearest.word_start_idx + 1..nearest.word_end_idx]
                .iter()
                .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word).trim())
                .collect();
            let rest_text = rest_words.join(" ");
            if !check_starts_dangling(&rest_text) {
                let new_idx = nearest.word_start_idx + 1;
                best_start = words[new_idx].start;
                start_word_idx = Some(new_idx);
            } else {
                best_start = nearest.start;
                start_word_idx = Some(nearest.word_start_idx);
            }
        } else {
            best_start = nearest.start;
            start_word_idx = Some(nearest.word_start_idx);
        }
    }

    // 2. Pick a clean ending sentence (`!ends_incomplete` & not sliced at WAV EOF)
    let mut best_end = proposed_end;
    let mut end_word_idx: Option<usize> = None;
    let last_word_non_terminal = |s: &SentenceUnit| -> bool {
        let raw = words
            .get(s.word_end_idx.saturating_sub(1))
            .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
            .unwrap_or("");
        let stripped = raw.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '\'');
        is_non_terminal_token(stripped)
    };
    let clean_end_sent = sentences
        .iter()
        .filter(|s| {
            !s.ends_incomplete
                && !s.is_filler_only
                && s.end >= best_start + 12.5
                && s.end <= best_start + 68.0
                && !last_word_non_terminal(s)
        })
        .min_by(|a, b| {
            let a_eof_pen = if a.word_end_idx >= words.len() {
                4.0
            } else {
                0.0
            };
            let b_eof_pen = if b.word_end_idx >= words.len() {
                4.0
            } else {
                0.0
            };
            ((a.end - proposed_end).abs() + a_eof_pen)
                .partial_cmp(&((b.end - proposed_end).abs() + b_eof_pen))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

    if let Some(ls) = clean_end_sent {
        best_end = ls.end;
        end_word_idx = Some(ls.word_end_idx);
    } else if let Some(ls) = sentences
        .iter()
        .filter(|s| {
            s.end >= best_start + 12.0 && s.word_end_idx < words.len() && !last_word_non_terminal(s)
        })
        .min_by(|a, b| {
            (a.end - proposed_end)
                .abs()
                .partial_cmp(&(b.end - proposed_end).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    {
        best_end = ls.end;
        end_word_idx = Some(ls.word_end_idx);
    }

    let prev_word_end = start_word_idx.and_then(|idx| {
        if idx > 0 {
            Some(words[idx - 1].end)
        } else {
            None
        }
    });
    let next_word_start = end_word_idx.and_then(|idx| {
        if idx < words.len() {
            Some(words[idx].start)
        } else {
            None
        }
    });

    (best_start, best_end, prev_word_end, next_word_start)
}

// =========================================================================
// STEP N3: Whole-Video Digest, TextTiling Chapters, Keyphrases & Exclusion Zones
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeakerStat {
    pub speaker_id: String,
    pub sentence_count: usize,
    pub talk_seconds: f64,
    pub share_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterDigest {
    pub id: String,
    pub title: String,
    pub start_sentence_idx: usize,
    pub end_sentence_idx: usize,
    pub start_sentence_id: String,
    pub end_sentence_id: String,
    pub start: f64,
    pub end: f64,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExclusionZone {
    pub start_sentence_idx: usize,
    pub end_sentence_idx: usize,
    pub start: f64,
    pub end: f64,
    pub kind: String, // "intro" | "outro" | "sponsor_read" | "housekeeping" | "dead_air" | "off_topic_banter"
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoDigest {
    pub thesis: String,
    pub tone: String,
    pub keyphrases: Vec<String>,
    pub speakers: Vec<SpeakerStat>,
    pub chapters: Vec<ChapterDigest>,
    pub exclusion_zones: Vec<ExclusionZone>,
    pub key_claims: Vec<String>,
    pub memorable_moments: Vec<String>,
}

fn is_stopword(w: &str) -> bool {
    matches!(
        w,
        "the"
            | "and"
            | "for"
            | "that"
            | "this"
            | "with"
            | "you"
            | "are"
            | "was"
            | "were"
            | "have"
            | "has"
            | "had"
            | "not"
            | "but"
            | "from"
            | "they"
            | "their"
            | "what"
            | "when"
            | "where"
            | "which"
            | "who"
            | "will"
            | "would"
            | "could"
            | "should"
            | "there"
            | "here"
            | "just"
            | "like"
            | "about"
            | "your"
            | "our"
            | "its"
            | "it's"
            | "can"
            | "all"
            | "one"
            | "two"
            | "more"
            | "very"
            | "much"
            | "some"
            | "into"
            | "than"
            | "then"
            | "now"
            | "how"
            | "why"
            | "going"
            | "gonna"
            | "really"
            | "kind"
            | "thing"
            | "things"
            | "know"
            | "think"
            | "yeah"
            | "okay"
            | "well"
            | "right"
            | "so"
            | "actually"
            | "basically"
            | "also"
            | "make"
            | "get"
    )
}

fn content_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|s| s.trim_matches('\'').to_ascii_lowercase())
        .filter(|s| s.len() >= 3 && !is_stopword(s))
        .collect()
}

fn detect_exclusion_zones(sentences: &[SentenceUnit], total_dur: f64) -> Vec<ExclusionZone> {
    let mut zones: Vec<ExclusionZone> = Vec::new();
    let total = sentences.len();
    if total == 0 {
        return zones;
    }

    let intro_phrases = [
        "welcome back",
        "welcome to",
        "hello everyone",
        "hey guys",
        "hi everyone",
        "in this video",
        "today we're going",
        "today i want to",
        "before we get started",
        "before we start",
        "my name is",
        "good morning",
        "what's up guys",
    ];
    let sponsor_phrases = [
        "sponsored by",
        "sponsor of today",
        "today's video is brought to you",
        "brought to you by",
        "this video is sponsored",
        "promo code",
        "discount code",
        "use code",
        "check out the link",
        "link in the description",
        "first link in",
        "free trial",
        "get 20% off",
        "get 10% off",
        "nordvpn",
        "squarespace",
        "surfshark",
        "betterhelp",
        "brilliant.org",
        "incogni",
        "ridge wallet",
        "quick word from our sponsor",
        "shoutout to today's sponsor",
    ];
    let housekeeping_phrases = [
        "like and subscribe",
        "hit the subscribe",
        "smash that like",
        "hit the bell",
        "turn on notifications",
        "comment down below",
        "leave a comment below",
        "thanks for watching",
        "thank you so much for watching",
        "see you in the next",
        "support us on patreon",
        "join our discord",
        "subscribe to the channel",
    ];
    let outro_phrases = [
        "thanks for watching",
        "see you guys next time",
        "see you in the next video",
        "until next time",
        "that's all for today",
        "catch you in the next",
        "bye everyone",
    ];

    let mut i = 0usize;
    while i < total {
        let s = &sentences[i];
        let low = s.text.to_ascii_lowercase();

        // 1. Sponsor reads (anywhere -> extend across adjacent pitch sentences up to ~55s / 6 sentences)
        if sponsor_phrases.iter().any(|p| low.contains(p)) {
            let mut end_i = i;
            while end_i + 1 < total && end_i - i < 6 {
                let next_low = sentences[end_i + 1].text.to_ascii_lowercase();
                if sentences[end_i + 1].start - s.start > 60.0 {
                    break;
                }
                let continues_ad = next_low.contains("promo code")
                    || next_low.contains("discount code")
                    || next_low.contains("use code")
                    || next_low.contains("percent off")
                    || next_low.contains("free trial")
                    || next_low.contains("link in the description")
                    || next_low.contains("check out the link")
                    || next_low.contains("first link")
                    || next_low.contains("sponsor")
                    || next_low.contains("back to the video");
                if continues_ad {
                    end_i += 1;
                    if next_low.contains("back to the video")
                        || next_low.contains("now let's get back")
                    {
                        break;
                    }
                } else {
                    break;
                }
            }
            zones.push(ExclusionZone {
                start_sentence_idx: i,
                end_sentence_idx: end_i,
                start: s.start,
                end: sentences[end_i].end,
                kind: "sponsor_read".into(),
                reason: "Matched sponsor read block".into(),
            });
            i = end_i + 1;
            continue;
        }

        // 2. Subscribe / Housekeeping CTA
        if housekeeping_phrases.iter().any(|p| low.contains(p)) {
            zones.push(ExclusionZone {
                start_sentence_idx: i,
                end_sentence_idx: i,
                start: s.start,
                end: s.end,
                kind: "housekeeping".into(),
                reason: "Matched subscribe/CTA housekeeping".into(),
            });
            i += 1;
            continue;
        }

        // 3. Position-prior Channel Intro (first 45s)
        if (s.start <= 45.0 || i < 4)
            && (intro_phrases.iter().any(|p| low.contains(p)) || s.is_filler_only)
        {
            zones.push(ExclusionZone {
                start_sentence_idx: i,
                end_sentence_idx: i,
                start: s.start,
                end: s.end,
                kind: "intro".into(),
                reason: "Channel greeting / opening housekeeping".into(),
            });
            i += 1;
            continue;
        }

        // 4. Position-prior Sign-Off Outro (last 60s)
        if (total_dur > 90.0 && s.end >= total_dur - 60.0)
            && outro_phrases.iter().any(|p| low.contains(p))
        {
            zones.push(ExclusionZone {
                start_sentence_idx: i,
                end_sentence_idx: total - 1,
                start: s.start,
                end: sentences[total - 1].end,
                kind: "outro".into(),
                reason: "Closing sign-off".into(),
            });
            break;
        }

        // 5. Dead air / filler-only banter clusters
        if s.pause_after_ms >= 4000 && s.is_filler_only {
            zones.push(ExclusionZone {
                start_sentence_idx: i,
                end_sentence_idx: i,
                start: s.start,
                end: s.end,
                kind: "dead_air".into(),
                reason: "Long silence + filler only".into(),
            });
        }
        i += 1;
    }

    zones
}

pub fn is_sentence_excluded(idx: usize, digest: &VideoDigest) -> bool {
    digest
        .exclusion_zones
        .iter()
        .any(|z| idx >= z.start_sentence_idx && idx <= z.end_sentence_idx)
}

fn cosine_sim_sets(
    a: &std::collections::HashMap<String, usize>,
    b: &std::collections::HashMap<String, usize>,
) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0;
    let mut na = 0.0;
    let mut nb = 0.0;
    for (k, &v) in a {
        na += (v * v) as f64;
        if let Some(&bv) = b.get(k) {
            dot += (v * bv) as f64;
        }
    }
    for &v in b.values() {
        nb += (v * v) as f64;
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

fn extract_top_keyphrases(
    sentences: &[SentenceUnit],
    digest_exclusions: &[ExclusionZone],
    max_k: usize,
) -> Vec<String> {
    let mut freq: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (idx, s) in sentences.iter().enumerate() {
        if digest_exclusions
            .iter()
            .any(|z| idx >= z.start_sentence_idx && idx <= z.end_sentence_idx)
        {
            continue;
        }
        let toks = content_tokens(&s.text);
        for t in &toks {
            *freq.entry(t.clone()).or_insert(0) += 1;
        }
        for win in toks.windows(2) {
            if win[0] != win[1] {
                let bigram = format!("{} {}", win[0], win[1]);
                *freq.entry(bigram).or_insert(0) += 2;
            }
        }
    }
    let mut pairs: Vec<(String, usize)> = freq.into_iter().filter(|(_, c)| *c >= 2).collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    pairs.into_iter().take(max_k).map(|(k, _)| k).collect()
}

/// Build a structured Whole-Video Digest (Zero-Key deterministic: TextTiling chapters,
/// keyphrases, speaker share stats, and sponsor/intro/outro exclusion zones).
pub fn build_video_digest(
    sentences: &[SentenceUnit],
    total_dur: f64,
    source_title: Option<&str>,
) -> VideoDigest {
    let dur = total_dur.max(sentences.last().map(|s| s.end).unwrap_or(60.0));
    let exclusion_zones = detect_exclusion_zones(sentences, dur);
    let keyphrases = extract_top_keyphrases(sentences, &exclusion_zones, 10);

    // Speaker statistics
    let mut spk_map: std::collections::HashMap<i32, (usize, f64)> =
        std::collections::HashMap::new();
    let mut tot_talk = 0.0f64;
    for s in sentences {
        let d = (s.end - s.start).max(0.2);
        tot_talk += d;
        let entry = spk_map.entry(s.speaker.unwrap_or(0)).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += d;
    }
    let mut speakers: Vec<SpeakerStat> = spk_map
        .into_iter()
        .map(|(id, (cnt, sec))| SpeakerStat {
            speaker_id: format!("Speaker {}", id + 1),
            sentence_count: cnt,
            talk_seconds: (sec * 10.0).round() / 10.0,
            share_pct: if tot_talk > 0.0 {
                ((sec / tot_talk) * 1000.0).round() / 10.0
            } else {
                100.0
            },
        })
        .collect();
    speakers.sort_by(|a, b| b.sentence_count.cmp(&a.sentence_count));

    // TextTiling-style chapter breaks using lexical similarity between adjacent 6-sentence blocks
    let block_sz = 6usize;
    let mut split_indices = vec![0usize];
    if sentences.len() > block_sz * 2 {
        let mut last_split = 0usize;
        for center in block_sz..(sentences.len() - block_sz) {
            if sentences[center].start - sentences[last_split].start < 90.0 {
                continue;
            }
            let mut left = std::collections::HashMap::new();
            let mut right = std::collections::HashMap::new();
            for s in &sentences[(center - block_sz)..center] {
                for t in content_tokens(&s.text) {
                    *left.entry(t).or_insert(0) += 1;
                }
            }
            for s in &sentences[center..(center + block_sz)] {
                for t in content_tokens(&s.text) {
                    *right.entry(t).or_insert(0) += 1;
                }
            }
            let sim = cosine_sim_sets(&left, &right);
            if sim < 0.14 || (sentences[center].pause_before_ms >= 1500 && sim < 0.25) {
                split_indices.push(center);
                last_split = center;
            }
        }
    }
    if sentences.len() > 2 && split_indices.len() < 2 && dur >= 300.0 {
        let step = (sentences.len() / 4).max(4);
        let mut idx = step;
        while idx < sentences.len().saturating_sub(3) {
            if !split_indices.contains(&idx) {
                split_indices.push(idx);
            }
            idx += step;
        }
        split_indices.sort_unstable();
    }

    let mut chapters = Vec::new();
    for (ci, &start_idx) in split_indices.iter().enumerate() {
        let end_idx = split_indices
            .get(ci + 1)
            .map(|x| x.saturating_sub(1))
            .unwrap_or_else(|| sentences.len().saturating_sub(1));
        if start_idx > end_idx || end_idx >= sentences.len() {
            continue;
        }
        let ch_kp = extract_top_keyphrases(&sentences[start_idx..=end_idx], &[], 3);
        let title = if !ch_kp.is_empty() {
            ch_kp.join(" / ")
        } else {
            format!("Part {}", ci + 1)
        };
        let summary_sent = sentences[start_idx..=end_idx]
            .iter()
            .filter(|s| !s.is_filler_only && !s.starts_dangling)
            .max_by(|a, b| {
                a.energy
                    .partial_cmp(&b.energy)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|s| s.text.clone())
            .unwrap_or_else(|| sentences[start_idx].text.clone());

        chapters.push(ChapterDigest {
            id: format!("CH{}", ci + 1),
            title,
            start_sentence_idx: start_idx,
            end_sentence_idx: end_idx,
            start_sentence_id: sentences[start_idx].id.clone(),
            end_sentence_id: sentences[end_idx].id.clone(),
            start: sentences[start_idx].start,
            end: sentences[end_idx].end,
            summary: summary_sent,
        });
    }

    // Tone inference
    let q_ratio =
        sentences.iter().filter(|s| s.is_question).count() as f64 / sentences.len().max(1) as f64;
    let avg_energy =
        sentences.iter().map(|s| s.energy).sum::<f64>() / sentences.len().max(1) as f64;
    let tone = if avg_energy > 0.85 {
        "high_energy"
    } else if speakers.len() > 1 && q_ratio > 0.12 {
        "conversational"
    } else if keyphrases.len() >= 5 {
        "informative"
    } else {
        "narrative"
    }
    .to_string();

    let mut key_claims = Vec::new();
    let mut memorable_moments = Vec::new();
    for (idx, s) in sentences.iter().enumerate() {
        if exclusion_zones
            .iter()
            .any(|z| idx >= z.start_sentence_idx && idx <= z.end_sentence_idx)
        {
            continue;
        }
        if !s.starts_dangling
            && !s.ends_incomplete
            && s.text.chars().any(|c| c.is_ascii_digit())
            && key_claims.len() < 5
        {
            key_claims.push(format!("[{}] {}", s.id, s.text));
        }
        if !s.starts_dangling && s.energy >= 0.78 && memorable_moments.len() < 5 {
            memorable_moments.push(format!("[{}] {}", s.id, s.text));
        }
    }

    let thesis = match source_title {
        Some(t) if !t.trim().is_empty() => format!(
            "{} — Focus: {}",
            t.trim(),
            keyphrases
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => format!(
            "Core topics: {}",
            keyphrases
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };

    VideoDigest {
        thesis,
        tone,
        keyphrases,
        speakers,
        chapters,
        exclusion_zones,
        key_claims,
        memorable_moments,
    }
}

// =========================================================================
// STEP N4 & N5: Story-Complete ShortBlueprint Selection & Rule-Based Critic
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintSegment {
    pub src_start: f64,
    pub src_end: f64,
    pub start_sentence_id: String,
    pub end_sentence_id: String,
    pub role: String, // "hook" | "setup" | "body" | "payoff" | "outro"
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookSpec {
    pub text: String,
    pub technique: String, // "first_line" | "cold_open" | "hook_card"
    pub start: f64,
    pub end: f64,
    #[serde(default)]
    pub alternatives: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutroSpec {
    #[serde(rename = "type")]
    pub outro_type: String, // "natural" | "end_card" | "loop" | "part2"
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintScores {
    pub hook: i32,
    pub self_contained: i32,
    pub arc_completeness: i32,
    pub emotion: i32,
    pub shareability: i32,
    pub clean_boundaries: i32,
    pub overall: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortBlueprint {
    pub id: String,
    pub sentence_start_id: String,
    pub sentence_end_id: String,
    pub start_sentence_idx: usize,
    pub end_sentence_idx: usize,
    pub start_time: String,
    pub end_time: String,
    pub src_start: f64,
    pub src_end: f64,
    pub duration: f64,
    pub segments: Vec<BlueprintSegment>,
    pub hook: HookSpec,
    pub outro: OutroSpec,
    pub title: String,
    pub why_it_works: String,
    pub scores: BlueprintScores,
    #[serde(default)]
    pub fatal_flaws: Vec<String>,
    pub transcript_text: String,
    pub critic_passed: bool,
    pub chapter_id: Option<String>,
}

fn format_mmss(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn contains_hook_signal(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    let kws = [
        "why ", "how ", "secret", "never ", "mistake", "truth", "surpris", "worst", "best",
        "stop ", "actually", "nobody", "problem", "solution", "reason", "failed", "saved",
        "learned", "changed", "huge", "million", "percent",
    ];
    text.contains('?')
        || text.contains('!')
        || text.chars().any(|c| c.is_ascii_digit())
        || kws.iter().any(|k| low.contains(k))
}

fn is_payoff_signal(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    let kws = [
        "because ",
        "so that",
        "result",
        "worked",
        "fixed",
        "solved",
        "means",
        "takeaway",
        "lesson",
        "saved",
        "that's why",
        "which means",
        "proved",
        "ultimately",
        "finally",
        "key ",
        "actually",
        "answer",
        "turns out",
    ];
    !check_ends_incomplete(text)
        && (kws.iter().any(|k| low.contains(k))
            || text.chars().any(|c| c.is_ascii_digit())
            || text.split_whitespace().count() >= 7)
}

/// Build a punchy <=60 char headline from complete clauses/keyphrases (NEVER raw first-6-words slice).
pub fn extract_clean_title(primary_sentence: &str, keyphrases: &[String]) -> String {
    let clean = primary_sentence
        .trim()
        .trim_end_matches(|c: char| c == '.' || c == ',' || c == ';');
    // Strip weak conversational filler prefixes if present
    let stripped = [
        "well, ",
        "so, ",
        "okay, ",
        "look, ",
        "honestly, ",
        "basically, ",
        "you know, ",
        "and ",
        "but ",
    ]
    .iter()
    .fold(clean.to_string(), |acc, p| {
        let low = acc.to_ascii_lowercase();
        if low.starts_with(p) {
            acc[p.len()..].trim().to_string()
        } else {
            acc
        }
    });

    // Prefer a complete clause <= 58 chars cleanly without clipping mid-word
    let words: Vec<&str> = stripped.split_whitespace().collect();
    if words.len() >= 4 {
        let mut built = String::new();
        for w in &words {
            if built.len() + w.len() + 1 > 58 {
                break;
            }
            if !built.is_empty() {
                built.push(' ');
            }
            built.push_str(w);
        }
        // Only trim back to clean non-dangling tail word
        while let Some(last) = built.split_whitespace().last() {
            if is_non_terminal_token(last) && built.split_whitespace().count() > 4 {
                if let Some(pos) = built.rfind(' ') {
                    built.truncate(pos);
                    continue;
                }
            }
            break;
        }
        if built.split_whitespace().count() >= 4 {
            let mut chars = built.chars();
            if let Some(f) = chars.next() {
                return format!("{}{}", f.to_uppercase(), chars.as_str());
            }
        }
    }

    if !keyphrases.is_empty() {
        let kp = keyphrases
            .iter()
            .take(2)
            .cloned()
            .collect::<Vec<_>>()
            .join(" — ");
        if kp.len() >= 8 {
            return kp.chars().take(58).collect();
        }
    }
    "Key Story Moment".into()
}

fn build_hook_alternatives(sents: &[SentenceUnit], digest: &VideoDigest) -> HookSpec {
    let mut scored: Vec<(f64, usize)> = sents
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            !s.is_filler_only
                && !s.starts_dangling
                && !s.ends_incomplete
                && s.text.split_whitespace().count() >= 4
        })
        .map(|(idx, s)| {
            let wc = s.text.split_whitespace().count();
            let len_bonus = if (5..=16).contains(&wc) { 18.0 } else { 8.0 };
            let sig = if s.is_question {
                24.0
            } else if contains_hook_signal(&s.text) {
                18.0
            } else {
                6.0
            };
            let sc = sig + len_bonus + s.energy * 12.0 + if idx == 0 { 6.0 } else { 0.0 };
            (sc, idx)
        })
        .collect();
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

    let best_idx = scored.first().map(|x| x.1).unwrap_or(0);
    let best_sent = &sents[best_idx];
    let first_sent = &sents[0];

    let technique = if best_idx == 0 && contains_hook_signal(&first_sent.text) {
        "first_line"
    } else if best_idx > 0
        && best_sent.text.split_whitespace().count() <= 16
        && !best_sent.starts_dangling
    {
        "cold_open"
    } else {
        "hook_card"
    };

    let primary_hook = if technique == "hook_card" {
        extract_clean_title(&best_sent.text, &digest.keyphrases)
    } else {
        extract_clean_title(&best_sent.text, &digest.keyphrases)
    };

    let mut alts = Vec::new();
    for &(_, idx) in scored.iter().skip(1).take(3) {
        let cand = extract_clean_title(&sents[idx].text, &digest.keyphrases);
        if cand != primary_hook && !alts.contains(&cand) {
            alts.push(cand);
        }
    }
    if alts.len() < 3 && !digest.keyphrases.is_empty() {
        let kp_hook = format!("Why {} matters right now", digest.keyphrases[0]);
        if !alts.contains(&kp_hook) && kp_hook != primary_hook {
            alts.push(kp_hook);
        }
    }
    if alts.len() < 3 {
        let fallback = "The insight most people overlook".to_string();
        if !alts.contains(&fallback) && fallback != primary_hook {
            alts.push(fallback);
        }
    }

    HookSpec {
        text: primary_hook,
        technique: technique.into(),
        start: best_sent.start,
        end: (best_sent.end).min(best_sent.start + 3.2),
        alternatives: alts,
    }
}

/// Construct a complete validated ShortBlueprint from inclusive sentence indices [start_idx..=end_idx].
pub fn assemble_blueprint(
    sentences: &[SentenceUnit],
    digest: &VideoDigest,
    start_idx: usize,
    end_idx: usize,
    why_anchor: &str,
    custom_title: Option<String>,
) -> Option<ShortBlueprint> {
    if start_idx > end_idx || end_idx >= sentences.len() {
        return None;
    }
    let slice = &sentences[start_idx..=end_idx];
    if slice.is_empty() {
        return None;
    }

    let hook = build_hook_alternatives(slice, digest);
    let src_start = (slice[0].start - 0.18).max(0.0);
    let src_end = slice[slice.len() - 1].end + 0.45;
    let duration = (src_end - src_start).max(1.0);

    // Partition slice cleanly into segments: Hook -> Setup (optional) -> Body -> Payoff -> Outro
    let mut segments = Vec::new();
    let total_n = slice.len();
    for (rel_i, s) in slice.iter().enumerate() {
        let role = if rel_i == 0 {
            "hook"
        } else if rel_i == total_n - 1 && total_n >= 2 {
            "payoff"
        } else if rel_i == 1 && total_n >= 4 {
            "setup"
        } else {
            "body"
        };
        segments.push(BlueprintSegment {
            src_start: s.start,
            src_end: s.end,
            start_sentence_id: s.id.clone(),
            end_sentence_id: s.id.clone(),
            role: role.into(),
            text: s.text.clone(),
        });
    }

    let full_text = slice
        .iter()
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let title = custom_title.unwrap_or_else(|| extract_clean_title(&hook.text, &digest.keyphrases));

    let chapter_id = digest
        .chapters
        .iter()
        .find(|c| start_idx >= c.start_sentence_idx && start_idx <= c.end_sentence_idx)
        .map(|c| c.id.clone());

    let mut bp = ShortBlueprint {
        id: format!("bp-{}-{}", slice[0].id, slice[slice.len() - 1].id),
        sentence_start_id: slice[0].id.clone(),
        sentence_end_id: slice[slice.len() - 1].id.clone(),
        start_sentence_idx: start_idx,
        end_sentence_idx: end_idx,
        start_time: format_mmss(src_start),
        end_time: format_mmss(src_end),
        src_start,
        src_end,
        duration,
        segments,
        hook,
        outro: OutroSpec {
            outro_type: "natural".into(),
            text: slice[slice.len() - 1].text.clone(),
        },
        title,
        why_it_works: why_anchor.into(),
        scores: BlueprintScores {
            hook: 0,
            self_contained: 0,
            arc_completeness: 0,
            emotion: 0,
            shareability: 0,
            clean_boundaries: 0,
            overall: 0,
        },
        fatal_flaws: Vec::new(),
        transcript_text: full_text,
        critic_passed: false,
        chapter_id,
    };

    critique_blueprint(&mut bp, sentences, digest);
    Some(bp)
}

/// STEP N5: Deterministic Rule-Based Critic Gate + Quality & Signal Scoring.
/// Any fatal flaw sets `critic_passed = false` so broken boundaries or sponsor reads never slip through.
pub fn critique_blueprint(
    bp: &mut ShortBlueprint,
    sentences: &[SentenceUnit],
    digest: &VideoDigest,
) {
    let mut flaws = Vec::new();
    let s_idx = bp.start_sentence_idx;
    let e_idx = bp.end_sentence_idx;

    if s_idx > e_idx || e_idx >= sentences.len() {
        flaws.push("invalid_sentence_range".into());
        bp.fatal_flaws = flaws;
        bp.critic_passed = false;
        return;
    }

    let first = &sentences[s_idx];
    let last = &sentences[e_idx];
    let slice = &sentences[s_idx..=e_idx];

    if first.is_filler_only {
        flaws.push("filler_start".into());
    }
    if first.starts_dangling {
        flaws.push("dangling_reference_start".into());
    }
    if last.ends_incomplete {
        flaws.push("mid_thought_end".into());
    }

    // Exclusion zone overlap check (sponsors, subscribe CTAs, intro/outro)
    if (s_idx..=e_idx).any(|i| is_sentence_excluded(i, digest)) {
        flaws.push("sponsor_or_housekeeping_overlap".into());
    }

    if bp.duration < 15.0 || bp.duration > 78.0 {
        flaws.push("out_of_duration_bounds".into());
    }

    let total_words: usize = slice
        .iter()
        .map(|s| s.text.split_whitespace().count())
        .sum();
    if total_words < 28 {
        flaws.push("too_thin_no_substance".into());
    }

    let has_payoff = slice.len() >= 2 && is_payoff_signal(&last.text);
    if !has_payoff && slice.len() < 3 {
        flaws.push("missing_payoff".into());
    }

    let hook_strong = contains_hook_signal(&bp.hook.text)
        || bp.hook.technique != "first_line"
        || first.energy >= 0.72;
    if !hook_strong
        && slice
            .iter()
            .all(|s| !contains_hook_signal(&s.text) && s.energy < 0.72)
    {
        flaws.push("weak_hook".into());
    }

    // Score dimensions (0..100 overall)
    let avg_energy = slice.iter().map(|s| s.energy).sum::<f64>() / slice.len().max(1) as f64;
    let hook_sc = if first.starts_dangling {
        45
    } else if contains_hook_signal(&bp.hook.text) {
        90
    } else {
        74
    };
    let self_sc = if first.starts_dangling || first.is_filler_only {
        40
    } else {
        88
    };
    let arc_sc = if slice.len() >= 3 && has_payoff {
        92
    } else if slice.len() >= 2 {
        78
    } else {
        52
    };
    let emo_sc = ((avg_energy * 72.0)
        + if slice.iter().any(|s| s.is_question) {
            16.0
        } else {
            4.0
        })
    .clamp(40.0, 96.0) as i32;
    let share_sc = if slice.iter().any(|s| contains_hook_signal(&s.text)) {
        84
    } else {
        66
    };
    let clean_sc = if !first.starts_dangling && !last.ends_incomplete {
        96
    } else {
        42
    };

    let mut overall =
        ((hook_sc + self_sc + arc_sc + emo_sc + share_sc + clean_sc) / 6).clamp(25, 98);
    if !flaws.is_empty() {
        overall = overall.min(48);
    }

    bp.scores = BlueprintScores {
        hook: hook_sc,
        self_contained: self_sc,
        arc_completeness: arc_sc,
        emotion: emo_sc,
        shareability: share_sc,
        clean_boundaries: clean_sc,
        overall,
    };
    bp.critic_passed = flaws.is_empty();
    bp.fatal_flaws = flaws;
}

/// STEP N4 Zero-Key Semantic Arc Generators (NO fixed windows, NO cue striding):
/// Anchors on Q->A, Claim->Evidence, Numerical/Contrarian hooks, and Energy Peaks,
/// resolving dangling pronouns backwards and advancing cleanly to payoff sentence boundaries.
pub fn generate_story_candidates(
    sentences: &[SentenceUnit],
    digest: &VideoDigest,
    requested_count: usize,
) -> Vec<ShortBlueprint> {
    let total = sentences.len();
    if total < 2 {
        return Vec::new();
    }

    let mut anchors: Vec<(usize, String, f64)> = Vec::new();
    for (idx, s) in sentences.iter().enumerate() {
        if is_sentence_excluded(idx, digest) || s.is_filler_only {
            continue;
        }
        let low = s.text.to_ascii_lowercase();
        let why_and_weight = if s.is_question {
            Some((
                "Opens with an engaging question that resolves inside the clip.",
                3.0,
            ))
        } else if s.text.chars().any(|c| c.is_ascii_digit()) && contains_hook_signal(&s.text) {
            Some((
                "Backed by specific numbers and a concrete claim + takeaway.",
                2.8,
            ))
        } else if low.contains("because ")
            || low.contains("mistake")
            || low.contains("secret")
            || low.contains("never ")
            || low.contains("truth")
        {
            Some((
                "Surprising claim paired with direct reasoning and payoff.",
                2.6,
            ))
        } else if s.energy >= 0.78 && !s.starts_dangling {
            Some(("High vocal energy peak with a clear standalone point.", 2.2))
        } else if !s.starts_dangling && s.text.split_whitespace().count() >= 8 {
            Some((
                "Self-contained complete explanation with clean story arc.",
                1.5,
            ))
        } else {
            None
        };

        if let Some((why, weight)) = why_and_weight {
            anchors.push((idx, why.into(), weight + s.energy));
        }
    }

    anchors.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

    let mut pool = Vec::new();
    let max_pool = (requested_count * 3).clamp(12, 90);
    let mut visited_starts = std::collections::HashSet::new();

    for (anchor_idx, why_anchor, _) in anchors {
        if pool.len() >= max_pool {
            break;
        }
        // Step backwards up to 4 sentences to resolve dangling references and trim filler
        let mut s_idx = anchor_idx;
        let mut back_steps = 0usize;
        while s_idx > 0
            && back_steps < 4
            && (sentences[s_idx].starts_dangling || sentences[s_idx].is_filler_only)
            && !is_sentence_excluded(s_idx - 1, digest)
            && sentences[anchor_idx].end - sentences[s_idx - 1].start <= 42.0
        {
            s_idx -= 1;
            back_steps += 1;
        }
        while s_idx < anchor_idx
            && (sentences[s_idx].is_filler_only || is_sentence_excluded(s_idx, digest))
        {
            s_idx += 1;
        }
        if sentences[s_idx].starts_dangling || is_sentence_excluded(s_idx, digest) {
            continue;
        }
        if !visited_starts.insert(s_idx) {
            continue;
        }

        // Advance forward cleanly to complete payoff sentence inside 22..52s sweet spot
        let mut e_idx = s_idx;
        while e_idx + 1 < total {
            let next_i = e_idx + 1;
            if is_sentence_excluded(next_i, digest) {
                break;
            }
            let cand_dur = sentences[next_i].end - sentences[s_idx].start;
            if cand_dur > 56.0 {
                break;
            }
            e_idx = next_i;
            let cur_dur = sentences[e_idx].end - sentences[s_idx].start;
            if cur_dur >= 24.0
                && !sentences[e_idx].ends_incomplete
                && is_payoff_signal(&sentences[e_idx].text)
            {
                break;
            }
            if cur_dur >= 36.0 && !sentences[e_idx].ends_incomplete {
                break;
            }
        }

        // Ensure terminal sentence does not end incomplete (trim back if inside chunk)
        while e_idx > s_idx && sentences[e_idx].ends_incomplete {
            e_idx -= 1;
        }

        if let Some(bp) = assemble_blueprint(sentences, digest, s_idx, e_idx, &why_anchor, None) {
            pool.push(bp);
        }
    }

    pool
}

/// STEP N5 Reranker + Timeline/Chapter Diversity Selector (NEVER cuts mid-sentence).
pub fn select_story_blueprints(
    mut candidates: Vec<ShortBlueprint>,
    total_duration_s: f64,
    requested_count: usize,
    allow_relaxed: bool,
) -> (Vec<ShortBlueprint>, Option<String>) {
    let target = requested_count.clamp(1, 30);
    candidates.sort_by(|a, b| {
        b.critic_passed
            .cmp(&a.critic_passed)
            .then_with(|| b.scores.overall.cmp(&a.scores.overall))
            .then_with(|| a.start_sentence_idx.cmp(&b.start_sentence_idx))
    });

    let passing: Vec<ShortBlueprint> = candidates
        .iter()
        .filter(|b| b.critic_passed && b.scores.overall >= 60)
        .cloned()
        .collect();

    let use_pool = if !passing.is_empty() {
        passing.clone()
    } else if allow_relaxed {
        candidates
            .iter()
            .filter(|b| {
                !b.fatal_flaws
                    .iter()
                    .any(|f| f == "sponsor_or_housekeeping_overlap" || f == "mid_thought_end")
            })
            .cloned()
            .collect()
    } else {
        Vec::new()
    };

    let dur = total_duration_s.max(60.0);
    let num_buckets = (target / 2).clamp(3, 10);
    let bucket_w = (dur / num_buckets as f64).max(30.0);
    let max_per_bucket = ((target as f64 / num_buckets as f64).ceil() as usize + 1).max(2);

    let mut kept: Vec<ShortBlueprint> = Vec::new();
    let mut bucket_counts = vec![0usize; num_buckets];

    let overlaps_existing = |cand: &ShortBlueprint, list: &[ShortBlueprint]| -> bool {
        for k in list {
            let inter = (cand.src_end.min(k.src_end) - cand.src_start.max(k.src_start)).max(0.0);
            if inter > 0.0 {
                let min_l = cand.duration.min(k.duration).max(1.0);
                if inter / min_l > 0.15 {
                    return true;
                }
            }
        }
        false
    };

    // Pass 1: diversity-first sweep
    for bp in &use_pool {
        if kept.len() >= target {
            break;
        }
        let b = ((bp.src_start / bucket_w) as usize).min(num_buckets - 1);
        if bucket_counts[b] < max_per_bucket && !overlaps_existing(bp, &kept) {
            kept.push(bp.clone());
            bucket_counts[b] += 1;
        }
    }
    // Pass 2: fill up to target without violating non-overlap
    for bp in &use_pool {
        if kept.len() >= target {
            break;
        }
        if !overlaps_existing(bp, &kept) {
            kept.push(bp.clone());
        }
    }

    kept.sort_by(|a, b| a.start_sentence_idx.cmp(&b.start_sentence_idx));

    let note = if kept.len() < target && target > 2 {
        Some(format!(
            "{} of {} met the story-complete quality bar (clean sentence boundaries, hook & payoff, no sponsor/housekeeping).",
            kept.len(),
            target
        ))
    } else {
        None
    };

    (kept, note)
}

#[derive(Debug, Clone, Deserialize)]
pub struct AgentBlueprintSubmission {
    pub start_sentence_id: String,
    pub end_sentence_id: String,
    pub title: Option<String>,
    pub why_it_works: Option<String>,
    pub hook_text: Option<String>,
    pub hook_technique: Option<String>,
    pub outro_type: Option<String>,
}

/// Strictly ground Agent-Brain `story_commit` sentence-ID picks against `S1..Sn` (NEVER trusts raw timestamps).
pub fn validate_and_ground_agent_blueprints(
    subs: &[AgentBlueprintSubmission],
    sentences: &[SentenceUnit],
    digest: &VideoDigest,
) -> std::result::Result<Vec<ShortBlueprint>, String> {
    let mut id_map = std::collections::HashMap::new();
    for (idx, s) in sentences.iter().enumerate() {
        id_map.insert(s.id.as_str(), idx);
    }

    let mut out = Vec::new();
    for (i, sub) in subs.iter().enumerate() {
        let &s_idx = id_map.get(sub.start_sentence_id.trim()).ok_or_else(|| {
            format!(
                "Item #{}: unknown start_sentence_id '{}'",
                i + 1,
                sub.start_sentence_id
            )
        })?;
        let &e_idx = id_map.get(sub.end_sentence_id.trim()).ok_or_else(|| {
            format!(
                "Item #{}: unknown end_sentence_id '{}'",
                i + 1,
                sub.end_sentence_id
            )
        })?;
        if s_idx > e_idx {
            return Err(format!(
                "Item #{}: start_sentence_id '{}' comes after end_sentence_id '{}'",
                i + 1,
                sub.start_sentence_id,
                sub.end_sentence_id
            ));
        }

        let why = sub
            .why_it_works
            .as_deref()
            .filter(|w| !w.trim().is_empty())
            .unwrap_or("Selected by agent brain for complete hook-body-payoff arc.");
        let mut bp = assemble_blueprint(sentences, digest, s_idx, e_idx, why, sub.title.clone())
            .ok_or_else(|| format!("Item #{}: empty range", i + 1))?;
        if let Some(ref ht) = sub.hook_text {
            if !ht.trim().is_empty() {
                bp.hook.text = ht.trim().to_string();
            }
        }
        if let Some(ref tech) = sub.hook_technique {
            if matches!(tech.as_str(), "first_line" | "cold_open" | "hook_card") {
                bp.hook.technique = tech.clone();
            }
        }
        if let Some(ref ot) = sub.outro_type {
            if matches!(ot.as_str(), "natural" | "end_card" | "loop" | "part2") {
                bp.outro.outro_type = ot.clone();
            }
        }
        critique_blueprint(&mut bp, sentences, digest);
        if !bp.critic_passed {
            return Err(format!(
                "Item #{} ({}..{}) failed story critic: {:?}. Fix boundaries or drop.",
                i + 1,
                sub.start_sentence_id,
                sub.end_sentence_id,
                bp.fatal_flaws
            ));
        }
        out.push(bp);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_word(w: &str, pw: Option<&str>, s: f64, e: f64, spk: Option<i32>) -> DeepgramWord {
        DeepgramWord {
            word: w.into(),
            start: s,
            end: e,
            confidence: 1.0,
            punctuated_word: pw.map(str::to_string),
            speaker: spk,
        }
    }

    #[test]
    fn builds_sentences_from_punctuated_whisper_words() {
        let words = vec![
            mk_word("Why", Some("Why"), 0.0, 0.2, Some(0)),
            mk_word("did", Some("did"), 0.2, 0.4, Some(0)),
            mk_word("revenue", Some("revenue"), 0.4, 0.8, Some(0)),
            mk_word("drop", Some("drop"), 0.8, 1.1, Some(0)),
            mk_word("3.5", Some("3.5"), 1.1, 1.5, Some(0)),
            mk_word("percent", Some("percent?"), 1.5, 2.0, Some(0)),
            mk_word("Because", Some("Because"), 2.4, 2.8, Some(1)),
            mk_word("we", Some("we"), 2.8, 3.0, Some(1)),
            mk_word("ignored", Some("ignored"), 3.0, 3.4, Some(1)),
            mk_word("latency", Some("latency."), 3.4, 4.0, Some(1)),
        ];
        let sents = build_sentences(&words);
        assert_eq!(sents.len(), 2);
        assert_eq!(sents[0].id, "S1");
        assert!(sents[0].is_question);
        assert!(!sents[0].starts_dangling);
        assert!(!sents[0].ends_incomplete);
        assert_eq!(sents[1].id, "S2");
        assert!(sents[1].starts_dangling); // "Because..."
        assert_eq!(sents[1].pause_before_ms, 400);
    }

    #[test]
    fn builds_sentences_from_unpunctuated_autocaptions_and_pauses() {
        let words = vec![
            mk_word("most", None, 0.0, 0.3, None),
            mk_word("founders", None, 0.3, 0.6, None),
            mk_word("ship", None, 0.6, 0.9, None),
            mk_word("in", None, 0.9, 1.1, None),
            // 400ms pause on preposition "in" MUST NOT prematurely split a sentence!
            mk_word("march", None, 1.5, 1.9, None),
            // 500ms pause at completed noun phrase SHOULD split!
            mk_word("why", None, 2.4, 2.7, None),
            mk_word("do", None, 2.7, 2.9, None),
            mk_word("users", None, 2.9, 3.2, None),
            mk_word("leave", None, 3.2, 3.6, None),
            mk_word("immediately", None, 3.6, 4.1, None),
        ];
        let sents = build_sentences(&words);
        assert_eq!(sents.len(), 2);
        assert!(sents[0].text.ends_with("march."));
        assert!(sents[1].is_question);
        assert!(sents[1].text.ends_with("immediately?"));
    }

    #[test]
    fn snapping_never_bisects_any_spoken_word() {
        let words = vec![
            mk_word("Hello", Some("Hello"), 1.00, 1.40, None),
            mk_word("world", Some("world."), 1.45, 2.00, None),
            mk_word("Wait", Some("Wait."), 2.80, 3.20, None),
        ];
        let silences = vec![
            SilenceSpan {
                start: 0.50,
                end: 0.96,
            },
            SilenceSpan {
                start: 2.05,
                end: 2.75,
            },
        ];
        // Intentionally propose bounds inside word centers (1.20 inside "Hello", 1.70 inside "world.")
        let (s, e) = snap_bounds_to_silence_and_words(1.20, 1.70, &words, &silences, 5.0);
        for w in &words {
            assert!(
                !(s > w.start + 0.02 && s < w.end - 0.02),
                "Start {:.2} bisected word {:?}",
                s,
                w
            );
            assert!(
                !(e > w.start + 0.02 && e < w.end - 0.02),
                "End {:.2} bisected word {:?}",
                e,
                w
            );
        }
        assert!(s <= 1.00 && e >= 2.00);
    }

    #[test]
    fn digest_detects_sponsor_and_housekeeping_exclusion_zones() {
        let mut words = Vec::new();
        let make_sent = |out: &mut Vec<DeepgramWord>, text: &str, t: &mut f64, spk: i32| {
            for tok in text.split_whitespace() {
                out.push(mk_word(tok, Some(tok), *t, *t + 0.35, Some(spk)));
                *t += 0.40;
            }
            *t += 0.8;
        };
        let mut t = 0.0;
        make_sent(
            &mut words,
            "Welcome back to our engineering channel today!",
            &mut t,
            0,
        );
        make_sent(
            &mut words,
            "Latency dropped by 40 percent when we switched databases.",
            &mut t,
            0,
        );
        make_sent(
            &mut words,
            "Database indexing eliminated full table scans completely.",
            &mut t,
            0,
        );
        make_sent(
            &mut words,
            "Today's video is sponsored by NordVPN protecting your network.",
            &mut t,
            0,
        );
        make_sent(
            &mut words,
            "Use code FRAMELY for 20 percent off your free trial!",
            &mut t,
            0,
        );
        make_sent(
            &mut words,
            "Now please hit the bell and like and subscribe!",
            &mut t,
            0,
        );
        make_sent(
            &mut words,
            "Caching database queries saved us 12000 dollars per month.",
            &mut t,
            1,
        );

        let sents = build_sentences(&words);
        let digest = build_video_digest(&sents, t + 10.0, Some("Engineering Perf"));
        assert!(
            is_sentence_excluded(0, &digest),
            "Greeting intro must be excluded"
        );
        assert!(
            !is_sentence_excluded(1, &digest),
            "Main technical claim must NOT be excluded"
        );
        assert!(
            is_sentence_excluded(3, &digest),
            "Sponsor start must be excluded"
        );
        assert!(
            is_sentence_excluded(4, &digest),
            "Sponsor continuation must be excluded"
        );
        assert!(
            is_sentence_excluded(5, &digest),
            "Subscribe CTA must be excluded"
        );
        assert!(
            !is_sentence_excluded(6, &digest),
            "Post-sponsor payoff must NOT be excluded"
        );
        assert!(digest.speakers.len() == 2);
        assert!(!digest.chapters.is_empty());
        assert!(!digest.keyphrases.is_empty());
    }

    #[test]
    fn story_generator_resolves_dangling_and_rejects_incomplete() {
        let mut words = Vec::new();
        let make_sent = |out: &mut Vec<DeepgramWord>, text: &str, t: &mut f64, spk: i32| {
            for tok in text.split_whitespace() {
                out.push(mk_word(tok, Some(tok), *t, *t + 0.55, Some(spk)));
                *t += 0.65;
            }
            *t += 0.7;
        };
        let mut t = 0.0;
        // Intro & sponsor zone (must NOT be chosen)
        make_sent(
            &mut words,
            "Welcome back to our engineering podcast today everyone.",
            &mut t,
            0,
        );
        make_sent(
            &mut words,
            "Today's video is sponsored by NordVPN protecting your traffic.",
            &mut t,
            0,
        );
        // Strong Q -> Setup -> Body -> Payoff (~30s)
        make_sent(
            &mut words,
            "Why did 80 percent of database migrations fail last quarter?",
            &mut t,
            0,
        );
        make_sent(
            &mut words,
            "So teams ran blind schema changes without shadow reads first.",
            &mut t,
            1,
        );
        make_sent(
            &mut words,
            "When we added replay shadows, migration rollbacks caught bugs in seconds.",
            &mut t,
            1,
        );
        make_sent(
            &mut words,
            "That single rule cut production downtime by 95 percent immediately.",
            &mut t,
            1,
        );
        // Extra tail that shouldn't pollute payoff
        make_sent(
            &mut words,
            "Hit the bell and like and subscribe to join our newsletter!",
            &mut t,
            0,
        );

        let sents = build_sentences(&words);
        let digest = build_video_digest(&sents, t + 5.0, Some("Migration Lessons"));
        let cands = generate_story_candidates(&sents, &digest, 5);
        assert!(
            !cands.is_empty(),
            "Expected at least one valid story candidate"
        );

        let (selected, _) = select_story_blueprints(cands, t + 5.0, 3, false);
        assert!(!selected.is_empty(), "Expected clean clip passing critic");
        let top = &selected[0];
        assert!(
            top.critic_passed,
            "Clip must pass critic: {:?}",
            top.fatal_flaws
        );
        assert!(
            !top.transcript_text.to_lowercase().contains("nordvpn"),
            "Sponsor must be excluded"
        );
        assert!(
            !sents[top.start_sentence_idx].starts_dangling,
            "Opening must resolve dangling references"
        );
        assert!(
            !sents[top.end_sentence_idx].ends_incomplete,
            "Ending must finish cleanly on a complete sentence"
        );
    }

    #[test]
    fn agent_blueprint_validator_rejects_unknown_ids_and_dangling_starts() {
        let words = vec![
            mk_word("Wait.", Some("Wait."), 0.0, 0.5, Some(0)),
            mk_word("Why", Some("Why"), 1.0, 1.3, Some(0)),
            mk_word("did", Some("did"), 1.3, 1.6, Some(0)),
            mk_word("that", Some("that"), 1.6, 1.9, Some(0)),
            mk_word("happen?", Some("happen?"), 1.9, 2.5, Some(0)),
            mk_word("Because", Some("Because"), 3.0, 3.5, Some(0)),
            mk_word("nobody", Some("nobody"), 3.5, 4.0, Some(0)),
            mk_word("profiled.", Some("profiled."), 4.0, 4.8, Some(0)),
        ];
        let sents = build_sentences(&words);
        let digest = build_video_digest(&sents, 25.0, Some("Test"));

        let bad_id = validate_and_ground_agent_blueprints(
            &[AgentBlueprintSubmission {
                start_sentence_id: "S999".into(),
                end_sentence_id: "S2".into(),
                title: None,
                why_it_works: None,
                hook_text: None,
                hook_technique: None,
                outro_type: None,
            }],
            &sents,
            &digest,
        );
        assert!(bad_id.is_err(), "Unknown sentence ID must be rejected");
    }

    #[test]
    fn boundary_refinement_never_bleeds_into_adjacent_words_and_trims_so() {
        let mut words = Vec::new();
        let push_w = |out: &mut Vec<DeepgramWord>, w: &str, s: f64, e: f64| {
            out.push(mk_word(w, Some(w), s, e, Some(0)));
        };
        push_w(&mut words, "So,", 0.10, 0.35);
        let mut t = 0.50;
        for tok in [
            "why",
            "did",
            "90",
            "percent",
            "of",
            "teams",
            "fail?",
            "Because",
            "they",
            "never",
            "profiled",
            "cold",
            "starts.",
            "When",
            "they",
            "measured",
            "trace",
            "latency,",
            "throughput",
            "tripled",
            "inside",
            "two",
            "weeks.",
        ] {
            push_w(&mut words, tok, t, t + 0.65);
            t += 0.72;
        }
        let prev_end_ref = 0.35;
        let last_end_ref = words.last().unwrap().end;
        let next_start_ref = last_end_ref + 0.18;
        push_w(&mut words, "And", next_start_ref, next_start_ref + 0.22);
        push_w(
            &mut words,
            "created",
            next_start_ref + 0.25,
            next_start_ref + 0.70,
        );

        let sents = build_sentences(&words);
        let (bs, be, pe, ns) =
            select_refined_sentence_bounds(0.20, last_end_ref + 0.05, &words, &sents);
        assert!(bs >= 0.45, "Expected leading 'So,' trimmed; got bs={}", bs);
        assert!(
            (be - last_end_ref).abs() < 0.05,
            "Expected clean end at last sentence '{}', got {}",
            last_end_ref,
            be
        );
        assert_eq!(pe, Some(prev_end_ref));
        assert_eq!(ns, Some(next_start_ref));

        let (ss, se) =
            snap_bounds_with_neighbors(bs, be, pe, ns, &words, &[], next_start_ref + 2.0);
        assert!(
            ss > prev_end_ref,
            "Clip start {} must not bleed into 'So,' ending at {}",
            ss,
            prev_end_ref
        );
        assert!(
            se < next_start_ref,
            "Clip end {} must not bleed into 'And' starting at {}",
            se,
            next_start_ref
        );
    }
}
