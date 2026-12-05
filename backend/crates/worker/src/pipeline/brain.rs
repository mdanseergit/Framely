use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::pipeline::transcribe::DeepgramWord;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChapterSummary {
    pub index: usize,
    pub start: f64,
    pub end: f64,
    pub word_count: usize,
    pub preview_25_words: String,
    pub speaker_hint: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignalFeatures {
    pub audio_energy_peak: f64,
    pub speech_rate_wps: f64,
    pub question_hook_hits: usize,
    pub exclamation_hits: usize,
    pub speaker_changes: usize,
    pub silence_gap_before: f64,
    pub silence_gap_after: f64,
    pub signal_score: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipCandidate {
    pub id: String,
    pub start: f64,
    pub end: f64,
    pub duration: f64,
    pub preview_40_words: String,
    pub features: SignalFeatures,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubScores {
    pub hook: i32,
    pub retention: i32,
    pub emotion: i32,
    pub shareability: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmittedClipSpec {
    pub start: f64,
    pub end: f64,
    pub title: String,
    pub viral_score: i32,
    pub sub_scores: SubScores,
    pub reason: String,
    pub hook_text: Option<String>,
    pub caption_style: Option<String>,
    pub layout: Option<String>,
    pub ratio: Option<String>,
    pub segments: Option<Vec<(f64, f64)>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnappedClipItem {
    pub clip_order: usize,
    pub start: f64,
    pub end: f64,
    pub snapped_from: (f64, f64),
    pub title: String,
    pub agent_score: i32,
    pub signal_score: i32,
    pub score_disagreement: i32,
    pub sub_scores: SubScores,
    pub reason: String,
    pub hook_text: String,
    pub caption_style: String,
    pub layout: String,
    pub ratio: String,
    pub segments: Vec<(f64, f64)>,
}

/// Deterministic TextTiling-inspired topic chapter segmentation (zero LLM needed).
/// Groups words into ~30s-60s lexical blocks and detects vocabulary shifts to form 12-40 chapters.
pub fn compute_text_tiling_chapters(words: &[DeepgramWord], duration: f64) -> Vec<ChapterSummary> {
    if words.is_empty() {
        return Vec::new();
    }
    let dur = duration.max(words.last().map(|w| w.end).unwrap_or(1.0));
    let target_chapters = if dur < 180.0 {
        4
    } else if dur < 900.0 {
        12
    } else if dur < 3600.0 {
        24
    } else {
        36
    };

    // Build micro-windows (~1/3 of target chapter width) and score lexical Jaccard drops
    let block_count = (target_chapters * 2).clamp(2, words.len().min(96));
    let block_dur = (dur / block_count as f64).max(8.0);
    let mut blocks: Vec<(f64, f64, Vec<&DeepgramWord>, HashSet<String>)> = Vec::new();

    for b in 0..block_count {
        let bs = b as f64 * block_dur;
        let be = ((b + 1) as f64 * block_dur).min(dur);
        let bw: Vec<&DeepgramWord> = words
            .iter()
            .filter(|w| w.start >= bs && w.start < be + 0.001)
            .collect();
        if bw.is_empty() {
            continue;
        }
        let vocab: HashSet<String> = bw
            .iter()
            .map(|w| {
                w.word
                    .to_lowercase()
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_string()
            })
            .filter(|s| s.len() >= 4)
            .collect();
        blocks.push((bw.first().unwrap().start, bw.last().unwrap().end, bw, vocab));
    }

    if blocks.is_empty() {
        return Vec::new();
    }

    // Rank boundaries between blocks by lowest cosine/Jaccard similarity (topic shift)
    let mut shifts: Vec<(usize, f64)> = Vec::new();
    for i in 1..blocks.len() {
        let a = &blocks[i - 1].3;
        let b = &blocks[i].3;
        let inter = a.intersection(b).count() as f64;
        let union = a.union(b).count().max(1) as f64;
        let sim = inter / union;
        // Favor boundaries with pause + topic shift
        let pause_bonus = (blocks[i].0 - blocks[i - 1].1).max(0.0).min(3.0) * 0.1;
        shifts.push((i, (1.0 - sim) + pause_bonus));
    }
    shifts.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap_or(std::cmp::Ordering::Equal));

    let desired_splits = target_chapters.saturating_sub(1).min(shifts.len());
    let mut split_indices: Vec<usize> = shifts
        .into_iter()
        .take(desired_splits)
        .map(|(i, _)| i)
        .collect();
    split_indices.sort_unstable();
    split_indices.dedup();

    let mut chapters = Vec::new();
    let mut prev = 0usize;
    for (ci, &split_at) in split_indices
        .iter()
        .chain(std::iter::once(&blocks.len()))
        .enumerate()
    {
        if split_at <= prev {
            continue;
        }
        let slice = &blocks[prev..split_at];
        let c_start = slice.first().unwrap().0;
        let c_end = slice.last().unwrap().1;
        let mut all_w: Vec<&DeepgramWord> = Vec::new();
        for blk in slice {
            all_w.extend(blk.2.iter().copied());
        }
        let preview = all_w
            .iter()
            .take(25)
            .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
            .collect::<Vec<_>>()
            .join(" ");
        let speaker_hint = all_w.iter().filter_map(|w| w.speaker).next();
        chapters.push(ChapterSummary {
            index: ci + 1,
            start: round2(c_start),
            end: round2(c_end),
            word_count: all_w.len(),
            preview_25_words: preview,
            speaker_hint,
        });
        prev = split_at;
    }

    chapters
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn count_hook_phrases(words: &[&DeepgramWord]) -> (usize, usize) {
    let joined = words
        .iter()
        .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();

    let hooks = [
        "why ",
        "how ",
        "never ",
        "always ",
        "secret",
        "mistake",
        "stop ",
        "truth",
        "actually",
        "nobody tells",
        "the problem with",
        "percent",
        "billion",
        "million",
        "?",
    ];
    let q_hits = hooks.iter().filter(|h| joined.contains(*h)).count();
    let ex_hits = joined.matches('!').count() + joined.matches('?').count();
    (q_hits, ex_hits)
}

/// Optionally extract 1-second RMS loudness curve via ffmpeg `astats`/`ebur128` for energy scoring.
pub async fn extract_audio_energy_buckets(media_path: Option<&Path>) -> HashMap<usize, f64> {
    let mut map = HashMap::new();
    let Some(path) = media_path else { return map };
    if !path.exists() {
        return map;
    }
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-i",
                path.to_str().unwrap_or_default(),
                "-af",
                "astats=metadata=1:reset=10,ametadata=print:key=lavfi.astats.Overall.RMS_level:file=-",
                "-f",
                "null",
                "-",
            ])
            .output(),
    )
    .await;

    if let Ok(Ok(o)) = out {
        let s = String::from_utf8_lossy(&o.stdout);
        let mut cur_sec = 0usize;
        for line in s.lines() {
            if let Some(pos) = line.find("pts_time:") {
                if let Ok(t) = line[pos + 9..]
                    .split_whitespace()
                    .next()
                    .unwrap_or("0")
                    .parse::<f64>()
                {
                    cur_sec = (t / 10.0).floor() as usize;
                }
            } else if let Some(pos) = line.find("RMS_level=") {
                if let Ok(db) = line[pos + 10..].trim().parse::<f64>() {
                    if db.is_finite() {
                        // Normalize [-50dB .. -6dB] -> [0.0 .. 1.0]
                        let norm = ((db + 50.0) / 44.0).clamp(0.0, 1.0);
                        map.insert(cur_sec, norm);
                    }
                }
            }
        }
    }
    map
}

/// Heuristic shortlist candidate extraction for two-pass triage (`get_candidates(limit=60)`).
pub fn build_clip_candidates(
    words: &[DeepgramWord],
    duration: f64,
    energy_buckets: &HashMap<usize, f64>,
    limit: usize,
) -> Vec<ClipCandidate> {
    if words.is_empty() {
        return Vec::new();
    }
    let dur = duration.max(words.last().map(|w| w.end).unwrap_or(1.0));
    let win_len = if dur < 90.0 { dur.max(15.0) } else { 42.0 };
    let stride = if dur < 90.0 { win_len } else { 24.0 };

    let mut raw: Vec<ClipCandidate> = Vec::new();
    let mut t = 0.0;
    let mut idx = 1usize;

    while t < dur {
        let raw_end = (t + win_len).min(dur);
        let w_slice: Vec<&DeepgramWord> = words
            .iter()
            .filter(|w| w.start >= t && w.end <= raw_end + 1.0)
            .collect();
        if w_slice.len() >= 10 {
            let (s, e) = snap_window_to_words(words, t, raw_end, 12.0, 75.0);
            let span = (e - s).max(1.0);
            let exact_w: Vec<&DeepgramWord> = words
                .iter()
                .filter(|w| w.start >= s && w.end <= e)
                .collect();
            let speech_rate = exact_w.len() as f64 / span;
            let (q_hits, ex_hits) = count_hook_phrases(&exact_w);

            let mut spk_changes = 0usize;
            let mut last_spk = None;
            for w in &exact_w {
                if let Some(sp) = w.speaker {
                    if last_spk.is_some() && last_spk != Some(sp) {
                        spk_changes += 1;
                    }
                    last_spk = Some(sp);
                }
            }

            let bucket_s = (s / 10.0).floor() as usize;
            let bucket_e = (e / 10.0).floor() as usize;
            let energy_peak = (bucket_s..=bucket_e)
                .filter_map(|b| energy_buckets.get(&b).copied())
                .fold(0.45f64, f64::max);

            let gap_before = words
                .iter()
                .rev()
                .find(|w| w.end <= s)
                .map(|w| s - w.end)
                .unwrap_or(s)
                .clamp(0.0, 5.0);
            let gap_after = words
                .iter()
                .find(|w| w.start >= e)
                .map(|w| w.start - e)
                .unwrap_or(0.5)
                .clamp(0.0, 5.0);

            let sig_score = compute_signal_score(
                energy_peak,
                speech_rate,
                q_hits,
                ex_hits,
                spk_changes,
                gap_before + gap_after,
            );

            let preview = exact_w
                .iter()
                .take(40)
                .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
                .collect::<Vec<_>>()
                .join(" ");

            raw.push(ClipCandidate {
                id: format!("cand_{:03}", idx),
                start: round2(s),
                end: round2(e),
                duration: round2(span),
                preview_40_words: preview,
                features: SignalFeatures {
                    audio_energy_peak: round2(energy_peak),
                    speech_rate_wps: round2(speech_rate),
                    question_hook_hits: q_hits,
                    exclamation_hits: ex_hits,
                    speaker_changes: spk_changes,
                    silence_gap_before: round2(gap_before),
                    silence_gap_after: round2(gap_after),
                    signal_score: sig_score,
                },
            });
            idx += 1;
        }
        if raw_end >= dur - 2.0 {
            break;
        }
        t += stride;
    }

    // Sort by signal_score descending, then de-overlap strongly (>60% IoU) and cap to limit
    raw.sort_by(|a, b| b.features.signal_score.cmp(&a.features.signal_score));
    let mut picked: Vec<ClipCandidate> = Vec::new();
    for cand in raw {
        let overlaps = picked.iter().any(|p| {
            let inter = (p.end.min(cand.end) - p.start.max(cand.start)).max(0.0);
            let min_len = (p.end - p.start).min(cand.end - cand.start).max(1.0);
            inter / min_len > 0.65
        });
        if !overlaps {
            picked.push(cand);
            if picked.len() >= limit {
                break;
            }
        }
    }
    picked.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    picked
}

pub fn compute_signal_score(
    energy_peak: f64,
    speech_rate_wps: f64,
    question_hook_hits: usize,
    exclamation_hits: usize,
    speaker_changes: usize,
    silence_margins: f64,
) -> i32 {
    let mut score = 42.0;
    score += energy_peak * 16.0;
    score += ((speech_rate_wps - 1.5).clamp(0.0, 2.5)) * 7.0;
    score += (question_hook_hits.min(4) as f64) * 5.0;
    score += (exclamation_hits.min(3) as f64) * 4.0;
    score += (speaker_changes.min(4) as f64) * 2.5;
    score += (silence_margins.min(2.0)) * 2.0;
    score.round().clamp(15.0, 96.0) as i32
}

/// Snap start/end times to word & sentence boundaries (never mid-word!), enforcing min/max clip duration.
pub fn snap_window_to_words(
    words: &[DeepgramWord],
    req_start: f64,
    req_end: f64,
    min_secs: f64,
    max_secs: f64,
) -> (f64, f64) {
    if words.is_empty() {
        let s = req_start.max(0.0);
        let e = (req_end.max(s + min_secs)).min(s + max_secs);
        return (round2(s), round2(e));
    }

    let first_t = words.first().unwrap().start;
    let last_t = words.last().unwrap().end;

    // Prefer sentence-ending punctuation right before start within +/-3.5s
    let mut s = words
        .iter()
        .enumerate()
        .filter(|(_, w)| (w.start - req_start).abs() <= 3.5)
        .min_by_key(|(idx, w)| {
            let prev_punct = if *idx == 0 {
                true
            } else {
                let p = words[idx - 1]
                    .punctuated_word
                    .as_deref()
                    .unwrap_or(&words[idx - 1].word);
                p.ends_with('.')
                    || p.ends_with('?')
                    || p.ends_with('!')
                    || (w.start - words[idx - 1].end >= 0.45)
            };
            let dist = ((w.start - req_start).abs() * 100.0) as i64;
            if prev_punct {
                dist - 200
            } else {
                dist
            }
        })
        .map(|(_, w)| w.start)
        .unwrap_or_else(|| {
            words
                .iter()
                .min_by(|a, b| {
                    (a.start - req_start)
                        .abs()
                        .partial_cmp(&(b.start - req_start).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|w| w.start)
                .unwrap_or(req_start.max(first_t))
        });

    let mut target_e = req_end.max(s + min_secs).min(s + max_secs).min(last_t);
    let mut e = words
        .iter()
        .filter(|w| w.end > s + min_secs * 0.7 && (w.end - target_e).abs() <= 4.0)
        .min_by_key(|w| {
            let pw = w.punctuated_word.as_deref().unwrap_or(&w.word);
            let is_end = pw.ends_with('.') || pw.ends_with('?') || pw.ends_with('!');
            let dist = ((w.end - target_e).abs() * 100.0) as i64;
            if is_end {
                dist - 200
            } else {
                dist
            }
        })
        .map(|w| w.end)
        .unwrap_or_else(|| {
            words
                .iter()
                .filter(|w| w.end > s + 1.0)
                .min_by(|a, b| {
                    (a.end - target_e)
                        .abs()
                        .partial_cmp(&(b.end - target_e).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|w| w.end)
                .unwrap_or(target_e)
        });

    s = s.max(0.0);
    target_e = (s + min_secs).min(last_t);
    if e < target_e {
        e = words
            .iter()
            .find(|w| w.end >= target_e)
            .map(|w| w.end)
            .unwrap_or(target_e);
    }
    if e - s > max_secs {
        e = words
            .iter()
            .rev()
            .find(|w| w.end <= s + max_secs)
            .map(|w| w.end)
            .unwrap_or(s + max_secs);
    }
    (round2(s), round2(e.max(s + 1.0)))
}

/// Extract token-bounded transcript window (`max_tokens`, default ~3000) with compact timestamps.
pub fn extract_transcript_window(
    words: &[DeepgramWord],
    start: f64,
    end: f64,
    max_tokens: usize,
) -> Value {
    let approx_max_chars = max_tokens.clamp(200, 6000) * 4;
    let slice: Vec<&DeepgramWord> = words
        .iter()
        .filter(|w| w.end >= start && w.start <= end)
        .collect();

    let mut paragraphs = Vec::new();
    let mut buf: Vec<&DeepgramWord> = Vec::new();
    let mut total_chars = 0usize;
    let mut truncated = false;

    for (i, &w) in slice.iter().enumerate() {
        buf.push(w);
        let pw = w.punctuated_word.as_deref().unwrap_or(&w.word);
        let pause_next = slice
            .get(i + 1)
            .map(|nx| nx.start - w.end >= 0.8)
            .unwrap_or(true);
        if buf.len() >= 35 || (pause_next && buf.len() >= 12) || i == slice.len() - 1 {
            let line = format!(
                "[{:.1}s-{:.1}s] {}",
                buf.first().unwrap().start,
                buf.last().unwrap().end,
                buf.iter()
                    .map(|x| x.punctuated_word.as_deref().unwrap_or(&x.word))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            if total_chars + line.len() > approx_max_chars {
                truncated = true;
                break;
            }
            total_chars += line.len() + 1;
            paragraphs.push(line);
            buf.clear();
        } else if pw.ends_with('\n') {
            buf.clear();
        }
    }

    json!({
        "start": round2(start),
        "end": round2(end),
        "lines_count": paragraphs.len(),
        "truncated": truncated,
        "text": paragraphs.join("\n")
    })
}

/// Validate, boundary-snap, dedup overlaps, dual-score, and flag score disagreements for `submit_clip_plan`.
pub fn validate_and_snap_clip_plan(
    words: &[DeepgramWord],
    duration: f64,
    energy_buckets: &HashMap<usize, f64>,
    submitted: Vec<SubmittedClipSpec>,
) -> Result<(Vec<SnappedClipItem>, Vec<String>)> {
    if submitted.is_empty() {
        anyhow::bail!("clip_plan must contain at least 1 clip");
    }
    if submitted.len() > 40 {
        anyhow::bail!("clip_plan exceeds maximum of 40 clips per call");
    }
    let dur = duration.max(words.last().map(|w| w.end).unwrap_or(60.0));
    let mut out: Vec<SnappedClipItem> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for (idx, item) in submitted.into_iter().enumerate() {
        if item.start < -0.1 || item.end <= item.start {
            anyhow::bail!(
                "Clip {} has invalid timing [{}, {}]: start must be >= 0 and < end",
                idx + 1,
                item.start,
                item.end
            );
        }
        if item.start > dur + 1.0 {
            anyhow::bail!(
                "Clip {} start {:.1}s exceeds video duration {:.1}s",
                idx + 1,
                item.start,
                dur
            );
        }
        if item.title.trim().is_empty() {
            anyhow::bail!("Clip {} is missing a non-empty title", idx + 1);
        }
        if !(0..=100).contains(&item.viral_score) {
            anyhow::bail!(
                "Clip {} viral_score {} must be in 0..=100",
                idx + 1,
                item.viral_score
            );
        }

        let (snapped_s, snapped_e) = snap_window_to_words(words, item.start, item.end, 10.0, 90.0);
        // Reject heavy overlaps against earlier clips in the same submitted plan
        let heavy_overlap = out.iter().any(|prev| {
            let inter = (prev.end.min(snapped_e) - prev.start.max(snapped_s)).max(0.0);
            let min_l = (prev.end - prev.start).min(snapped_e - snapped_s).max(1.0);
            inter / min_l > 0.75
        });
        if heavy_overlap {
            warnings.push(format!(
                "Deduped clip '{}' ([{:.1}s-{:.1}s]) due to >75% overlap with higher-ranked clip.",
                item.title, snapped_s, snapped_e
            ));
            continue;
        }

        let win_words: Vec<&DeepgramWord> = words
            .iter()
            .filter(|w| w.start >= snapped_s && w.end <= snapped_e)
            .collect();
        let (q_hits, ex_hits) = count_hook_phrases(&win_words);
        let rate = win_words.len() as f64 / (snapped_e - snapped_s).max(1.0);
        let bucket = (snapped_s / 10.0).floor() as usize;
        let energy = energy_buckets.get(&bucket).copied().unwrap_or(0.5);
        let sig_score = compute_signal_score(energy, rate, q_hits, ex_hits, 0, 1.0);
        let disagreement = (item.viral_score - sig_score).abs();
        if disagreement >= 30 {
            warnings.push(format!(
                "Score disagreement on '{}': agent={}, heuristic_signal={}",
                item.title, item.viral_score, sig_score
            ));
        }

        let segments = item
            .segments
            .unwrap_or_else(|| vec![(snapped_s, snapped_e)])
            .into_iter()
            .map(|(a, b)| snap_window_to_words(words, a, b, 3.0, 90.0))
            .collect();

        out.push(SnappedClipItem {
            clip_order: out.len() + 1,
            start: snapped_s,
            end: snapped_e,
            snapped_from: (round2(item.start), round2(item.end)),
            title: item.title.trim().to_string(),
            agent_score: item.viral_score,
            signal_score: sig_score,
            score_disagreement: disagreement,
            sub_scores: item.sub_scores,
            reason: item.reason,
            hook_text: item.hook_text.unwrap_or_default(),
            caption_style: item.caption_style.unwrap_or_else(|| "default".into()),
            layout: item.layout.unwrap_or_else(|| "auto".into()),
            ratio: item.ratio.unwrap_or_else(|| "9:16".into()),
            segments,
        });
    }

    if out.is_empty() {
        anyhow::bail!("All submitted clips were deduped; provide distinct non-overlapping windows");
    }
    Ok((out, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_boundaries_and_dedup() {
        let words: Vec<DeepgramWord> = [
            ("Why", 0.5, 0.9),
            ("founders", 0.95, 1.4),
            ("fail.", 1.45, 1.9),
            ("Here", 2.5, 2.8),
            ("is", 2.85, 3.0),
            ("the", 3.05, 3.2),
            ("secret", 3.25, 3.8),
            ("truth!", 3.85, 4.4),
            ("Never", 5.0, 5.4),
            ("quit", 5.45, 5.8),
            ("early.", 5.85, 16.5),
            ("Move", 20.0, 20.5),
            ("fast.", 20.55, 34.0),
        ]
        .into_iter()
        .map(|(w, s, e)| DeepgramWord {
            word: w.into(),
            start: s,
            end: e,
            confidence: 0.95,
            punctuated_word: Some(w.into()),
            speaker: None,
        })
        .collect();

        let (s, e) = snap_window_to_words(&words, 2.6, 15.8, 10.0, 60.0);
        // Snapped cleanly to sentence break after "fail." (2.5) and end of "early." (16.5)
        assert!((s - 2.5).abs() < 0.05);
        assert!(e >= 12.5);

        let plan = vec![
            SubmittedClipSpec {
                start: 2.6,
                end: 16.0,
                title: "Founders Secret".into(),
                viral_score: 88,
                sub_scores: SubScores {
                    hook: 22,
                    retention: 22,
                    emotion: 22,
                    shareability: 22,
                },
                reason: "Strong hook".into(),
                hook_text: Some("The secret truth".into()),
                caption_style: None,
                layout: None,
                ratio: None,
                segments: None,
            },
            SubmittedClipSpec {
                start: 2.7,
                end: 16.1,
                title: "Duplicate".into(),
                viral_score: 60,
                sub_scores: SubScores {
                    hook: 15,
                    retention: 15,
                    emotion: 15,
                    shareability: 15,
                },
                reason: "Dup".into(),
                hook_text: None,
                caption_style: None,
                layout: None,
                ratio: None,
                segments: None,
            },
        ];
        let (snapped, warnings) =
            validate_and_snap_clip_plan(&words, 35.0, &HashMap::new(), plan).unwrap();
        assert_eq!(snapped.len(), 1);
        assert!(warnings.iter().any(|w| w.contains("Deduped")));
    }
}
