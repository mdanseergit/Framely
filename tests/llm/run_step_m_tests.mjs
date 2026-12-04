import http from "node:http";
import fs from "node:fs";

const BASE = process.env.FRAMELY_API_URL || "http://127.0.0.1:8000";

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

function startMockProviders() {
  let openaiCalls = 0;
  let anthropicHeaders = null;
  const server = http.createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      res.setHeader("Content-Type", "application/json");
      // 1. OpenAI-compatible mock (/openai/v1/models & /openai/v1/chat/completions)
      if (req.url === "/openai/v1/models") {
        res.end(JSON.stringify({ data: [{ id: "gpt-4o-mini" }, { id: "gpt-4o" }] }));
        return;
      }
      if (req.url === "/openai/v1/chat/completions") {
        openaiCalls += 1;
        const parsed = JSON.parse(body || "{}");
        // Test repair loop: first attempt with response_format returns truncated invalid JSON, second call succeeds
        if (openaiCalls === 1 && parsed?.messages?.[1]?.content !== "Say OK") {
          res.end(JSON.stringify({ choices: [{ message: { content: "{ broken json" } }] }));
          return;
        }
        const payload = {
          most_relevant_segments: [{ start_time: "00:00", end_time: "00:32", title: "Mock Hook", virality: 88 }],
          summary: "Mock OpenAI-compatible summary",
          key_topics: ["latency", "profiling"],
        };
        res.end(JSON.stringify({ choices: [{ message: { content: JSON.stringify(payload) } }] }));
        return;
      }

      // 2. Anthropic mock (/anthropic/v1/models & /anthropic/v1/messages)
      if (req.url === "/anthropic/v1/models") {
        anthropicHeaders = req.headers;
        res.end(JSON.stringify({ data: [{ id: "claude-3-5-sonnet-latest" }] }));
        return;
      }
      if (req.url === "/anthropic/v1/messages") {
        anthropicHeaders = req.headers;
        res.end(JSON.stringify({ content: [{ text: "OK" }] }));
        return;
      }

      // 3. Gemini mock echoing key on 401 to verify secret redaction
      if (req.url?.startsWith("/gemini/v1beta/models") && req.url.includes("key=AIzaSecretLeakCheck99")) {
        res.statusCode = 401;
        res.end(JSON.stringify({ error: { message: "Invalid key ?key=AIzaSecretLeakCheck99" } }));
        return;
      }
      res.statusCode = 404;
      res.end(JSON.stringify({ error: "not found" }));
    });
  });

  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      resolve({
        server,
        port: addr.port,
        getOpenAiCalls: () => openaiCalls,
        getAnthropicHeaders: () => anthropicHeaders,
      });
    });
  });
}

