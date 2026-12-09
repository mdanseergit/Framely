import assert from "node:assert/strict";
import { applyBatch, cloneDoc } from "../../frontend/src/timeline/ops.ts";
import { rebaseOpsOntoServer, useTimelineStore } from "../../frontend/src/timeline/store.ts";

function makeBaseDoc() {
  return {
    schema_version: 1,
    id: "tl-rebase-test",
    clip_id: "clip-rebase-test",
    fps: 30,
    duration_us: 10_000_000,
    canvas: { w: 1080, h: 1920, ratio: "9:16" },
    tracks: [
      {
        id: "v1",
        type: "video",
        order: 0,
        name: "Main Video",
        muted: false,
        locked: false,
        hidden: false,
        magnetic: true,
        items: [
          {
            id: "v-0",
            track_id: "v1",
            start_us: 0,
            duration_us: 5_000_000,
            asset_id: "a-main",
            source_in_us: 0,
            source_out_us: 5_000_000,
            speed: 1,
            volume: 0,
            fade_in_us: 0,
            fade_out_us: 0,
            opacity: 1,
            transform: {
              x: 0,
              y: 0,
              scale: 1,
              rotation: 0,
              crop: { left: 0, top: 0, right: 0, bottom: 0 },
              mask: null,
              fit: "fill",
            },
            keyframes: [],
            transition_in: null,
            linked_group: null,
            flags: { ai_generated: true, user_modified: false },
            text: null,
            style: null,
          },
        ],
        captions: [],
      },
      {
        id: "c1",
        type: "caption",
        order: 1,
        name: "Captions",
        muted: false,
        locked: false,
        hidden: false,
        magnetic: false,
        items: [],
        captions: [
          {
            id: "cap-0",
            start_us: 500_000,
            end_us: 2_500_000,
            words: [
              { text: "Hello", start_us: 500_000, end_us: 1_400_000 },
              { text: "world", start_us: 1_400_000, end_us: 2_500_000 },
            ],
            speaker: "Host",
            style_override: null,
            flags: { ai_generated: true, user_modified: false },
          },
        ],
      },
    ],
    assets: [
      {
        id: "a-main",
        kind: "video",
        path_hash: "h1",
        duration_us: 10_000_000,
        size: 1024,
        proxy: null,
        waveform: null,
        thumbs: null,
        license_note: null,
        uploaded_by_user: false,
      },
    ],
    markers: [],
    caption_style_default: null,
    revision: 1,
  };
}

// Test 1: Pure rebaseOpsOntoServer keeps server edits + valid non-conflicting local ops
{
  const base = makeBaseDoc();
  const serverDoc = cloneDoc(base);
  applyBatch(serverDoc, 1, [
    { op: "add_marker", marker: { id: "srv-m1", time_us: 1000, label: "Server edit", color: null } },
  ]);

  const localPending = [
    { op: "add_marker", marker: { id: "loc-m1", time_us: 2000, label: "Local edit", color: null } },
    // Duplicate server marker id should be gracefully dropped while keeping loc-m1
    { op: "add_marker", marker: { id: "srv-m1", time_us: 3000, label: "Conflicting duplicate", color: null } },
    { op: "edit_caption_text", track_id: "c1", segment_id: "cap-0", new_text: "Hello Framely" },
  ];

  const { rebasedDoc, acceptedOps, droppedOps } = rebaseOpsOntoServer(serverDoc, localPending);
  assert.equal(acceptedOps.length, 2);
  assert.equal(droppedOps.length, 1);
  assert.ok(rebasedDoc.markers.some((m) => m.id === "srv-m1"));
  assert.ok(rebasedDoc.markers.some((m) => m.id === "loc-m1"));
  const capText = rebasedDoc.tracks.find((t) => t.id === "c1").captions[0].words.map((w) => w.text).join(" ");
  assert.equal(capText, "Hello Framely");
}

// Test 2: Full store commitWithConflictRebase handling simulated HTTP 409 then retry success
async function testStore409Rebase() {
  const base = makeBaseDoc();
  const serverState = cloneDoc(base);
  // Simulate Writer A advancing server revision to 2
  applyBatch(serverState, 1, [
    { op: "add_marker", marker: { id: "remote-a", time_us: 400_000, label: "Writer A", color: null } },
  ]);

  // Writer B starts from stale revision 1
  const store = useTimelineStore.getState();
  store.loadTimeline(base);

  let calls = 0;
  const mockCommitter = async (ops, expectedRev, _label) => {
    calls++;
    if (expectedRev !== serverState.revision) {
      const err = new Error("Revision conflict");
      err.status = 409;
      err.currentRevision = serverState.revision;
      err.serverTimeline = cloneDoc(serverState);
      throw err;
    }
    const batch = applyBatch(serverState, expectedRev, ops);
    return {
      timeline: cloneDoc(serverState),
      revision: serverState.revision,
      applied: batch.applied_count,
    };
  };

  await store.dispatchBatch(
    [{ op: "add_marker", marker: { id: "local-b", time_us: 900_000, label: "Writer B", color: null } }],
    "Add local marker",
    mockCommitter
  );
  assert.equal(calls, 2, "Expected initial 409 attempt + automatic rebased retry");
  const finalState = useTimelineStore.getState();
  assert.equal(finalState.saveStatus, "saved");
  assert.equal(finalState.doc.revision, 3);
  assert.ok(finalState.doc.markers.some((m) => m.id === "remote-a"));
  assert.ok(finalState.doc.markers.some((m) => m.id === "local-b"));
  console.log("FRONTEND STORE 409 CONFLICT REBASE PASSED (both Writer A and Writer B preserved, rev=3)");
}

await testStore409Rebase();
