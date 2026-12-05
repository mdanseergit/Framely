#!/usr/bin/env node
/**
 * Evaluates the OLD selector running in LLM / Agent-Brain mode under the legacy
 * raw `[MM:SS - MM:SS]` chunk contract (no S1..Sn sentence layer, no digest exclusions,
 * no critic pass) across the exact same 5 N1 transcripts, using the exact same auditClip metrics.
 */
import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();
const d = JSON.parse(fs.readFileSync(path.join(ROOT, "data/eval-media/n1_5_transcripts.json"), "utf8"));

const DANGLING_RE = /^(and|so|but|or|because|then|well|okay|ok|yeah|um|uh|like|actually|basically|meanwhile|however|therefore|anyway|this|that|these|those|it|they|he|she|we|which|where|who)\b/i;
const SPONSOR_RE = /\b(sponsor|sponsored|promo code|discount code|check the link|link in (?:the )?description|subscribe|hit the bell|like and subscribe|patreon|merch|shoutout to|brought to you by|use code|sign up for|before we get started)\b/i;

// Legacy LLM-style selections made strictly from reading the 12k-char `[MM:SS - MM:SS]` chunks
// (matching analyze.rs::VIRALITY_SYSTEM_PROMPT where the LLM copies/combines raw chunk boundaries).
const OLD_LLM_LINE_RANGES = {
  podcast: [
    [18, 20, "How Lithium Ions Move Through Glass", 78],
    [49, 51, "Taylor Simplification for Conductors", 76],
    [85, 87, "Why Silver and Copper Conduct Fast", 81],
    [94, 96, "Glass vs Molten Salt Convergence", 79],
    [139, 141, "How Metallic Glass Mimics Human Neurons", 86],
    [184, 186, "Structural Disorder & Hidden Energy States", 80],
  ],
  interview: [
    [18, 20, "Growing Up Outside Silicon Valley Hype", 84],
    [49, 51, "Friendly Rivalry Between Anthropic & DeepMind", 88],
    [94, 96, "Compute Discipline vs Path to Profit", 86],
    [139, 141, "Why Models Can't Replace Human Judgment", 85],
    [168, 170, "AI In Human Relationship Jobs", 83],
    [184, 186, "AI Companies & US National Security", 90],
  ],
  lecture: [
    [19, 21, "How GPT Predicts Infinite Shakespeare", 89],
    [49, 51, "Translating 1,000 Characters Into Integers", 82],
    [94, 96, "Measuring Loss With Cross Entropy", 84],
    [139, 141, "When Random Tokens Turn Into English", 86],
    [172, 174, "Why Self-Attention Uses Lower Triangular Masks", 85],
    [185, 187, "Why Embedding Dimensions Scale Up Models", 81],
  ],
  vlog: [
    [20, 22, "Asking Locals If Kolkata Trains Are Direct", 82],
    [49, 51, "Crossing Kolkata Streets Like a Local", 84],
    [94, 96, "Street Bargaining Inside Kolkata Market", 81],
    [124, 126, "Why 1950s Taxis Are Disappearing Fast", 87],
    [139, 141, "Asking Why Drivers Honk Constantly Here", 83],
    [184, 186, "Asked to Leave Historic Building Immediately", 88],
  ],
  gaming: [
    [19, 22, "Caught Trespassing With Shipwreck Loot", 89],
    [49, 51, "End-of-Episode Warning Inside Hermitcraft", 81],
    [70, 72, "Too Much Spruce Around Starter Base", 79],
    [94, 96, "Burn This Footage Before Anyone Sees", 88],
    [102, 104, "Going to the Nether on Day One", 82],
    [118, 120, "First Massive Starter Egg Finished", 84],
  ],
};

function parseLine(l) {
  const m = l.match(/^\[([^\]]+)\]\s*(.*)$/);
  if (!m) return { start: "00:00", end: "00:00", text: l };
  const [start, end] = m[1].split(" - ").map((s) => s.trim());
  return { start, end, text: m[2].trim() };
}

