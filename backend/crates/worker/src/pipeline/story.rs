use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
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
        "a" | "an" | "the" | "to" | "of" | "in" | "for" | "with" | "on" | "at" | "by"
            | "from" | "as" | "into" | "onto" | "and" | "but" | "or" | "so" | "nor" | "yet"
            | "because" | "if" | "when" | "while" | "although" | "though" | "unless"
            | "that" | "which" | "who" | "whose" | "whom" | "where" | "is" | "are" | "was"
            | "were" | "be" | "been" | "being" | "am" | "will" | "would" | "can" | "could"
            | "should" | "shall" | "may" | "might" | "must" | "have" | "has" | "had"
            | "do" | "does" | "did" | "we're" | "they're" | "you're" | "it's" | "that's"
            | "very" | "quite" | "just" | "about" | "my" | "your" | "their" | "our" | "its"
    )
}

fn is_abbreviation(tok: &str) -> bool {
    let low = tok.trim().to_ascii_lowercase();
    matches!(
        low.as_str(),
        "mr." | "mrs." | "ms." | "dr." | "prof." | "sr." | "jr." | "vs." | "etc."
            | "e.g." | "i.e." | "fig." | "no." | "st." | "u.s." | "u.k."
    )
}

fn has_terminal_punct(tok: &str) -> bool {
    let t = tok.trim();
    if is_abbreviation(t) {
        return false;
    }
    let stripped = t.trim_end_matches(|c: char| c == '"' || c == '\'' || c == ')' || c == ']');
    stripped.ends_with('.') || stripped.ends_with('?') || stripped.ends_with('!')
        || stripped.ends_with('。') || stripped.ends_with('？') || stripped.ends_with('！')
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
        "and" | "but" | "or" | "so" | "because" | "then" | "therefore" | "however"
            | "meanwhile" | "anyway" | "which" | "who" | "whom" | "whose" | "where"
            | "this" | "that" | "these" | "those" | "it" | "it's" | "its"
            | "he" | "he's" | "him" | "his" | "she" | "she's" | "her"
            | "they" | "they're" | "them" | "their"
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
                "uh" | "um" | "er" | "ah" | "oh" | "ok" | "okay" | "yeah" | "yes"
                    | "no" | "right" | "so" | "well" | "like" | "you" | "know" | "mhm" | "hmm"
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
        "why ", "how ", "what ", "when ", "where ", "who ", "which ",
        "do you ", "did you ", "can you ", "could you ", "is it ", "is there ",
        "are there ", "have you ", "would you ", "should we ",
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
        let cur_tok = words[i].punctuated_word.as_deref().unwrap_or(&words[i].word);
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

        let next_opener = words.get(i + 1).map(|nw| {
            matches!(
                nw.word.to_ascii_lowercase().as_str(),
                "so" | "now" | "okay" | "well" | "actually" | "however" | "first" | "second" | "why" | "how" | "what"
            )
        }).unwrap_or(false);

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
pub async fn detect_silence_intervals(media_path: &Path, noise_db: f64, min_dur: f64) -> Vec<SilenceSpan> {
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
                if let Ok(val) = rest.trim().split_whitespace().next().unwrap_or("").parse::<f64>() {
                    cur_start = Some(val);
                }
            } else if let Some(rest) = line.split("silence_end:").nth(1) {
                if let Ok(end_val) = rest.trim().split_whitespace().next().unwrap_or("").parse::<f64>() {
                    let s = cur_start.take().unwrap_or((end_val - min_dur).max(0.0));
                    spans.push(SilenceSpan { start: s, end: end_val });
                }
            }
        }
    }
    spans
}

