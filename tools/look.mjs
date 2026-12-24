// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
// Look at the running app: node tools/look.mjs <file.png> [WxH] [light|dark] [script]
// The script runs with `page` in scope before the picture is taken.
import { mkdirSync } from "node:fs";
import { dirname } from "node:path";
import { chromium } from "@playwright/test";

const [file, size = "1440x900", theme = "", script = ""] = process.argv.slice(2);
const browser = await chromium.connectOverCDP("http://127.0.0.1:9347");
const page = browser.contexts()[0].pages()[0];
page.setDefaultTimeout(6000);
page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
page.on("console", (m) => ["error", "warning"].includes(m.type()) && console.log(m.type(), m.text().slice(0, 400)));
const [width, height] = size.split("x").map(Number);
await page.setViewportSize({ width, height });
if (theme) await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
try {
  if (script) {
    const v = await new (Object.getPrototypeOf(async () => {}).constructor)("page", script)(page);
    if (v !== undefined) console.log(typeof v === "string" ? v : JSON.stringify(v, null, 1));
  }
} catch (e) {
  console.log("SCRIPT", e.message.slice(0, 1200));
}
await page.waitForTimeout(350);
if (file !== "-") {
  mkdirSync(dirname(file), { recursive: true });
  await page.screenshot({ path: file });
}
await browser.close();