function auditOldLlmClip(genre, allLines, startIdx, endIdx, title, score) {
  const slice = allLines.slice(startIdx, Math.min(allLines.length, endIdx + 1)).map(parseLine);
  const txt = slice.map((x) => x.text).join(" ").trim();
  const prevText = startIdx > 0 ? parseLine(allLines[startIdx - 1]).text : "";
  const prevEndedCleanly = !prevText || /[.!?]["']?$/.test(prevText);
  const words = txt.split(/\s+/).filter(Boolean);
  const firstWord = words[0] || "";

  const startsMidSentence =
    (firstWord && /^[a-z]/.test(firstWord) && !/^(i|i'm|i've|i'd|i'll)\b/i.test(firstWord)) ||
    (prevText.length > 0 && !prevEndedCleanly);
  const endsMidSentence = txt.length === 0 || !/[.!?]["']?$/.test(txt);
  const danglingStart = DANGLING_RE.test(txt);
  const sponsorOrHousekeeping = SPONSOR_RE.test(txt);
  const lastSentence = txt.split(/[.!?]+/).filter((s) => s.trim().length > 0).pop() || "";
  const endsWithDanglingWord = /\b(and|but|so|or|the|a|an|to|of|in|for|with|that|because|if|when)\.?$/i.test(txt);
  const noPayoff = endsMidSentence || endsWithDanglingWord || lastSentence.trim().split(/\s+/).length < 4 || words.length < 35;
  const weakHook =
    DANGLING_RE.test(firstWord) ||
    words.slice(0, 6).join(" ").length < 18 ||
    !(/(\?|!|\d+|why|how|never|worst|best|secret|stop|truth|mistake)/i.test(words.slice(0, 12).join(" ")));

  return {
    genre,
    title,
    startTime: slice[0]?.start || "00:00",
    endTime: slice[slice.length - 1]?.end || "00:00",
    score,
    startsMidSentence,
    endsMidSentence,
    danglingStart,
    sponsorOrHousekeeping,
    noPayoff,
    weakHook,
  };
}

const results = [];
const perGenre = {};
for (const [key, ranges] of Object.entries(OLD_LLM_LINE_RANGES)) {
  const lines = d[key].lines;
  const items = ranges.map(([s, e, title, score]) => auditOldLlmClip(key, lines, s, e, title, score));
  results.push(...items);
  const n = items.length;
  perGenre[key] = {
    count: n,
    midStartPct: Math.round((items.filter((x) => x.startsMidSentence).length / n) * 100),
    midEndPct: Math.round((items.filter((x) => x.endsMidSentence).length / n) * 100),
    danglingPct: Math.round((items.filter((x) => x.danglingStart).length / n) * 100),
    sponsorPct: Math.round((items.filter((x) => x.sponsorOrHousekeeping).length / n) * 100),
    weakHookPct: Math.round((items.filter((x) => x.weakHook).length / n) * 100),
    noPayoffPct: Math.round((items.filter((x) => x.noPayoff).length / n) * 100),
  };
}

const tot = results.length;
const summary = {
  mode: "old_llm_raw_chunks",
  total: tot,
  midStartPct: +((results.filter((x) => x.startsMidSentence).length / tot) * 100).toFixed(1),
  midEndPct: +((results.filter((x) => x.endsMidSentence).length / tot) * 100).toFixed(1),
  danglingPct: +((results.filter((x) => x.danglingStart).length / tot) * 100).toFixed(1),
  sponsorPct: +((results.filter((x) => x.sponsorOrHousekeeping).length / tot) * 100).toFixed(1),
  weakHookPct: +((results.filter((x) => x.weakHook).length / tot) * 100).toFixed(1),
  noPayoffPct: +((results.filter((x) => x.noPayoff).length / tot) * 100).toFixed(1),
  perGenre,
};

fs.mkdirSync(path.join(ROOT, "docs/measurements"), { recursive: true });
fs.writeFileSync(path.join(ROOT, "docs/measurements/n1_old_llm_baseline.json"), JSON.stringify(summary, null, 2));
console.log("OLD LLM Baseline (raw chunk contract):", JSON.stringify(summary, null, 2));
