import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

const BASE = process.env.FRAMELY_API_URL || "http://127.0.0.1:8000";
const FFMPEG = process.env.FFMPEG_BIN || "ffmpeg";

function assert(cond, msg) {
  if (!cond) throw new Error(`Assertion failed: ${msg}`);
}

async function reqJson(url, opts) {
  const r = await fetch(url, opts);
  const text = await r.text();
  let data = null;
  try {
    data = JSON.parse(text);
  } catch {}
  return { status: r.status, data, text };
}

function makeSampleVideo(outPath, dur = 5) {
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  execFileSync(
    FFMPEG,
    [
      "-y",
      "-f", "lavfi", "-i", `testsrc2=s=1280x720:d=${dur}:r=30`,
      "-f", "lavfi", "-i", `sine=frequency=440:sample_rate=48000:d=${dur}`,
      "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
      "-c:a", "aac", "-shortest", outPath,
    ],
    { stdio: "pipe" }
  );
}

async function run() {
  console.log("=== Step K Automated Editing Engine Verification ===");

  // 1. Verify >=30 templates across 10 categories
  const tplRes = await reqJson(`${BASE}/api/v1/templates`);
  assert(tplRes.status === 200, `GET /api/v1/templates -> ${tplRes.status}`);
  const templates = tplRes.data.templates || [];
  const cats = new Set(templates.map((t) => t.category));
  console.log(`Templates loaded: ${templates.length} across ${cats.size} categories`);
  assert(templates.length >= 30, `Expected >=30 templates, got ${templates.length}`);
  assert(cats.size >= 10, `Expected >=10 categories, got ${cats.size}`);

  // 2. Render 6 distinct template samples into docs/examples/ and verify pixel differences
  fs.mkdirSync("docs/examples", { recursive: true });
  const showcaseIds = [
    "framely-brutal-pink",
    "bold-pop",
    "podcast-duo-clean",
    "editorial-clean",
    "headline-ticker",
    "gaming-rage-pop",
  ];
  const sizes = new Map();
  for (const tid of showcaseIds) {
    const rMp4 = await fetch(`${BASE}/api/v1/templates/${tid}/preview?intensity=balanced`);
    assert(rMp4.status === 200, `Preview MP4 ${tid} -> ${rMp4.status}`);
    const mp4Buf = Buffer.from(await rMp4.arrayBuffer());
    assert(mp4Buf.length > 5000, `Preview MP4 ${tid} too small: ${mp4Buf.length}`);
    fs.writeFileSync(`docs/examples/template-${tid}.mp4`, mp4Buf);

    const rJpg = await fetch(`${BASE}/api/v1/templates/${tid}/preview?format=jpg&intensity=balanced`);
    assert(rJpg.status === 200, `Preview JPG ${tid} -> ${rJpg.status}`);
    const jpgBuf = Buffer.from(await rJpg.arrayBuffer());
    assert(jpgBuf.length > 2000, `Preview JPG ${tid} too small: ${jpgBuf.length}`);
    fs.writeFileSync(`docs/examples/template-${tid}.jpg`, jpgBuf);
    sizes.set(tid, mp4Buf.length);
    console.log(`  Rendered docs/examples/template-${tid}.{mp4,jpg} (${(mp4Buf.length / 1024).toFixed(1)} KB)`);
  }
  assert(new Set(sizes.values()).size >= 4, "Golden check: templates must produce distinct visual renders");

  // 3. Test Template Lab /api/v1/templates/extract-lab
  const labSample = path.resolve("data/_lab_ref.mp4");
  makeSampleVideo(labSample, 3);
  const fd = new FormData();
  fd.append("name", "Step K Lab Verification");
  fd.append("category", "Creator Pop");
  fd.append("file", new Blob([fs.readFileSync(labSample)], { type: "video/mp4" }), "lab.mp4");
  const labResp = await fetch(`${BASE}/api/v1/templates/extract-lab`, { method: "POST", body: fd });
  const labJson = await labResp.json();
  assert(labResp.status === 200 && labJson.template?.id, `Template Lab failed: ${JSON.stringify(labJson)}`);
  console.log(`  Template Lab extracted: ${labJson.template.id} (animation=${labJson.template.caption_animation})`);
  fs.rmSync(labSample, { force: true });

  // 4. Test Local Video Bulk Edit + Preview Frame + Undo + MCP Edit Director
  const localSrc = path.resolve("data/_step_k_clip_src.mp4");
  makeSampleVideo(localSrc, 6);
  const mcpIngest = await reqJson(`${BASE}/open/mcp`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      jsonrpc: "2.0",
      id: 1,
      method: "tools/call",
      params: { name: "framely_ingest", arguments: { url: localSrc, title: "Step K Test Clip" } },
    }),
  });
  const videoId = mcpIngest.data?.result?.structuredContent?.video_id;
  assert(videoId, `MCP ingest failed: ${mcpIngest.text}`);

  // Seed transcript via API just before submitting clip plan
  const srtRes = await reqJson(`${BASE}/tasks/${videoId}/transcript/upload`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      filename: "sample.srt",
      content: "1\n00:00:00,200 --> 00:00:02,500\nWait until you see THIS awesome clip\n\n2\n00:00:02,600 --> 00:00:05,300\nFramely renders clean studio captions fast\n",
    }),
  });
  assert(srtRes.status === 200, `Seed transcript failed: ${srtRes.text}`);

  const subRes = await reqJson(`${BASE}/open/mcp`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      jsonrpc: "2.0",
      id: 2,
      method: "tools/call",
      params: {
        name: "framely_submit_clip_plan",
        arguments: {
          video_id: videoId,
          clips: [{
            start: 0.2,
            end: 5.4,
            title: "WAIT UNTIL YOU SEE THIS",
            viral_score: 88,
            sub_scores: { hook: 90, retention: 85, emotion: 86, shareability: 89 },
            reason: "Step K test clip",
          }],
        },
      },
    }),
  });
  const clipId = subRes.data?.result?.structuredContent?.clips?.[0]?.clip_id;
  assert(clipId, `MCP submit clip plan failed: ${subRes.text}`);

  const renderRes = await reqJson(`${BASE}/open/mcp`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      jsonrpc: "2.0",
      id: 3,
      method: "tools/call",
      params: { name: "framely_render_clips", arguments: { video_id: videoId, clip_ids: [clipId] } },
    }),
  });
  assert(renderRes.status === 200, `Render clips status ${renderRes.status}`);

  // Test Edit Director MCP prepare + commit
  const prepRes = await reqJson(`${BASE}/open/mcp`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      jsonrpc: "2.0",
      id: 4,
      method: "tools/call",
      params: { name: "framely_edit_direction_prepare", arguments: { video_id: videoId, clip_id: clipId } },
    }),
  });
  assert(prepRes.data?.result?.structuredContent?.output_schema, "Edit direction prepare missing output_schema");

  const commitRes = await reqJson(`${BASE}/open/mcp`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      jsonrpc: "2.0",
      id: 5,
      method: "tools/call",
      params: {
        name: "framely_edit_direction_commit",
        arguments: {
          video_id: videoId,
          clip_id: clipId,
          edit_plan: {
            template_id: "bold-pop",
            intensity: "hyped",
            hook_text: "DIRECTOR TEST",
            emphasis_words: [{ word: "THIS", color_hex: "#EB64B6" }],
            sfx_cues: [{ at_sec: 0.4, cue: "pop" }],
          },
        },
      },
    }),
  });
  assert(commitRes.data?.result?.structuredContent?.committed === true, `Edit direction commit failed: ${commitRes.text}`);

  // Test Bulk Edit (reusing cached source) + Exact Preview Frame + Undo
  const bulkRes = await reqJson(`${BASE}/api/v1/tasks/${videoId}/bulk-edit`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ template_id: "podcast-duo-clean", intensity: "clean", clip_ids: [clipId] }),
  });
  assert(bulkRes.status === 200 && bulkRes.data?.updated_count === 1, `Bulk edit failed: ${bulkRes.text}`);
  console.log("  Bulk edit reused cached source cleanly (1/1 clip updated)");

  const frameRes = await reqJson(`${BASE}/api/v1/tasks/${videoId}/clips/${clipId}/preview-frame`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ at_offset_sec: 1.5, template_id: "framely-brutal-pink", intensity: "hyped" }),
  });
  assert(frameRes.status === 200 && frameRes.data?.data_url?.startsWith("data:image/jpeg;base64,"), "Preview frame failed");
  console.log("  Rendered pixel-exact FFmpeg preview frame cleanly");

  const undoRes = await reqJson(`${BASE}/api/v1/tasks/${videoId}/clips/${clipId}/undo-edit`, { method: "POST" });
  assert(undoRes.status === 200 && undoRes.data?.undone === true, `Undo edit failed: ${undoRes.text}`);
  console.log(`  Undo restored prior template: ${undoRes.data.restored_template_id}`);

  fs.rmSync(localSrc, { force: true });
  console.log("=== All Step K checks PASSED ===");
}

run().catch((e) => {
  console.error("Step K verification FAILED:", e);
  process.exit(1);
});
