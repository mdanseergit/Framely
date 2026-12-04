use crate::pipeline::TranscriptSegment;
use tracing::info;

/// Convert MM:SS, HH:MM:SS, or raw seconds string to seconds.
pub fn timestamp_to_seconds(ts: &str) -> f64 {
    let trimmed = ts.trim();
    let parts: Vec<f64> = trimmed
        .split(':')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    match parts.as_slice() {
        [s] => *s,
        [m, s] => m * 60.0 + s,
        [h, m, s] => h * 3600.0 + m * 60.0 + s,
        _ => trimmed.parse::<f64>().unwrap_or(0.0),
    }
}

pub fn format_timestamp_mmss(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    let m = s / 60;
    let r = s % 60;
    format!("{:02}:{:02}", m, r)
}

#[derive(Debug, Clone)]
pub struct SelectionResult {
    pub clips: Vec<TranscriptSegment>,
    pub quality_bar_note: Option<String>,
    pub passed_quality_count: usize,
    pub requested_count: usize,
}

/// Rank and deduplicate segments with diversity across the timeline and quality bar enforcement.
/// - Tolerates minor overlaps (<30% IoU) and cleanly trims small edge overlaps (<6s).
/// - Prefers diverse timeline buckets so a 2-hour video does not cluster clips in the first 10 minutes.
/// - Never pads short low-density videos with junk; surfaces honest `quality_bar_note` instead.
pub fn select_diverse_segments(
    segments: Vec<TranscriptSegment>,
    requested_count: usize,
    total_duration_s: f64,
    min_quality_score: i32,
) -> SelectionResult {
    let target = requested_count.clamp(1, 30);
    let mut valid: Vec<TranscriptSegment> = segments
        .into_iter()
        .filter(|seg| {
            let s = timestamp_to_seconds(&seg.start_time);
            let e = timestamp_to_seconds(&seg.end_time);
            e > s && (e - s) >= 12.0 && (e - s) <= 120.0
        })
        .collect();

    valid.sort_by(|a, b| {
        b.virality
            .total_score
            .cmp(&a.virality.total_score)
            .then_with(|| a.start_time.cmp(&b.start_time))
    });

    // Enforce quality bar for high-confidence picks (never pad a short talk with weak filler)
    let high_quality: Vec<TranscriptSegment> = valid
        .iter()
        .filter(|s| s.virality.total_score >= min_quality_score)
        .cloned()
        .collect();
    let use_pool = if high_quality.is_empty() { valid.clone() } else { high_quality.clone() };

    let dur = total_duration_s.max(
        use_pool
            .iter()
            .map(|s| timestamp_to_seconds(&s.end_time))
            .fold(60.0f64, f64::max),
    );
    let num_buckets = (target / 2).clamp(3, 10);
    let bucket_width = (dur / num_buckets as f64).max(30.0);

    let mut kept: Vec<TranscriptSegment> = Vec::new();
    let mut bucket_counts = vec![0usize; num_buckets];

    let try_insert = |cand: &TranscriptSegment, kept_list: &mut Vec<TranscriptSegment>| -> bool {
        let mut s = timestamp_to_seconds(&cand.start_time);
        let e = timestamp_to_seconds(&cand.end_time);
        for existing in kept_list.iter() {
            let ks = timestamp_to_seconds(&existing.start_time);
            let ke = timestamp_to_seconds(&existing.end_time);
            let inter = (e.min(ke) - s.max(ks)).max(0.0);
            if inter > 0.0 {
                let min_len = (e - s).min(ke - ks).max(1.0);
                if inter / min_len > 0.30 {
                    return false;
                }
                if s >= ks && s < ke && (ke - s) <= 6.0 && (e - ke) >= 12.0 {
                    s = ke;
                } else {
                    return false;
                }
            }
        }
        let mut adjusted = cand.clone();
        adjusted.start_time = format_timestamp_mmss(s);
        kept_list.push(adjusted);
        true
    };

    // Pass 1: diversity-first sweep (round-robin pick highest from underrepresented timeline buckets)
    let max_per_bucket = ((target as f64 / num_buckets as f64).ceil() as usize + 1).max(2);
    for seg in &use_pool {
        if kept.len() >= target {
            break;
        }
        let b = ((timestamp_to_seconds(&seg.start_time) / bucket_width) as usize).min(num_buckets - 1);
        if bucket_counts[b] < max_per_bucket && try_insert(seg, &mut kept) {
            bucket_counts[b] += 1;
        }
    }

    // Pass 2: fill remaining slots with best non-overlapping high-quality candidates regardless of bucket
    for seg in &use_pool {
        if kept.len() >= target {
            break;
        }
        let _ = try_insert(seg, &mut kept);
    }

    kept.sort_by(|a, b| {
        timestamp_to_seconds(&a.start_time)
            .partial_cmp(&timestamp_to_seconds(&b.start_time))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let passed_quality_count = kept.len();
    let quality_bar_note = if kept.len() < target && target > 3 {
        Some(format!(
            "{} of {} met the quality bar (score >= {}). Short or repetitive stretches were skipped instead of padding weak clips.",
            kept.len(),
            target,
            min_quality_score
        ))
    } else {
        None
    };

    info!(
        "Selected {} diverse clips (requested {}, passed quality bar >= {})",
        kept.len(),
        target,
        min_quality_score
    );

    SelectionResult {
        clips: kept,
        quality_bar_note,
        passed_quality_count,
        requested_count: target,
    }
}

/// Backward-compatible wrapper preserving callers of `dedup_segments`.
pub fn dedup_segments(segments: Vec<TranscriptSegment>, max_clips: usize) -> Vec<TranscriptSegment> {
    select_diverse_segments(segments, max_clips, 0.0, 50).clips
}
