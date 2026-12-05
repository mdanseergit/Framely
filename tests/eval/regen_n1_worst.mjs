#!/usr/bin/env node
/**
 * Regenerates the 10 N1 worst clip MP4 files locally into data/eval-media/n1_worst/
 * from metadata in docs/examples/n1_worst/worst_10.json (never committed to git).
 */
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

const ROOT = process.cwd();
const OUT_DIR = path.join(ROOT, "data", "eval-media", "n1_worst");
fs.mkdirSync(OUT_DIR, { recursive: true });

const worst = JSON.parse(fs.readFileSync(path.join(ROOT, "docs/examples/n1_worst/worst_10.json"), "utf8"));
const ytdlp = path.join(ROOT, "backend", process.platform === "win32" ? "yt-dlp.exe" : "yt-dlp");

for (const item of worst) {
  const outName = path.basename(item.localFile || item.mp4 || `worst-${item.rank}.mp4`);
  const outPath = path.join(OUT_DIR, outName);
  if (fs.existsSync(outPath) && fs.statSync(outPath).size > 20000) {
    console.log(`Exists: ${outPath}`);
    continue;
  }
  const range = `*${item.startTime}-${item.endTime}`;
  const url = `https://www.youtube.com/watch?v=${item.videoId}`;
  console.log(`Downloading ${range} from ${url} -> ${outName}`);
  execFileSync(ytdlp, ["--js-runtimes", "deno", "--download-sections", range, "-f", "mp4/best", "-o", outName, url], {
    cwd: OUT_DIR,
    stdio: "inherit",
  });
}
console.log("Regenerated local N1 worst clips in", OUT_DIR);
