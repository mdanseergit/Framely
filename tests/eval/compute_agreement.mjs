#!/usr/bin/env node
/**
 * Computes precision, recall, F1, raw accuracy, and Cohen's kappa per metric between
 * `tests/eval/human_labels.json` (human reviewer ground truth) and the frozen evaluator
 * (`docs/measurements/clip_quality_rebaseline.json` or supplied `--eval <path>`), plus lists
 * every disagreement with full transcript text so over-strict rules can be audited empirically.
 */
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "..", "..");

function getArg(name) {
  const idx = process.argv.indexOf(name);
  return idx >= 0 ? process.argv[idx + 1] : null;
}

const labelsPath = getArg("--labels") || path.join(ROOT, "tests", "eval", "human_labels.json");
const evalPath = getArg("--eval") || path.join(ROOT, "docs", "measurements", "clip_quality_rebaseline.json");

if (!fs.existsSync(labelsPath)) {
  console.error(`Missing human labels file: ${labelsPath}`);
  process.exit(1);
}

const humanDoc = JSON.parse(fs.readFileSync(labelsPath, "utf8"));
const evalDoc = JSON.parse(fs.readFileSync(evalPath, "utf8"));

const byId = new Map((evalDoc.clips || []).map((c) => [c.clip_id, c]));
const pairs = (humanDoc.labels || [])
  .filter((h) => h.verdict === "good" || h.verdict === "bad")
  .map((h) => ({ h, e: byId.get(h.clip_id) }))
  .filter((x) => Boolean(x.e));

if (pairs.length === 0) {
  console.error("No matching labeled clip_ids found between human_labels.json and evaluator output.");
  process.exit(1);
}

function statsFor(name, hPred, ePred) {
  let tp = 0,
    fp = 0,
    fn = 0,
    tn = 0;
  const disagreements = [];
  for (const { h, e } of pairs) {
    const hv = Boolean(hPred(h));
    const ev = Boolean(ePred(e));
    if (hv && ev) tp++;
    else if (!hv && ev) {
      fp++;
      disagreements.push({ clip_id: h.clip_id, type: "eval_passed_human_rejected", hook: e.hook_title, reason: h.reason, text: e.whisper_text });
    } else if (hv && !ev) {
      fn++;
      disagreements.push({ clip_id: h.clip_id, type: "eval_rejected_human_accepted", hook: e.hook_title, reason: h.reason, text: e.whisper_text });
    } else tn++;
  }
  const n = pairs.length;
  const acc = (tp + tn) / n;
  const prec = tp + fp > 0 ? tp / (tp + fp) : 1;
  const rec = tp + fn > 0 ? tp / (tp + fn) : 1;
  const f1 = prec + rec > 0 ? (2 * prec * rec) / (prec + rec) : 0;

  const pYesH = (tp + fn) / n;
  const pYesE = (tp + fp) / n;
  const pe = pYesH * pYesE + (1 - pYesH) * (1 - pYesE);
  const kappa = pe < 1 ? (acc - pe) / (1 - pe) : 1;

  return {
    metric: name,
    n,
    tp,
    fp,
    fn,
    tn,
    accuracy_pct: +(acc * 100).toFixed(1),
    precision_pct: +(prec * 100).toFixed(1),
    recall_pct: +(rec * 100).toFixed(1),
    f1_pct: +(f1 * 100).toFixed(1),
    cohens_kappa: +kappa.toFixed(3),
    disagreements,
  };
}

const metrics = [
  statsFor(
    "overall_good_vs_bad",
    (h) => h.verdict === "good",
    (e) => Boolean(e.starts_clean && e.ends_clean && e.hook_present && e.payoff_present && !e.weak_hook && !e.sponsor_overlap)
  ),
  statsFor("starts_clean", (h) => h.starts_clean, (e) => e.starts_clean),
  statsFor("ends_clean", (h) => h.ends_clean, (e) => e.ends_clean),
  statsFor("hook_present", (h) => h.hook_present, (e) => e.hook_present),
  statsFor("payoff_present", (h) => h.payoff_present, (e) => e.payoff_present),
];

console.log(JSON.stringify({ evaluator_version: evalDoc.evaluator_version, labeled: pairs.length, metrics }, null, 2));
