#!/usr/bin/env node
/**
 * Automated WCAG AA contrast check over all Framely brutalist token pairs.
 * Reads frontend/src/styles/tokens.css so the check is always anchored to source of truth.
 */
import fs from "node:fs";
import path from "node:path";

const tokensPath = path.resolve(import.meta.dirname, "../frontend/src/styles/tokens.css");
const css = fs.readFileSync(tokensPath, "utf8");

function extractVar(name) {
  const m = new RegExp(`${name}:\\s*(#[0-9A-Fa-f]{6})`).exec(css);
  if (!m) throw new Error(`Missing token ${name}`);
  return m[1];
}

function hexToRgb(hex) {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function relativeLuminance(hex) {
  const [r, g, b] = hexToRgb(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrastRatio(hex1, hex2) {
  const l1 = relativeLuminance(hex1);
  const l2 = relativeLuminance(hex2);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

const tokens = {
  cream: extractVar("--fr-cream"),
  cream2: extractVar("--fr-cream-2"),
  black: extractVar("--fr-black"),
  pink: extractVar("--fr-pink"),
  pinkSoft: extractVar("--fr-pink-soft"),
  inkMuted: extractVar("--fr-ink-muted"),
};

const allowedPairs = [
  { name: "Black text on Cream page", fg: tokens.black, bg: tokens.cream, min: 4.5 },
  { name: "Black text on Cream-2 surface", fg: tokens.black, bg: tokens.cream2, min: 4.5 },
  { name: "Muted ink on Cream page", fg: tokens.inkMuted, bg: tokens.cream, min: 4.5 },
  { name: "Muted ink on Cream-2 surface", fg: tokens.inkMuted, bg: tokens.cream2, min: 4.5 },
  { name: "Black text on Pink primary fill", fg: tokens.black, bg: tokens.pink, min: 4.5 },
  { name: "Black text on Pink-soft highlight", fg: tokens.black, bg: tokens.pinkSoft, min: 4.5 },
  { name: "Cream text on Black block", fg: tokens.cream, bg: tokens.black, min: 4.5 },
  { name: "Pink accent text on Black block (error/badge)", fg: tokens.pink, bg: tokens.black, min: 4.5 },
];

let failed = false;
console.log("Framely Token WCAG AA Contrast Check:");
for (const p of allowedPairs) {
  const ratio = contrastRatio(p.fg, p.bg);
  const ok = ratio >= p.min;
  if (!ok) failed = true;
  console.log(`  [${ok ? "PASS" : "FAIL"}] ${p.name} (${p.fg} on ${p.bg}) => ${ratio.toFixed(2)}:1 (min ${p.min}:1)`);
}

// Guardrail check: confirm pink-on-cream fails AA so components never use pink text on cream
const forbiddenRatio = contrastRatio(tokens.pink, tokens.cream);
console.log(`  [INFO] Forbidden Pink-on-Cream ratio = ${forbiddenRatio.toFixed(2)}:1 (< 4.5:1; must never be used for text)`);

if (failed) {
  process.exit(1);
}
