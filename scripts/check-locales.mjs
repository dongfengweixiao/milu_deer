#!/usr/bin/env node
/**
 * Validates that locales/zh-CN.json and locales/en.json stay 100% in sync:
 * - Identical flattened key sets
 * - Non-empty string values
 * - Matching %{param} placeholder names across locales
 * - Every t("...") reference in App.tsx and src/ resolves to a defined key
 *   with all required placeholders supplied
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(__dirname, "..");

function flatten(obj, prefix = "") {
  const out = {};
  for (const [k, v] of Object.entries(obj)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === "object" && !Array.isArray(v)) {
      Object.assign(out, flatten(v, key));
    } else {
      out[key] = v;
    }
  }
  return out;
}

function extractPlaceholders(str) {
  return [...str.matchAll(/%\{([^}]+)\}/g)].map((m) => m[1]).sort();
}

const zhPath = path.join(root, "locales", "zh-CN.json");
const enPath = path.join(root, "locales", "en.json");
const zh = flatten(JSON.parse(fs.readFileSync(zhPath, "utf8")));
const en = flatten(JSON.parse(fs.readFileSync(enPath, "utf8")));

const zhKeys = Object.keys(zh).sort();
const enKeys = Object.keys(en).sort();
let errors = 0;

for (const k of zhKeys) {
  if (!(k in en)) {
    console.error(`[locale] Key missing in en.json: ${k}`);
    errors += 1;
  }
}
for (const k of enKeys) {
  if (!(k in zh)) {
    console.error(`[locale] Key missing in zh-CN.json: ${k}`);
    errors += 1;
  }
}

for (const k of zhKeys) {
  if (!(k in en)) continue;
  if (typeof zh[k] !== "string" || !zh[k].trim()) {
    console.error(`[locale] Empty value in zh-CN.json: ${k}`);
    errors += 1;
  }
  if (typeof en[k] !== "string" || !en[k].trim()) {
    console.error(`[locale] Empty value in en.json: ${k}`);
    errors += 1;
  }
  const pZh = extractPlaceholders(zh[k]);
  const pEn = extractPlaceholders(en[k]);
  if (JSON.stringify(pZh) !== JSON.stringify(pEn)) {
    console.error(
      `[locale] Placeholder mismatch for "${k}": zh=${JSON.stringify(pZh)} en=${JSON.stringify(pEn)}`,
    );
    errors += 1;
  }
}

const sourceFiles = [path.join(root, "App.tsx")];
function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full);
    } else if (/\.(ts|tsx)$/.test(entry.name)) {
      sourceFiles.push(full);
    }
  }
}
walk(path.join(root, "src"));

const usedKeys = new Set();
let callSites = 0;
for (const file of sourceFiles) {
  const content = fs.readFileSync(file, "utf8");
  const startRe = /\bt\(\s*"([^"]+)"/g;
  let m;
  while ((m = startRe.exec(content)) !== null) {
    const key = m[1];
    usedKeys.add(key);
    callSites += 1;
    if (!(key in zh)) {
      console.error(
        `[locale] Unknown translation key "${key}" in ${path.relative(root, file)}`,
      );
      errors += 1;
      continue;
    }

    let idx = m.index + m[0].length;
    let depth = 1;
    let rest = "";
    while (idx < content.length && depth > 0) {
      const ch = content[idx];
      if (ch === "(") depth += 1;
      else if (ch === ")") {
        depth -= 1;
        if (depth === 0) break;
      }
      rest += ch;
      idx += 1;
    }

    const req = extractPlaceholders(zh[key]);
    for (const param of req) {
      if (!new RegExp(`\\b${param}\\b`).test(rest)) {
        console.error(
          `[locale] Missing placeholder "${param}" for "${key}" in ${path.relative(root, file)}`,
        );
        errors += 1;
      }
    }
  }
}

const unusedKeys = zhKeys.filter((k) => !usedKeys.has(k));
if (unusedKeys.length > 0) {
  console.error(`[locale] Unused translation keys: ${unusedKeys.join(", ")}`);
  errors += 1;
}

if (errors > 0) {
  console.error(`[locale] Validation failed with ${errors} error(s).`);
  process.exit(1);
}

console.log(
  `[locale] OK: ${zhKeys.length} keys synced across zh-CN & en, ${callSites} t() call sites verified.`,
);
