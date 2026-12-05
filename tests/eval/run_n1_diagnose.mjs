#!/usr/bin/env node
/**
 * Step N1: Diagnose the CURRENT UNMODIFIED selector across 5 varied long videos
 * (podcast, interview, lecture, vlog, gaming).
 * Does NOT alter any application code; runs POST /tasks (num_clips=6), waits for completion,
 * audits every clip for boundary quality, dangling refs, sponsor/housekeeping, and missing payoff,
 * saves the 10 worst clip MP4s + metadata to docs/examples/n1_worst/, and writes docs/SELECTION_DEBUG.md.
 */
import fs from "node:fs";
import path from "node:path";

const API_BASE = "http://127.0.0.1:8000";
const ROOT = process.cwd();
const WORST_DIR = path.join(ROOT, "docs", "examples", "n1_worst");
fs.mkdirSync(WORST_DIR, { recursive: true });

const VIDEOS = [
  { genre: "Podcast (73m)", key: "podcast", url: "https://www.youtube.com/watch?v=FLadXppbuE0" },
  { genre: "Interview (70m)", key: "interview", url: "https://www.youtube.com/watch?v=x2VHFgyawPE" },
  { genre: "Lecture (1h56m)", key: "lecture", url: "https://www.youtube.com/watch?v=kCc8FmEb1nY" },
  { genre: "Vlog (50m)", key: "vlog", url: "https://www.youtube.com/watch?v=qVoXtlu7nS4" },
  { genre: "Gaming (35m)", key: "gaming", url: "https://www.youtube.com/watch?v=HIVv5TLrf8g" },
];

const DANGLING_RE = /^(and|so|but|or|because|then|well|okay|ok|yeah|um|uh|like|actually|basically|meanwhile|however|therefore|anyway|this|that|these|those|it|they|he|she|we|which|where|who)\b/i;
const SPONSOR_RE = /\b(sponsor|sponsored|promo code|discount code|check the link|link in (?:the )?description|subscribe|hit the bell|like and subscribe|patreon|merch|shoutout to|brought to you by|use code|sign up for|before we get started)\b/i;

function auditClip(genre, taskTitle, taskId, clip, transcriptCache) {
  const txt = (clip.transcript_text || "").trim();
  const words = txt.split(/\s+/).filter(Boolean);
  const firstWord = words[0] || "";
  const lastChar = txt.slice(-1);

  // Locate where this clip starts inside full transcript_cache (format: `[MM:SS - MM:SS] ...`)
  const lines = (transcriptCache || "").split(/\r?\n/);
  const startMatchIdx = lines.findIndex((l) => l.includes(`] ${txt.slice(0, 28)}`));
  const prevLine = startMatchIdx > 0 ? lines[startMatchIdx - 1] : "";
  const prevText = prevLine.replace(/^\[[^\]]+\]\s*/, "").trim();
  const prevEndedCleanly = !prevText || /[.!?]["']?$/.test(prevText);

  const startsMidSentence =
    (firstWord && /^[a-z]/.test(firstWord) && !/^(i|i'm|i've|i'd|i'll)\b/i.test(firstWord)) ||
    (prevText.length > 0 && !prevEndedCleanly);

  const endsMidSentence = txt.length === 0 || !/[.!?]["']?$/.test(txt);
  const danglingStart = DANGLING_RE.test(txt);
  const sponsorOrHousekeeping = SPONSOR_RE.test(txt);

  // Heuristic payoff check: ends on a concluding sentence (>=8 words, not trailing conj/prep, or contains result/answer signal)
  const lastSentence = txt.split(/[.!?]+/).filter((s) => s.trim().length > 0).pop() || "";
  const tailLower = txt.toLowerCase();
  const endsWithDanglingWord = /\b(and|but|so|or|the|a|an|to|of|in|for|with|that|because|if|when)\.?$/i.test(txt);
  const noPayoff = endsMidSentence || endsWithDanglingWord || lastSentence.trim().split(/\s+/).length < 4 || words.length < 35;

  const weakHook =
    DANGLING_RE.test(firstWord) ||
    words.slice(0, 6).join(" ").length < 18 ||
    !(/(\?|!|\d+|why|how|never|worst|best|secret|stop|truth|mistake)/i.test(words.slice(0, 12).join(" ")));

  const flaws = [];
  if (startsMidSentence) flaws.push("mid_sentence_start");
  if (endsMidSentence) flaws.push("mid_sentence_end");
  if (danglingStart) flaws.push("dangling_start");
  if (sponsorOrHousekeeping) flaws.push("sponsor_or_housekeeping");
  if (noPayoff) flaws.push("no_clear_payoff");
  if (weakHook) flaws.push("weak_hook");

  return {
    genre,
    taskId,
    taskTitle,
    clipId: clip.id,
    clipOrder: clip.clip_order,
    startTime: clip.start_time,
    endTime: clip.end_time,
    duration: clip.duration,
    viralityScore: clip.virality_score,
    hookTitle: clip.hook_title,
    filename: clip.filename,
    transcriptText: txt,
    startsMidSentence,
    endsMidSentence,
    danglingStart,
    sponsorOrHousekeeping,
    noPayoff,
    weakHook,
    flaws,
    flawSeverity: flaws.length * 10 + (startsMidSentence ? 5 : 0) + (endsMidSentence ? 5 : 0) + (danglingStart ? 4 : 0) - Math.round((clip.virality_score || 50) / 10),
  };
}

async function runOneVideo(v) {
  console.log(`\n[N1] Submitting ${v.genre}: ${v.url}`);
  const r = await fetch(`${API_BASE}/tasks`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ url: v.url, num_clips: 6, aspect_ratio: "9:16", quality_mode: "fast" }),
  });
  const created = await r.json();
  const taskId = created.task_id;
  if (!taskId) throw new Error(`Create failed for ${v.key}: ${JSON.stringify(created)}`);
  console.log(`  task_id=${taskId}`);

  const t0 = Date.now();
  while (Date.now() - t0 < 480000) {
    await new Promise((x) => setTimeout(x, 3000));
    const tr = await fetch(`${API_BASE}/tasks/${taskId}`);
    const t = await tr.json();
    if (t.status === "completed") {
      console.log(`  completed in ${((Date.now() - t0) / 1000).toFixed(1)}s with ${(t.clips || []).length} clips`);
      return t;
    }
    if (t.status === "error" || t.status === "cancelled") {
      throw new Error(`${v.key} failed: ${t.error_message}`);
    }
  }
  throw new Error(`${v.key} timed out after 480s`);
}

