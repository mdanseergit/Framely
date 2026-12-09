import assert from "node:assert/strict";
import { parseJsonBody, parseJsonOrThrow, parseXhrJson } from "../../frontend/src/lib/safeJson.ts";

async function run() {
  // 1. Empty 502 from Vite proxy when backend is offline -> friendly hint, NOT SyntaxError
  {
    const resp = new Response("", { status: 502, statusText: "Bad Gateway" });
    await assert.rejects(
      () => parseJsonOrThrow(resp, "Could not probe link"),
      (err) => {
        assert.ok(err instanceof Error);
        assert.match(err.message, /HTTP 502/i);
        assert.doesNotMatch(err.message, /Unexpected end of JSON input/i);
        return true;
      }
    );
  }

  // 2. Empty 200/204 success body -> safely returns empty object
  {
    const resp = new Response("", { status: 200 });
    const parsed = await parseJsonOrThrow(resp, "OK");
    assert.deepEqual(parsed, {});
  }

  // 3. Plain-text 500 error body -> surfaces HTTP 500 snippet without crashing JSON.parse
  {
    const resp = new Response("Proxy error: ECONNREFUSED 127.0.0.1:8000", {
      status: 500,
      statusText: "Internal Server Error",
    });
    await assert.rejects(
      () => parseJsonOrThrow(resp, "Task failed"),
      (err) => err instanceof Error && /HTTP 500: Proxy error: ECONNREFUSED/.test(err.message)
    );
  }

  // 4. Structured 422 error payload -> surfaces nested error.message cleanly
  {
    const resp = new Response(
      JSON.stringify({ error: { code: "bot_check", message: "Sign in to confirm you're not a bot" } }),
      { status: 422, headers: { "Content-Type": "application/json" } }
    );
    const body = await parseJsonBody(resp, "Could not probe link");
    assert.equal(body.error.code, "bot_check");
    await assert.rejects(
      () => parseJsonOrThrow(
        new Response(JSON.stringify({ error: "Custom API err" }), { status: 422 }),
        "Fallback"
      ),
      (err) => err instanceof Error && err.message === "Custom API err"
    );
  }

  // 5. Empty XHR 500 upload response -> clear backend hint
  {
    assert.throws(
      () => parseXhrJson(500, "", "Upload failed"),
      (err) => err instanceof Error && /HTTP 500/.test(err.message)
    );
    assert.deepEqual(parseXhrJson(200, '{"video_path":"/tmp/v.mp4"}', "Upload failed"), {
      video_path: "/tmp/v.mp4",
    });
  }

  console.log("test_safe_json_response: ALL 5 CASES PASS");
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
