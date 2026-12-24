// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
// Pictures of every main screen: node tools/tour.mjs <dir> [WxH] [light|dark] [name,name]
import { mkdirSync } from "node:fs";
import { chromium } from "@playwright/test";

const [dir, size = "1440x900", theme = "light", only = ""] = process.argv.slice(2);
mkdirSync(dir, { recursive: true });
const browser = await chromium.connectOverCDP("http://127.0.0.1:9347");
const page = browser.contexts()[0].pages()[0];
page.setDefaultTimeout(2500);
page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
page.on("console", (m) => ["error", "warning"].includes(m.type()) && console.log(m.type(), m.text().slice(0, 300), m.location().url));
const [width, height] = size.split("x").map(Number);
await page.setViewportSize({ width, height });
await page.reload();
const sample = page.getByRole("button", { name: "Try it with sample papers" });
await sample.or(page.getByRole("navigation")).first().waitFor({ timeout: 15000 });
if (await sample.isVisible()) {
  await sample.click();
  await page.getByRole("navigation").waitFor({ timeout: 20000 });
  await page.waitForTimeout(9000);
}
await page.evaluate((t) => (document.documentElement.dataset.theme = t), theme);
const nav = page.getByRole("navigation");
const esc = () => page.keyboard.press("Escape");
const shots = {
  inbox: async () => nav.getByRole("button", { name: /^Inbox/ }).click(),
  why: async () => page.getByLabel("From", { exact: true }).focus(),
  drawer: async () => nav.getByRole("button", { name: /^Household/ }).click(),
  document: async () => page.locator(".row").nth(1).click(),
  search: async () => { await page.locator("#search").fill("water"); await page.waitForTimeout(400); await page.keyboard.press("Enter"); },
  suggest: async () => page.locator("#search").fill("from:ta"),
  all: async () => { await page.locator("#search").fill(""); await nav.getByRole("button", { name: /^All papers/ }).click(); },
  lookout: async () => nav.getByRole("button", { name: /^Lookout/ }).click(),
  missing: async () => page.getByRole("option", { name: /is missing/ }).click(),
  notice: async () => page.getByRole("option", { name: /give notice/ }).click(),
  letter: async () => page.getByRole("button", { name: /^Write the notice/ }).click(),
  regular: async () => { await esc(); await page.getByRole("tab", { name: /^Regular/ }).click(); },
  bank: async () => page.getByRole("tab", { name: /^Bank/ }).click(),
  choose: async () => page.getByRole("button", { name: /No paper found/ }).first().click(),
  reminders: async () => { await esc(); await nav.getByRole("button", { name: /^Reminders/ }).click(); },
  bundles: async () => nav.getByRole("button", { name: /^Bundles/ }).click(),
  rules: async () => nav.getByRole("button", { name: /^Rules/ }).click(),
  settings: async () => nav.getByRole("button", { name: "Settings" }).click(),
  palette: async () => page.keyboard.press("Control+k"),
  keys: async () => { await esc(); await page.keyboard.press("?"); },
  scan: async () => { await esc(); await nav.getByRole("button", { name: "Add papers" }).click(); await page.waitForTimeout(200); await page.getByRole("menuitem", { name: /scanner/ }).click(); },
  add: async () => { await esc(); await nav.getByRole("button", { name: "Add papers" }).click(); },
};
const axe = process.env.AXE ? (await import("node:fs")).readFileSync("node_modules/axe-core/axe.min.js", "utf8") : "";
if (axe) await page.evaluate(axe);
let bad = 0;
for (const [name, go] of Object.entries(shots)) {
  if (only && !only.split(",").includes(name)) continue;
  try {
    await go();
  } catch (e) {
    console.log(name, e.message.slice(0, 300));
  }
  await page.waitForTimeout(450);
  await page.screenshot({ path: `${dir}/${name}.png` });
  if (axe) {
    const r = await page.evaluate(async () => {
      const r = await window.axe.run(document, { runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"] });
      return r.violations.map((v) => `${v.impact} ${v.id} x${v.nodes.length}: ${v.nodes.slice(0, 3).map((n) => n.target.join(" ") + " | " + (n.any[0]?.message ?? n.all[0]?.message ?? n.none[0]?.message ?? "")).join(" || ")}`);
    });
    bad += r.length;
    for (const v of r) console.log(`[${name}] ${v.slice(0, 700)}`);
  }
  const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
  if (wide) console.log(name, "is wider than the window");
}
if (axe) console.log(`axe: ${bad} findings`);
await esc();
await browser.close();
