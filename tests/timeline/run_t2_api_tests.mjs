import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";

const ROOT = path.resolve(import.meta.dirname, "..", "..");
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "framely-t2-api-"));
const PORT = 18092;
const BASE = `http://127.0.0.1:${PORT}`;

async function waitHealthy() {
  for (let i = 0; i < 60; i++) {
    try {
      const r = await fetch(`${BASE}/health`);
      if (r.ok) return;
    } catch {}
    await new Promise((r) => setTimeout(r, 400));
  }
  throw new Error("API failed to become healthy");
}

async function main() {
  const dbPath = path.join(TMP, "t2.db").replace(/\\/g, "/");
  const tempDir = path.join(TMP, "temp");
  const outDir = path.join(TMP, "outputs");
  fs.mkdirSync(tempDir, { recursive: true });
  fs.mkdirSync(outDir, { recursive: true });

  const env = {
    ...process.env,
    PORT: String(PORT),
    DATABASE_URL: `sqlite://${dbPath}`,
    TEMP_DIR: tempDir,
    OUTPUT_DIR: outDir,
  };

  const apiBinName = process.platform === "win32" ? "novaclip-api.exe" : "novaclip-api";
  const apiBin = path.join(ROOT, "backend", "target", "debug", apiBinName);
  const proc = spawn(apiBin, [], { cwd: path.join(ROOT, "backend"), env, stdio: ["ignore", "pipe", "pipe"] });
  let logs = "";
  proc.stdout.on("data", (d) => (logs += d.toString()));
  proc.stderr.on("data", (d) => (logs += d.toString()));

  try {
    await waitHealthy();

    // Seed 1 task + 1 generated_clip cleanly using sqlite3 CLI or tiny node helper via API upload + DB seed?
    // Even simpler: use python (built-in sqlite3 module!) to insert a realistic GeneratedClip + Task fixture cleanly!
    const clipId = "22222222-2222-4222-8222-222222222222";
    const taskId = "11111111-1111-4111-8111-111111111111";
    const sampleMp4 = path.join(TMP, "exported_clip.mp4");
    execFileSync("ffmpeg", [
      "-y", "-protocol_whitelist", "file,pipe", "-nostdin",
      "-f", "lavfi", "-i", "color=c=#FBF3E4:size=320x568:duration=4",
      "-f", "lavfi", "-i", "sine=frequency=440:duration=4",
      "-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac",
      sampleMp4,
    ], { stdio: "ignore" });
    const origBytes = fs.statSync(sampleMp4).size;

    const pyCode = `
import sqlite3, sys
conn = sqlite3.connect(${JSON.stringify(path.join(TMP, "t2.db"))})
conn.execute("INSERT INTO tasks (id, source_url, source_title, source_type, aspect_ratio, num_clips, status) VALUES (?, 'upload://test.mp4', 'Sample Talk', 'upload', '9:16', 1, 'completed')", (${JSON.stringify(taskId)},))
conn.execute("INSERT INTO generated_clips (id, task_id, clip_order, filename, file_path, start_time, end_time, duration, transcript_text, virality_score, hook_score, engagement_score, value_score, shareability_score, hook_title, reasoning) VALUES (?, ?, 0, 'exported_clip.mp4', ?, '00:00', '00:04', 4.0, 'Hello Framely world test clip', 88, 22, 22, 22, 22, 'Hello Framely', 'Great hook')", (${JSON.stringify(clipId)}, ${JSON.stringify(taskId)}, ${JSON.stringify(sampleMp4)}))
conn.commit()
`;
    execFileSync("python", ["-c", pyCode]);

    // 1. Lazy derivation on GET /api/v1/clips/{id}/timeline
    const t0 = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline`).then((r) => r.json());
    assert.equal(t0.timeline.schema_version, 1);
    assert.equal(t0.timeline.revision, 1);
    assert.ok(t0.timeline.tracks.some((t) => t.id === "v1" && t.magnetic === true));
    assert.ok(t0.timeline.tracks.some((t) => t.id === "c1" && t.captions.length >= 1));

    // 2. Apply 10 ops so revision reaches 11 (verifies snapshot creation at rev 10 & non-destructive edits)
    let curRev = t0.timeline.revision;
    for (let i = 0; i < 10; i++) {
      const r = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/ops`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          expected_revision: curRev,
          label: `Marker ${i}`,
          ops: [{ op: "add_marker", marker: { id: `mk-${i}`, time_us: i * 100_000, label: `M${i}` } }],
        }),
      });
      assert.equal(r.status, 200);
      const body = await r.json();
      curRev = body.revision;
    }
    assert.equal(curRev, 11);

    // 3. Optimistic concurrency check: stale revision must return 409 Conflict
    const staleResp = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/ops`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        expected_revision: 1,
        ops: [{ op: "add_marker", marker: { id: "stale", time_us: 0, label: "Stale" } }],
      }),
    });
    assert.equal(staleResp.status, 409, "Stale expected_revision must return 409 Conflict");

    // 4. Verify compressed snapshot was created at rev 10 in revisions list
    const revs = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/revisions`).then((r) => r.json());
    assert.ok(revs.revisions.some((rv) => rv.revision === 10 && rv.has_snapshot === 1), "Snapshot expected at rev 10");

    // 5. Legacy destructive wrapper PATCH /tasks/{id}/clips/{clip_id} must NOT touch exported_clip.mp4 and must bump timeline revision!
    const trimResp = await fetch(`${BASE}/tasks/${taskId}/clips/${clipId}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ start_offset: 0.5, end_offset: 0.5 }),
    });
    assert.equal(trimResp.status, 200);
    const trimData = await trimResp.json();
    assert.equal(trimData.revision, 12);
    assert.equal(fs.statSync(sampleMp4).size, origBytes, "Exported MP4 must NEVER be overwritten in place");

    // 6. Restore back to revision 1
    const restored = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/restore/1`, { method: "POST" }).then((r) => r.json());
    assert.equal(restored.timeline.revision, 13);
    assert.equal(restored.timeline.markers.length, 0);
    assert.equal(restored.timeline.duration_us, t0.timeline.duration_us);

    // 7. A4 Safe Limits on POST /ops:
    // 7a. > 500 ops in one batch -> 413 Payload Too Large
    const ops505 = Array.from({ length: 505 }, (_, i) => ({
      op: "add_marker",
      marker: { id: `big-${i}`, time_us: i, label: "x" },
    }));
    const overOpsResp = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/ops`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ expected_revision: restored.timeline.revision, ops: ops505 }),
    });
    assert.equal(overOpsResp.status, 413, `Expected 413 on 505 ops, got ${overOpsResp.status}`);

    // 7b. > 2 MB body -> 413 Payload Too Large
    const hugeLabel = "A".repeat(2_200_000);
    const overBodyResp = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/ops`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        expected_revision: restored.timeline.revision,
        ops: [{ op: "add_marker", marker: { id: "huge", time_us: 0, label: hugeLabel } }],
      }),
    });
    assert.equal(overBodyResp.status, 413, `Expected 413 on >2MB body, got ${overBodyResp.status}`);

    // 7c. > 20 tracks -> 422 Unprocessable Entity (E_LIMIT_EXCEEDED)
    const curTracks = restored.timeline.tracks.length;
    const trackOps = [];
    for (let i = 0; i < 25 - curTracks; i++) {
      trackOps.push({
        op: "add_track",
        track: { id: `extra-tr-${i}`, type: "overlay", order: 10 + i, name: `T${i}`, muted: false, locked: false, hidden: false, magnetic: false, items: [], captions: [] },
      });
    }
    const overTracksResp = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/ops`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ expected_revision: restored.timeline.revision, ops: trackOps }),
    });
    assert.equal(overTracksResp.status, 422, `Expected 422 on >20 tracks, got ${overTracksResp.status}`);
    const overTracksErr = await overTracksResp.json();
    assert.ok(String(overTracksErr.error || "").includes("E_LIMIT_EXCEEDED"), `Expected E_LIMIT_EXCEEDED, got ${JSON.stringify(overTracksErr)}`);

    // 8. A5 Two-writer HTTP Concurrency Rebase (no data loss)
    const revBase = restored.timeline.revision;
    const wAResp = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/ops`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        expected_revision: revBase,
        ops: [{ op: "add_marker", marker: { id: "writer-A", time_us: 1000, label: "From A" } }],
      }),
    });
    assert.equal(wAResp.status, 200);
    // Writer B attempts stale revBase -> gets 409 + current_revision + timeline
    const writerBOps = [{ op: "add_marker", marker: { id: "writer-B", time_us: 2000, label: "From B" } }];
    const wBStale = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/ops`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ expected_revision: revBase, ops: writerBOps }),
    });
    assert.equal(wBStale.status, 409);
    const conflictBody = await wBStale.json();
    assert.equal(conflictBody.current_revision, revBase + 1);
    const wBRetry = await fetch(`${BASE}/api/v1/clips/${clipId}/timeline/ops`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ expected_revision: conflictBody.current_revision, ops: writerBOps }),
    });
    assert.equal(wBRetry.status, 200);
    const merged = await wBRetry.json();
    assert.ok(merged.timeline.markers.some((m) => m.id === "writer-A"));
    assert.ok(merged.timeline.markers.some((m) => m.id === "writer-B"));

    console.log("T2 API PERSISTENCE, CONCURRENCY, SNAPSHOT, RESTORE, LIMITS (413/422) & TWO-WRITER REBASE PASSED!");
  } catch (err) {
    console.error("T2 API TEST FAILED:", err);
    console.error("--- API LOGS ---\n", logs);
    process.exitCode = 1;
  } finally {
    proc.kill();
    await new Promise((r) => setTimeout(r, 300));
    fs.rmSync(TMP, { recursive: true, force: true });
  }
}

main();
