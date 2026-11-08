// Sanity checks for the injected page scripts (no browser needed).
// Builds the same wrapper as AppState::new() in src-tauri/src/browser.rs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const dir = new URL("../src-tauri/", import.meta.url);
const read = (p) => readFileSync(new URL(p, dir), "utf8");
const domains = read("rules/blocklist.txt")
  .split("\n")
  .map((l) => l.split("#")[0].trim())
  .filter(Boolean);
const script = `(function (BLOCKED) {\n"use strict";\n${read("inject/prelude.js")}\n${read("inject/fingerprint.js")}\n${read("inject/shield.js")}\n})(${JSON.stringify(domains)});`;

test("injected script is valid JavaScript", () => {
  assert.doesNotThrow(() => new vm.Script(script));
});

test("injected script exposes no Black Cat globals", () => {
  assert.doesNotMatch(script, /window\.__blackCat/);
});
