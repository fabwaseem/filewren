// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
// Every file written by hand starts with the licence and the copyright. Run: node tools/headers.mjs [--fix]
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const LINES = ["SPDX-License-Identifier: AGPL-3.0-only", "Copyright (C) 2026 Waseem Anjum"];
const style = { rs: "//", ts: "//", tsx: "//", mjs: "//", js: "//", css: "/*", py: "#", ps1: "#", sh: "#", toml: "#" };
const skip = new Set(["node_modules", "target", "dist", "release", "gen", "resources", "test-results"]);

function* files(dir) {
  for (const e of readdirSync(dir, { withFileTypes: true })) {
    // Hidden folders hold test output and tool settings.
    if (e.isDirectory() && !e.name.startsWith(".") && !skip.has(e.name)) yield* files(join(dir, e.name));
    else if (e.isFile() && style[e.name.split(".").pop()]) yield join(dir, e.name);
  }
}

const bad = [];
for (const f of files(".")) {
  const mark = style[f.split(".").pop()];
  const head = mark === "/*" ? `/* ${LINES[0]}\n   ${LINES[1]} */\n` : `${LINES.map((l) => `${mark} ${l}`).join("\n")}\n`;
  const text = readFileSync(f, "utf8");
  const [, bang, rest] = text.match(/^(#!(?!\[).*\r?\n)?([\s\S]*)$/);
  if (rest.replaceAll("\r\n", "\n").startsWith(head)) continue;
  bad.push(f);
  if (process.argv.includes("--fix")) writeFileSync(f, (bang ?? "") + head + rest);
}
if (process.argv.includes("--fix")) console.log(`${bad.length} files changed`);
else if (bad.length) {
  console.error(`No licence header in:\n${bad.join("\n")}`);
  process.exit(1);
} else console.log("Every file has its licence header");