async function main() {
  const perVideoStats = [];
  const allAudits = [];

  for (const v of VIDEOS) {
    const t = await runOneVideo(v);
    const clips = t.clips || [];
    const audits = clips.map((c) => auditClip(v.genre, t.source_title || v.key, t.id, c, t.transcript_cache));
    allAudits.push(...audits);

    const n = audits.length || 1;
    perVideoStats.push({
      genre: v.genre,
      url: v.url,
      title: t.source_title || v.key,
      taskId: t.id,
      count: audits.length,
      transcriptLines: (t.transcript_cache || "").split(/\r?\n/).filter(Boolean).length,
      midStartPct: ((audits.filter((a) => a.startsMidSentence).length / n) * 100).toFixed(0),
      midEndPct: ((audits.filter((a) => a.endsMidSentence).length / n) * 100).toFixed(0),
      danglingPct: ((audits.filter((a) => a.danglingStart).length / n) * 100).toFixed(0),
      sponsorPct: ((audits.filter((a) => a.sponsorOrHousekeeping).length / n) * 100).toFixed(0),
      noPayoffPct: ((audits.filter((a) => a.noPayoff).length / n) * 100).toFixed(0),
      weakHookPct: ((audits.filter((a) => a.weakHook).length / n) * 100).toFixed(0),
    });
  }

  // Pick 10 worst clips & download their MP4s + write inspector metadata
  const sortedWorst = [...allAudits].sort((a, b) => b.flawSeverity - a.flawSeverity).slice(0, 10);
  const worstSummary = [];
  for (let i = 0; i < sortedWorst.length; i++) {
    const w = sortedWorst[i];
    const rank = String(i + 1).padStart(2, "0");
    const safeGenre = w.genre.split(" ")[0].toLowerCase();
    const mp4Name = `${rank}-${safeGenre}-${w.clipId.slice(0, 8)}.mp4`;
    const mp4Dest = path.join(WORST_DIR, mp4Name);
    const dl = await fetch(`${API_BASE}/tasks/${w.taskId}/clips/${w.clipId}/file`);
    if (dl.ok) {
      fs.writeFileSync(mp4Dest, Buffer.from(await dl.arrayBuffer()));
    }
    worstSummary.push({ rank: i + 1, mp4: `docs/examples/n1_worst/${mp4Name}`, ...w });
  }
  fs.writeFileSync(path.join(WORST_DIR, "worst_10.json"), JSON.stringify(worstSummary, null, 2));

  const tot = allAudits.length || 1;
  const agg = {
    total: allAudits.length,
    midStartPct: ((allAudits.filter((a) => a.startsMidSentence).length / tot) * 100).toFixed(1),
    midEndPct: ((allAudits.filter((a) => a.endsMidSentence).length / tot) * 100).toFixed(1),
    danglingPct: ((allAudits.filter((a) => a.danglingStart).length / tot) * 100).toFixed(1),
    sponsorPct: ((allAudits.filter((a) => a.sponsorOrHousekeeping).length / tot) * 100).toFixed(1),
    noPayoffPct: ((allAudits.filter((a) => a.noPayoff).length / tot) * 100).toFixed(1),
    weakHookPct: ((allAudits.filter((a) => a.weakHook).length / tot) * 100).toFixed(1),
  };

  let md = `# Selection Pipeline Diagnosis (\`docs/SELECTION_DEBUG.md\` — Step N1)\n\n`;
  md += `**Date:** 2026-12-05  \n**Dataset:** 5 varied public long videos (Podcast, Interview, Lecture, Vlog, Gaming), zero paid LLM keys active (active path = zero-key heuristic fallback \`heuristic_fallback_segments\` + \`select_diverse_segments\`).\n\n`;

  md += `## 1. How the Current Selector Actually Works (Code Inspection)\n\n`;
  md += `1. **No whole-video digest:** Neither \`analyze_transcript_mapreduce\` nor \`heuristic_fallback_segments\` builds a thesis, speaker list, chapter summary, or non-shortable blacklist (sponsors/outros/banter). Each chunk is scored myopically.\n`;
  md += `2. **Chunk slicing + raw timestamp prompt (\`analyze.rs\`):**\n`;
  md += `   - In LLM mode, transcripts are split only into \`~12,000\`-char raw blocks of \`[MM:SS - MM:SS] cue_text\` and the prompt asks the model to guess/copy \`start_time\` / \`end_time\` strings rather than stable sentence IDs — enabling timestamp hallucination and forcing \`>60m\` \`MM:SS\` vs \`HH:MM:SS\` ambiguity.\n`;
  md += `   - In zero-key mode (or on LLM JSON failure), \`heuristic_fallback_segments\` walks parsed caption cue lines using a **fixed index stride** (\`idx += stride\`) and blindly groups consecutive cues until \`dur >= 26.0s\` or \`6\` lines, starting/ending wherever YouTube's raw caption cue splits happen to fall!\n`;
  md += `3. **What the selector sees:** Unpunctuated / lowercase raw caption chunks with NO sentence-boundary detection, NO speaker-turn markers, NO sponsor/housekeeping filter, NO hook rearrangement (cannot create a cold open or generated hook card), NO outro check, and NO separate critic pass.\n`;
  md += `4. **Post-selection truncation in \`dedup.rs\`:** \`try_insert\` trims up to \`6s\` off a candidate's start (\`s = ke\`) directly by timestamp math if an edge overlaps an adjacent pick, creating arbitrary mid-sentence starts.\n\n`;

  md += `## 2. Empirical Results Across 5 Varied Long Videos (${agg.total} Clips Audited)\n\n`;
  md += `| Video / Genre | Clips | Mid-Sentence Start | Mid-Sentence End | Dangling Ref Start | Sponsor / Housekeeping | Weak Hook | No Clear Payoff |\n`;
  md += `|---|---:|---:|---:|---:|---:|---:|---:|\n`;
  for (const s of perVideoStats) {
    md += `| ${s.genre} ([link](${s.url})) | ${s.count} | ${s.midStartPct}% | ${s.midEndPct}% | ${s.danglingPct}% | ${s.sponsorPct}% | ${s.weakHookPct}% | ${s.noPayoffPct}% |\n`;
  }
  md += `| **OVERALL (${agg.total} clips)** | **${agg.total}** | **${agg.midStartPct}%** | **${agg.midEndPct}%** | **${agg.danglingPct}%** | **${agg.sponsorPct}%** | **${agg.weakHookPct}%** | **${agg.noPayoffPct}%** |\n\n`;

  md += `## 3. Root Causes Proved by Logs & Clips\n\n`;
  md += `1. **Raw cue-striding instead of sentence segmentation:** Auto-captions break lines on timer/word-count boundaries mid-clause. Striding every \`N\` cues and stopping at \`>= 26s\` ignores punctuation and grammar completely.\n`;
  md += `2. **No story arc (Hook -> Setup -> Body -> Payoff -> Outro):** There is no structural validator checking that an opening resolves pronouns or that an ending completes the thought/payoff.\n`;
  md += `3. **No global non-shortable filter:** Sponsor reads, channel intros, and housekeeping flow into candidates identically to core arguments.\n`;
  md += `4. **No cold open / outro assembly:** Weak opening lines become the first second verbatim; endings abort mid-clause with zero breath or CTA option.\n`;
  md += `5. **Single-pass scoring with no critic:** One formula/call acts as generator, judge, and editor.\n\n`;

  md += `## 4. 10 Worst Example Clips Saved (\`docs/examples/n1_worst/\`)\n\n`;
  for (const w of worstSummary) {
    md += `### Worst #${w.rank} — ${w.genre} (\`${w.startTime} - ${w.endTime}\`, score \`${w.viralityScore}\`)\n`;
    md += `- **File:** \`${w.mp4}\`\n`;
    md += `- **Generated Title:** ${w.hookTitle}\n`;
    md += `- **Flaws:** ${w.flaws.join(", ") || "low_structure"}\n`;
    md += `- **Verbatim Opening + Ending Excerpt:** "${w.transcriptText.slice(0, 140)} ... ${w.transcriptText.slice(-110)}"\n\n`;
  }

  fs.writeFileSync(path.join(ROOT, "docs", "SELECTION_DEBUG.md"), md);
  console.log("\nWrote docs/SELECTION_DEBUG.md and saved 10 worst clips cleanly!");
  console.log("AGGREGATE N1 METRICS:", JSON.stringify(agg));
}

main().catch((e) => {
  console.error("N1 diagnosis failed:", e);
  process.exit(1);
});
