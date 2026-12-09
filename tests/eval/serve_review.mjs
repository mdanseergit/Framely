#!/usr/bin/env node
/**
 * Local 20-clip blind review server for `docs/clip-review.html`.
 * Serves 10 evaluator-clean + 10 evaluator-not-clean baseline clips (seed 20261209,
 * shuffled so verdicts stay hidden in UI until submitted), streams MP4 files read-only
 * from `--media-root <dir>` with Range support, and optionally saves submitted text labels
 * directly to `tests/eval/human_labels.json` via POST /save-labels.
 */
import http from "node:http";
import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "..", "..");
const SEED = 20261209;
const PORT = Number(process.env.REVIEW_PORT || 5199);

function getArg(name) {
  const idx = process.argv.indexOf(name);
  return idx >= 0 ? process.argv[idx + 1] : null;
}

const mediaRoot = getArg("--media-root") || process.env.FRAMELY_MEDIA_ROOT || path.join(ROOT, "backend");
const baselinePath = path.join(ROOT, "docs", "measurements", "clip_quality_rebaseline.json");

function mulberry32(seed) {
  let a = seed >>> 0;
  return function () {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function shuffleWithSeed(arr, seed) {
  const out = [...arr];
  const rng = mulberry32(seed);
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(rng() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

function autoVerdict(c) {
  return Boolean(c.starts_clean && c.ends_clean && c.hook_present && c.payoff_present && !c.weak_hook && !c.sponsor_overlap);
}

const baseline = JSON.parse(fs.readFileSync(baselinePath, "utf8"));
const sorted = [...(baseline.clips || [])].sort((a, b) => a.clip_id.localeCompare(b.clip_id));
const cleanPick = shuffleWithSeed(sorted.filter(autoVerdict), SEED).slice(0, 10);
const failPick = shuffleWithSeed(sorted.filter((c) => !autoVerdict(c)), SEED).slice(0, 10);
const mixedSample = shuffleWithSeed([...cleanPick, ...failPick], SEED);

const videoById = new Map();
const payloadSample = mixedSample.map((c, idx) => {
  const rel = String(c.file_path || "");
  const full = path.isAbsolute(rel) ? rel : path.join(mediaRoot, rel);
  videoById.set(c.clip_id, full);
  return {
    clip_id: c.clip_id,
    task_id: c.task_id,
    source_title: c.source_title,
    source_url: c.source_url,
    start_time: c.start_time,
    end_time: c.end_time,
    duration: c.duration,
    hook_title: c.hook_title,
    whisper_text: c.whisper_text,
    starts_clean: c.starts_clean,
    ends_clean: c.ends_clean,
    hook_present: c.hook_present,
    payoff_present: c.payoff_present,
    weak_hook: c.weak_hook,
    sponsor_overlap: c.sponsor_overlap,
    video_url: `/clip-media/${encodeURIComponent(c.clip_id)}.mp4?idx=${idx + 1}`,
  };
});

const server = http.createServer((req, res) => {
  const u = new URL(req.url || "/", `http://127.0.0.1:${PORT}`);

  if (u.pathname === "/" || u.pathname === "/clip-review.html" || u.pathname === "/docs/clip-review.html") {
    res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
    fs.createReadStream(path.join(ROOT, "docs", "clip-review.html")).pipe(res);
    return;
  }

  if (u.pathname === "/review-sample.json") {
    res.writeHead(200, { "Content-Type": "application/json; charset=utf-8" });
    res.end(
      JSON.stringify({
        seed: SEED,
        evaluator_version: baseline.evaluator_version,
        counts: { clean: cleanPick.length, not_clean: failPick.length, total: payloadSample.length },
        sample: payloadSample,
      })
    );
    return;
  }

  if (u.pathname === "/save-labels" && req.method === "POST") {
    let body = "";
    req.on("data", (chunk) => (body += chunk));
    req.on("end", () => {
      try {
        const parsed = JSON.parse(body);
        const outPath = path.join(ROOT, "tests", "eval", "human_labels.json");
        fs.writeFileSync(outPath, JSON.stringify(parsed, null, 2) + "\n");
        res.writeHead(200, { "Content-Type": "application/json" });
        res.end(JSON.stringify({ saved: outPath }));
      } catch (e) {
        res.writeHead(400, { "Content-Type": "application/json" });
        res.end(JSON.stringify({ error: String(e) }));
      }
    });
    return;
  }

  if (u.pathname.startsWith("/clip-media/")) {
    const id = decodeURIComponent(u.pathname.replace("/clip-media/", "").replace(/\.mp4$/, ""));
    const filePath = videoById.get(id);
    if (!filePath || !fs.existsSync(filePath)) {
      res.writeHead(404);
      res.end(`Missing media for ${id}`);
      return;
    }
    const stat = fs.statSync(filePath);
    const range = req.headers.range;
    if (range) {
      const m = /bytes=(\d+)-(\d*)/.exec(range);
      const start = m ? Number(m[1]) : 0;
      const end = m && m[2] ? Math.min(stat.size - 1, Number(m[2])) : stat.size - 1;
      res.writeHead(206, {
        "Content-Range": `bytes ${start}-${end}/${stat.size}`,
        "Accept-Ranges": "bytes",
        "Content-Length": end - start + 1,
        "Content-Type": "video/mp4",
      });
      fs.createReadStream(filePath, { start, end }).pipe(res);
    } else {
      res.writeHead(200, {
        "Content-Length": stat.size,
        "Accept-Ranges": "bytes",
        "Content-Type": "video/mp4",
      });
      fs.createReadStream(filePath).pipe(res);
    }
    return;
  }

  res.writeHead(404);
  res.end("Not found");
});

const missingMedia = [...videoById.values()].filter((p) => !fs.existsSync(p)).length;
server.listen(PORT, "127.0.0.1", () => {
  console.log(`Framely 20-Clip Blind Review UI running at:`);
  console.log(`  http://127.0.0.1:${PORT}/`);
  console.log(`Sample: 10 clean + 10 non-clean (seed=${SEED}), mediaRoot=${mediaRoot} (missing=${missingMedia})`);
  if (missingMedia > 0) {
    console.log(`Tip: pass --media-root <backend-dir-containing-outputs> if clip MP4s live elsewhere.`);
  }
});
