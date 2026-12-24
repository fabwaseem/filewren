// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
// Draws icon.svg at 1024 px for `tauri icon`, and at small sizes to look at.
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { chromium } from "@playwright/test";
const svg = readFileSync("src-tauri/icons/icon.svg", "utf8");
const b = await chromium.launch({ channel: "msedge" });
const p = await b.newPage({ viewport: { width: 1024, height: 1024 } });
mkdirSync(".fixtures", { recursive: true });
await p.setContent(`<style>*{margin:0}svg{width:1024px;height:1024px;display:block}</style>${svg}`);
writeFileSync(".fixtures/icon.png", await p.screenshot({ omitBackground: true }));
await p.setContent(`<body style="background:#ddd;display:flex;gap:16px;align-items:start;padding:20px">${[16, 24, 32, 48, 128, 256].map((s) => svg.replace("<svg", `<svg width="${s}" height="${s}"`)).join("")}</body>`);
writeFileSync(".fixtures/icon-sizes.png", await p.screenshot({ clip: { x: 0, y: 0, width: 660, height: 300 } }));
await b.close();
