#!/usr/bin/env node
/**
 * Gate G7 Env Drift Check:
 * Parses root `.env.example`, `backend/.env.example`, and `backend/crates/api/src/config.rs`,
 * failing on any missing env key or default value mismatch.
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();

function parseDotEnv(filePath) {
  const map = new Map();
  const lines = fs.readFileSync(filePath, "utf8").split(/\r?\n/);
  for (const raw of lines) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const eq = line.indexOf("=");
    assert.ok(eq > 0, `Invalid env line in ${filePath}: ${raw}`);
    const k = line.slice(0, eq).trim();
    const v = line.slice(eq + 1).trim();
    map.set(k, v);
  }
  return map;
}

function parseConfigRs(filePath) {
  const src = fs.readFileSync(filePath, "utf8");
  const defs = new Map();
  // Match each struct field initializer `field: env::var("KEY")...,`
  const re = /env::var\("([A-Z0-9_]+)"\)([\s\S]*?)(?=,\r?\n\s*[a-z_]+:|,\r?\n\s*\}\))/g;
  for (const m of src.matchAll(re)) {
    const key = m[1];
    const tail = m[2];
    let defVal = "";
    const strMatch = tail.match(/\.unwrap_or_else\(\s*\|_\|[\s\r\n]*"([^"]*)"\.into\(\)\s*\)/);
    const numMatch = tail.match(/\.unwrap_or\(\s*([0-9_]+)\s*\)/);
    if (strMatch) {
      defVal = strMatch[1];
    } else if (numMatch) {
      defVal = numMatch[1].replace(/_/g, "");
    } else if (tail.includes(".unwrap_or_default()") || tail.includes(".ok()")) {
      defVal = "";
    }
    defs.set(key, defVal);
  }
  return defs;
}

const rootEnv = parseDotEnv(path.join(ROOT, ".env.example"));
const backEnv = parseDotEnv(path.join(ROOT, "backend/.env.example"));
const cfgDefs = parseConfigRs(path.join(ROOT, "backend/crates/api/src/config.rs"));

assert.ok(cfgDefs.size >= 15, `Expected >=15 keys in config.rs, found ${cfgDefs.size}`);

for (const [k, v] of rootEnv) {
  assert.ok(backEnv.has(k), `Key ${k} in .env.example missing from backend/.env.example`);
  assert.equal(backEnv.get(k), v, `Value drift for ${k}: .env.example=${v} vs backend/.env.example=${backEnv.get(k)}`);
}
for (const [k] of backEnv) {
  assert.ok(rootEnv.has(k), `Key ${k} in backend/.env.example missing from .env.example`);
}

for (const [k, defVal] of cfgDefs) {
  assert.ok(rootEnv.has(k), `config.rs key ${k} missing from .env.example`);
  assert.ok(backEnv.has(k), `config.rs key ${k} missing from backend/.env.example`);
  assert.equal(rootEnv.get(k), defVal, `Default drift for ${k}: config.rs=${defVal} vs .env.example=${rootEnv.get(k)}`);
}

console.log(`[PASS] Env drift check passed (${rootEnv.size} .env.example keys, ${cfgDefs.size} config.rs keys synchronized, MAX_VIDEO_UPLOAD_BYTES=${rootEnv.get("MAX_VIDEO_UPLOAD_BYTES")})`);