/// Verify no spoken word is bisected (`[w.start + 0.02, w.end - 0.02]`), snapping bounds cleanly
/// into nearby silence intervals while maintaining pre-speech (0.15s) & post-payoff breath (0.45s).
pub fn snap_bounds_to_silence_and_words(
    proposed_start: f64,
    proposed_end: f64,
    words: &[DeepgramWord],
    silences: &[SilenceSpan],
    media_duration: f64,
) -> (f64, f64) {
    let mut s = (proposed_start - 0.18).max(0.0);
    let mut e = (proposed_end + 0.48).min(media_duration.max(proposed_end + 0.48));

    // Snap start into a silence valley ending right before the opening word (within 0.6s)
    for sp in silences {
        if sp.end >= proposed_start - 0.55 && sp.end <= proposed_start + 0.05 {
            s = (sp.end - 0.15).max(sp.start).max(0.0);
            break;
        }
    }
    // Snap end into a silence valley beginning near the final word (leaving a 0.4-0.6s breath)
    for sp in silences {
        if sp.start >= proposed_end - 0.05 && sp.start <= proposed_end + 0.65 {
            e = (sp.start + 0.45).min(sp.end).min(media_duration);
            break;
        }
    }

    // Hard guarantee: NEVER bisect an active word interior `[w.start + 0.02, w.end - 0.02]`
    for w in words {
        if w.end <= w.start + 0.05 {
            continue;
        }
        if s > w.start + 0.02 && s < w.end - 0.02 {
            s = (w.start - 0.12).max(0.0);
        }
        if e > w.start + 0.02 && e < w.end - 0.02 {
            e = (w.end + 0.35).min(media_duration);
        }
    }

    if e <= s + 2.0 {
        e = (s + (proposed_end - proposed_start).max(15.0)).min(media_duration);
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

/// Re-transcribe ONLY the chosen `[start - 3s, end + 3s]` audio slice with `faster-whisper`
/// (recovering true punctuation and exact word timestamps) and snap cut points to real silence/VAD edges.
pub async fn refine_clip_boundaries_on_audio(
    media_path: &Path,
    pad_slice_start: f64,
    proposed_start: f64,
    proposed_end: f64,
    temp_dir: &Path,
    language: &str,
) -> Result<RefinedClipAudio> {
    tokio::fs::create_dir_all(temp_dir).await.ok();
    let pad = 3.0;
    let slice_abs_start = (proposed_start - pad).max(0.0);
    let local_ss = (slice_abs_start - pad_slice_start).max(0.0);
    let slice_dur = (proposed_end - proposed_start) + pad * 2.0;

    let wav_path = temp_dir.join(format!("refine_{}.wav", uuid::Uuid::new_v4().simple()));
    let extract = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-ss",
            &format!("{:.3}", local_ss),
            "-t",
            &format!("{:.3}", slice_dur),
            "-i",
            media_path.to_str().unwrap_or_default(),
            "-vn",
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

    let mut words = Vec::new();
    let mut silences = Vec::new();
    let mut used_whisper = false;

    if extract.as_ref().map(|o| o.status.success()).unwrap_or(false) && wav_path.exists() {
        silences = detect_silence_intervals(&wav_path, -32.0, 0.16)
            .await
            .into_iter()
            .map(|sp| SilenceSpan {
                start: slice_abs_start + sp.start,
                end: slice_abs_start + sp.end,
            })
            .collect();

        if let Ok(tr) = transcribe_with_faster_whisper(&wav_path, "base", language).await {
            used_whisper = !tr.words.is_empty();
            words = tr
                .words
                .into_iter()
                .map(|mut w| {
                    w.start += slice_abs_start;
                    w.end += slice_abs_start;
                    w
                })
                .collect();
        }
        let _ = tokio::fs::remove_file(&wav_path).await;
    } else {
        warn!("Could not extract WAV slice for Whisper refinement on {}", media_path.display());
    }

    let sentences = build_sentences(&words);
    // Align start/end to sentence bounds inside the refined Whisper output if available
    let mut best_start = proposed_start;
    let mut best_end = proposed_end;
    if !sentences.is_empty() {
        if let Some(first_sent) = sentences.iter().min_by(|a, b| {
            (a.start - proposed_start)
                .abs()
                .partial_cmp(&(b.start - proposed_start).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        }) {
            if !first_sent.starts_dangling {
                best_start = first_sent.start;
            }
        }
        if let Some(last_sent) = sentences
            .iter()
            .filter(|s| !s.ends_incomplete && s.end > best_start + 12.0)
            .min_by(|a, b| {
                (a.end - proposed_end)
                    .abs()
                    .partial_cmp(&(b.end - proposed_end).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        {
            best_end = last_sent.end;
        }
    }

    let (snapped_s, snapped_e) = snap_bounds_to_silence_and_words(
        best_start,
        best_end,
        &words,
        &silences,
        slice_abs_start + slice_dur,
    );
    info!(
        "Refined clip bounds [{:.2}..{:.2}] -> [{:.2}..{:.2}] (whisper={}, sents={})",
        proposed_start, proposed_end, snapped_s, snapped_e, used_whisper, sentences.len()
    );

    Ok(RefinedClipAudio {
        start: snapped_s,
        end: snapped_e,
        words,
        sentences,
        used_whisper,
    })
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
            SilenceSpan { start: 0.50, end: 0.96 },
            SilenceSpan { start: 2.05, end: 2.75 },
        ];
        // Intentionally propose bounds inside word centers (1.20 inside "Hello", 1.70 inside "world.")
        let (s, e) = snap_bounds_to_silence_and_words(1.20, 1.70, &words, &silences, 5.0);
        for w in &words {
            assert!(!(s > w.start + 0.02 && s < w.end - 0.02), "Start {:.2} bisected word {:?}", s, w);
            assert!(!(e > w.start + 0.02 && e < w.end - 0.02), "End {:.2} bisected word {:?}", e, w);
        }
        assert!(s <= 1.00 && e >= 2.00);
    }
}