async function run() {
  console.log("=== Step M Multi-Provider AI Gateway & Eval Harness ===");
  const mock = await startMockProviders();
  const mockBase = `http://127.0.0.1:${mock.port}`;
  const createdIds = [];

  try {
    // 1. Save OpenAI-compatible provider with secret key & verify zero raw leak on GET
    const secretKey = "sk-test-super-secret-do-not-leak-9911";
    const saveRes = await reqJson(`${BASE}/api/v1/ai/providers`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        kind: "openai_compatible",
        label: "Mock OpenAI",
        base_url: `${mockBase}/openai/v1`,
        api_key: secretKey,
        default_model: "gpt-4o-mini",
      }),
    });
    assert(saveRes.status === 200 && saveRes.data?.saved, `Save OpenAI failed: ${saveRes.text}`);
    assert(!saveRes.text.includes(secretKey), "SECURITY: secret key leaked in POST response!");
    const openaiId = saveRes.data.provider.id;
    createdIds.push(openaiId);

    const listRes = await reqJson(`${BASE}/api/v1/ai/providers`);
    assert(listRes.status === 200, "GET /api/v1/ai/providers failed");
    assert(!listRes.text.includes(secretKey), "SECURITY: secret key leaked in GET /ai/providers!");
    assert((listRes.data.presets || []).length >= 10, "Expected 10+ provider presets");
    console.log(`  Zero-leak key storage & hint verified (${listRes.data.providers.find((p) => p.id === openaiId)?.key_hint})`);

    // 2. Fetch models + test connection on OpenAI-compatible & Anthropic mocks
    const fmRes = await reqJson(`${BASE}/api/v1/ai/providers/fetch-models`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ provider_id: openaiId }),
    });
    assert(fmRes.status === 200 && fmRes.data.count === 2, `Fetch models failed: ${fmRes.text}`);

    const antSave = await reqJson(`${BASE}/api/v1/ai/providers`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        kind: "anthropic",
        label: "Mock Claude",
        base_url: `${mockBase}/anthropic/v1`,
        api_key: "sk-ant-mock-secret-5544",
        default_model: "claude-3-5-sonnet-latest",
      }),
    });
    assert(antSave.status === 200, "Save Anthropic failed");
    createdIds.push(antSave.data.provider.id);

    const antTest = await reqJson(`${BASE}/api/v1/ai/providers/test`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ provider_id: antSave.data.provider.id }),
    });
    assert(antTest.data?.ok === true, `Anthropic test failed: ${antTest.text}`);
    assert(mock.getAnthropicHeaders()?.["x-api-key"] === "sk-ant-mock-secret-5544", "Anthropic adapter missing x-api-key header");
    console.log(`  OpenAI-compatible & Anthropic contract adapters verified (latency=${antTest.data.latency_ms}ms)`);

    // 3. Verify Gemini error scrubs API key
    const gemTest = await reqJson(`${BASE}/api/v1/ai/providers/test`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        kind: "gemini",
        base_url: `${mockBase}/gemini/v1beta`,
        api_key: "AIzaSecretLeakCheck99",
        model: "gemini-3.1-flash-lite",
      }),
    });
    assert(gemTest.data?.ok === false, "Expected mock 401");
    assert(!gemTest.text.includes("AIzaSecretLeakCheck99"), `SECURITY: Gemini key leaked in error: ${gemTest.text}`);
    console.log("  Gemini HTTP error secret scrubbing verified");

    // 4. Verify JSON Schema repair retry + Prompt Eval Harness + Response Cache
    const fixtures = JSON.parse(fs.readFileSync("prompts/eval_fixtures.json", "utf8"));
    for (const fx of fixtures) {
      const compRes = await reqJson(`${BASE}/api/v1/ai/complete`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          provider_id: openaiId,
          system_prompt: "Extract segments as JSON",
          user_prompt: fx.transcript,
          required_keys: fx.expected_keys,
          use_cache: false,
        }),
      });
      assert(compRes.status === 200 && compRes.data?.ok, `Eval fixture ${fx.id} failed: ${compRes.text}`);
      assert((compRes.data.result?.most_relevant_segments || []).length >= fx.min_segments, `Fixture ${fx.id} segments empty`);
    }
    assert(mock.getOpenAiCalls() >= 3, `Expected repair retry to issue extra attempt, calls=${mock.getOpenAiCalls()}`);

    // Cache hit verification
    const cacheTest1 = await reqJson(`${BASE}/api/v1/ai/complete`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        provider_id: openaiId,
        system_prompt: "Cache test",
        user_prompt: "cache-fixture-1",
        required_keys: ["summary"],
      }),
    });
    const cacheTest2 = await reqJson(`${BASE}/api/v1/ai/complete`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        provider_id: openaiId,
        system_prompt: "Cache test",
        user_prompt: "cache-fixture-1",
        required_keys: ["summary"],
      }),
    });
    assert(cacheTest1.data?.cached === false && cacheTest2.data?.cached === true, "LLM cache hit failed");
    console.log(`  JSON repair loop (${mock.getOpenAiCalls()} calls), eval fixtures (${fixtures.length}/${fixtures.length}), & SQLite cache hit PASSED`);
  } finally {
    for (const pid of createdIds) {
      await fetch(`${BASE}/api/v1/ai/providers/${pid}`, { method: "DELETE" }).catch(() => {});
    }
    mock.server.close();
  }

  console.log("=== All Step M checks PASSED ===");
}

run().catch((e) => {
  console.error("Step M verification FAILED:", e);
  process.exit(1);
});
