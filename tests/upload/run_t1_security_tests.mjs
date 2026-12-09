import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import assert from "node:assert/strict";

const ROOT = path.resolve(import.meta.dirname, "..", "..");
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "framely-t1-sec-"));
const PORT = 18091;
const BASE = `http://127.0.0.1:${PORT}`;

function writePngHeader(filePath, width, height) {
  const buf = Buffer.alloc(33);
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]).copy(buf, 0);
  buf.writeUInt32BE(13, 8);
  buf.write("IHDR", 12, "ascii");
  buf.writeUInt32BE(width, 16);
  buf.writeUInt32BE(height, 20);
  buf[24] = 8;
  buf[25] = 6;
  buf.write("IEND", 29, "ascii");
  fs.writeFileSync(filePath, buf);
}

function writeGifBomb(filePath, frames = 650) {
  const header = Buffer.from([
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x04, 0x00, 0x04, 0x00, 0x80, 0x00, 0x00,
    0x00, 0x00, 0x00, 0xff, 0xff, 0xff,
  ]);
  const gce = Buffer.from([0x21, 0xf9, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00]);
  const parts = [header];
  for (let i = 0; i < frames; i++) parts.push(gce);
  parts.push(Buffer.from([0x3b]));
  fs.writeFileSync(filePath, Buffer.concat(parts));
}

function writeCorpus() {
  const dir = path.join(TMP, "corpus");
  fs.mkdirSync(dir, { recursive: true });

  // Attacks
  fs.writeFileSync(path.join(dir, "renamed.mp4"), Buffer.concat([Buffer.from("MZ"), Buffer.alloc(64, 0x41)]));
  fs.writeFileSync(path.join(dir, "truncated.mp4"), Buffer.from([0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70, 0x6d, 0x70, 0x34, 0x32]));
  writePngHeader(path.join(dir, "bomb.png"), 30000, 30000);
  writeGifBomb(path.join(dir, "bomb.gif"), 680);
  fs.writeFileSync(path.join(dir, "playlist.mp4"), "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:10\nhttp://127.0.0.1:9999/secret.ts\n");
  fs.writeFileSync(path.join(dir, "concat.mp4"), "ffconcat version 1.0\nfile '/etc/passwd'\n");
  fs.writeFileSync(path.join(dir, "vector.png"), '<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>');

  // Valid exotic footage using real ffmpeg
  execFileSync("ffmpeg", [
    "-y", "-protocol_whitelist", "file,pipe", "-nostdin",
    "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=30:duration=1.5",
    "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=1.5",
    "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
    "-c:a", "aac",
    "-metadata:s:v:0", "rotate=90",
    path.join(dir, "rotated_portrait.mp4"),
  ], { stdio: "ignore" });

  execFileSync("ffmpeg", [
    "-y", "-protocol_whitelist", "file,pipe", "-nostdin",
    "-f", "lavfi", "-i", "sine=frequency=660:sample_rate=44100:duration=1.2",
    path.join(dir, "tone.wav"),
  ], { stdio: "ignore" });

  execFileSync("ffmpeg", [
    "-y", "-protocol_whitelist", "file,pipe", "-nostdin",
    "-f", "lavfi", "-i", "color=c=#EB64B6:size=64x64:duration=0.1",
    "-frames:v", "1",
    "-metadata", "comment=strip-me-metadata",
    path.join(dir, "valid_sticker.png"),
  ], { stdio: "ignore" });

  fs.writeFileSync(path.join(dir, "captions.srt"), "1\n00:00:00,000 --> 00:00:01,200\nFramely test caption\n");

  return dir;
}

async function waitHealthy() {
  for (let i = 0; i < 60; i++) {
    try {
      const r = await fetch(`${BASE}/health`);
      if (r.ok) return;
    } catch {}
    await new Promise((r) => setTimeout(r, 500));
  }
  throw new Error("API failed to become healthy in time");
}

