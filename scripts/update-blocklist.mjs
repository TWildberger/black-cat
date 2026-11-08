#!/usr/bin/env node
// Merges public tracker/ad host lists into src-tauri/rules/blocklist.txt.
// Usage: node scripts/update-blocklist.mjs [--source <url> ...]
// The bundled starter list is kept; downloaded domains are appended (deduped).
import { readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";

const DEFAULT_SOURCES = [
  // Peter Lowe's ad & tracking server list (~3.5k domains)
  "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=nohtml&showintro=0&mimetype=plaintext",
];

const args = process.argv.slice(2);
const sources = [];
for (let i = 0; i < args.length; i++) if (args[i] === "--source") sources.push(args[++i]);
if (sources.length === 0) sources.push(...DEFAULT_SOURCES);

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const target = path.join(root, "src-tauri", "rules", "blocklist.txt");

function parse(text) {
  const out = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.split("#")[0].trim();
    if (!line) continue;
    const domain = line.split(/\s+/).pop().replace(/\.$/, "").toLowerCase();
    if (/^[a-z0-9.-]+\.[a-z0-9-]+$/.test(domain) && !["localhost", "0.0.0.0"].includes(domain)) out.push(domain);
  }
  return out;
}

const existing = await readFile(target, "utf8");
const known = new Set(parse(existing));
const added = [];
for (const url of sources) {
  process.stdout.write(`Fetching ${url} … `);
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  const domains = parse(await res.text());
  let n = 0;
  for (const d of domains) if (!known.has(d)) known.add(d), added.push(d), n++;
  console.log(`${domains.length} domains, ${n} new`);
}

const marker = "# --- Imported by scripts/update-blocklist.mjs ---";
const base = existing.split(marker)[0].trimEnd();
const prev = existing.includes(marker) ? parse(existing.split(marker)[1]) : [];
const imported = [...new Set([...prev, ...added])].sort();
await writeFile(target, `${base}\n\n${marker}\n${imported.join("\n")}\n`);
console.log(`Wrote ${target} (${known.size} domains total)`);