async function uploadMultipartAsset(projectId, filePath, overrideFilename) {
  const fd = new FormData();
  fd.append("rights_confirmed", "true");
  const blob = new Blob([fs.readFileSync(filePath)]);
  fd.append("file", blob, overrideFilename || path.basename(filePath));
  const r = await fetch(`${BASE}/api/v1/projects/${projectId}/assets`, {
    method: "POST",
    body: fd,
  });
  const body = await r.json().catch(() => ({}));
  return { status: r.status, body };
}

async function main() {
  const corpusDir = writeCorpus();
  const tempDir = path.join(TMP, "temp");
  const outDir = path.join(TMP, "outputs");
  fs.mkdirSync(tempDir, { recursive: true });
  fs.mkdirSync(outDir, { recursive: true });

  const env = {
    ...process.env,
    PORT: String(PORT),
    DATABASE_URL: `sqlite://${path.join(TMP, "t1.db").replace(/\\/g, "/")}`,
    TEMP_DIR: tempDir,
    OUTPUT_DIR: outDir,
  };

  const apiBin = path.join(ROOT, "backend", "target", "debug", "novaclip-api.exe");
  if (!fs.existsSync(apiBin)) {
    throw new Error(`Missing built binary ${apiBin} — run cargo build -p novaclip-api --bin novaclip-api --no-default-features first`);
  }

  const proc = spawn(apiBin, [], { cwd: path.join(ROOT, "backend"), env, stdio: ["ignore", "pipe", "pipe"] });
  let logs = "";
  proc.stdout.on("data", (d) => (logs += d.toString()));
  proc.stderr.on("data", (d) => (logs += d.toString()));

  const report = { timestamp: new Date().toISOString(), attacks: [], valid: [], resumable_cancel: null, cache_api: null };

  try {
    await waitHealthy();

    // 1. Adversarial attack corpus
    const attacks = [
      ["renamed_exe", "renamed.mp4", "renamed.mp4"],
      ["truncated_mp4", "truncated.mp4", "truncated.mp4"],
      ["png_dimension_bomb", "bomb.png", "bomb.png"],
      ["gif_frame_bomb", "bomb.gif", "bomb.gif"],
      ["m3u8_as_mp4", "playlist.mp4", "playlist.mp4"],
      ["ffconcat_as_mp4", "concat.mp4", "concat.mp4"],
      ["svg_as_png", "vector.png", "vector.png"],
      ["traversal_filename", "valid_sticker.png", "../escape.png"],
      ["bidi_unicode_filename", "valid_sticker.png", "safe\u202Egpj.png"],
      ["absolute_path_filename", "valid_sticker.png", "/etc/passwd.png"],
    ];

    for (const [name, file, fname] of attacks) {
      const res = await uploadMultipartAsset("sec-test", path.join(corpusDir, file), fname);
      assert.equal(res.status, 422, `Attack ${name} must return 422, got ${res.status}: ${JSON.stringify(res.body)}`);
      report.attacks.push({ case: name, status: res.status, error: res.body.error, passed: true });
    }

    // Also test resumable upload extension block
    const badResumable = await fetch(`${BASE}/api/v1/uploads`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ filename: "evil.svg", total_bytes: 120 }),
    });
    assert.equal(badResumable.status, 422);
    report.attacks.push({ case: "resumable_svg_extension", status: badResumable.status, passed: true });

    // 2. Resumable create + chunk + cancel cleanup
    const ruCreate = await fetch(`${BASE}/api/v1/uploads`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ filename: "clip.mp4", total_bytes: 1000 }),
    });
    assert.equal(ruCreate.status, 201);
    const ruData = await ruCreate.json();
    const ruDel = await fetch(`${BASE}/api/v1/uploads/${ruData.upload_id}`, { method: "DELETE" });
    assert.equal(ruDel.status, 200);
    report.resumable_cancel = { upload_id: ruData.upload_id, cancelled: true };

    // 3. Valid uploads & normalization verification
    for (const [label, file, expectedKind] of [
      ["rotated_portrait_video", "rotated_portrait.mp4", "video"],
      ["wav_audio", "tone.wav", "audio"],
      ["png_image", "valid_sticker.png", "image"],
      ["srt_subtitle", "captions.srt", "subtitle"],
    ]) {
      const up = await uploadMultipartAsset("valid-proj", path.join(corpusDir, file));
      assert.equal(up.status, 201, `${label} failed: ${JSON.stringify(up.body)}`);
      let asset = up.body.asset;
      assert.equal(asset.kind, expectedKind);
      for (let i = 0; i < 40 && asset.status === "normalizing"; i++) {
        await new Promise((r) => setTimeout(r, 250));
        const poll = await fetch(`${BASE}/api/v1/assets/${asset.id}`).then((r) => r.json());
        asset = poll.asset;
      }
      assert.equal(asset.status, "ready", `${label} did not finish normalizing: ${JSON.stringify(asset)}`);
      if (expectedKind === "video") {
        const proxyHead = await fetch(`${BASE}/api/v1/assets/${asset.id}/proxy`, { headers: { Range: "bytes=0-1023" } });
        assert.equal(proxyHead.status, 206, "Proxy should support HTTP 206 Range");
        const filmHead = await fetch(`${BASE}/api/v1/assets/${asset.id}/filmstrip`);
        assert.equal(filmHead.status, 200);
        const wave = await fetch(`${BASE}/api/v1/assets/${asset.id}/waveform`).then((r) => r.json());
        assert.ok(Array.isArray(wave.peaks_10hz) && wave.peaks_10hz.length > 0);
      } else if (expectedKind === "audio") {
        const wave = await fetch(`${BASE}/api/v1/assets/${asset.id}/waveform`).then((r) => r.json());
        assert.ok(Array.isArray(wave.peaks_10hz) && wave.peaks_10hz.length > 0);
      }
      report.valid.push({ case: label, id: asset.id, status: asset.status, rotation: asset.rotation, duration_ms: asset.duration_ms });
    }

    // Content-hash dedupe check
    const dup = await uploadMultipartAsset("valid-proj", path.join(corpusDir, "tone.wav"));
    assert.equal(dup.status, 201);
    const firstWav = report.valid.find((v) => v.case === "wav_audio");
    assert.equal(dup.body.asset.id, firstWav.id, "Duplicate content must dedupe to existing project asset");

    // 4. Settings + clear cache
    const f1 = await fetch(`${BASE}/api/v1/settings/features`).then((r) => r.json());
    assert.equal(typeof f1.timeline_editor, "boolean");
    const clr = await fetch(`${BASE}/api/v1/cache/clear`, { method: "POST" }).then((r) => r.json());
    assert.equal(clr.cache_used_bytes, 0);
    report.cache_api = { timeline_editor: f1.timeline_editor, cleared_bytes: clr.cleared_bytes };

    const docsOut = path.join(ROOT, "docs", "measurements", "t1_upload_security.json");
    fs.mkdirSync(path.dirname(docsOut), { recursive: true });
    fs.writeFileSync(docsOut, JSON.stringify(report, null, 2));
    console.log("T1 SECURITY & NORMALIZATION CORPUS PASSED:");
    console.log(`  Attacks blocked cleanly: ${report.attacks.length}/${report.attacks.length}`);
    console.log(`  Valid assets normalized: ${report.valid.length}/${report.valid.length}`);
    console.log(`  Report written: ${docsOut}`);
  } catch (err) {
    console.error("TEST FAILED:", err);
    console.error("--- API LOGS ---\n", logs);
    process.exitCode = 1;
  } finally {
    proc.kill();
    await new Promise((r) => setTimeout(r, 300));
    fs.rmSync(TMP, { recursive: true, force: true });
  }
}

main();
