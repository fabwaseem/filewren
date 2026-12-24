// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
// How fast the running program answers: node tools/speed.mjs. Fill its archive with tools/many.py first.
import { chromium } from "@playwright/test";

const browser = await chromium.connectOverCDP("http://127.0.0.1:9347");
const page = browser.contexts()[0].pages()[0];
page.setDefaultTimeout(15000);
const mid = (v) => [...v].sort((a, b) => a - b)[Math.floor(v.length / 2)];
const show = (what, v) => console.log(`${what}: middle ${mid(v).toFixed(0)} ms, slowest ${Math.max(...v).toFixed(0)} ms (${v.length} times)`);

const ask = (cmd, args, n = 7) =>
  page.evaluate(
    async ([cmd, args, n]) => {
      const out = [];
      for (let i = 0; i < n; i++) {
        const t = performance.now();
        await window.__TAURI_INTERNALS__.invoke(cmd, args);
        out.push(performance.now() - t);
      }
      return out;
    },
    [cmd, args, n],
  );
console.log("documents:", await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke("app_overview")).held));
show("search, one common word", await ask("search", { text: "bicycle", state: null, sort: "best" }));
show("search, two words and a filter", await ask("search", { text: "washing warranty type:invoice", state: null, sort: "date" }));
show("search, one rare word", await ask("search", { text: "ref777x1", state: null, sort: "best" }));
show("lookout, asked again", await ask("lookout", {}));

// From the key press until the new rows are on the screen.
const screen = async (name, act, sign) => {
  const v = [];
  for (let i = 0; i < 5; i++) {
    const wait = page.evaluate((sign) => {
      const t = performance.now();
      const before = document.querySelector(sign)?.textContent;
      return new Promise((r) => {
        const look = () => {
          const now = document.querySelector(sign)?.textContent;
          if (now && now !== before) r(performance.now() - t);
          else if (performance.now() - t > 5000) r(-1);
          else requestAnimationFrame(look);
        };
        look();
      });
    }, sign);
    await act(i);
    v.push(await wait);
  }
  show(name, v);
};
const nav = page.getByRole("navigation");
await nav.getByRole("button", { name: /^All papers/ }).click();
await page.locator("[role=listbox] [role=option]").first().waitFor();
const words = ["garden", "telecom", "holiday", "clinic", "motors"];
await screen("typing a word until its papers are on screen", (i) => page.locator("#search").fill(words[i]), "[role=listbox] [role=option]");
await page.locator("#search").fill("");
await page.waitForTimeout(600);
const frames = await page.evaluate(async () => {
  const box = [...document.querySelectorAll("[role=listbox], [role=listbox] *")].find((e) => e.scrollHeight > e.clientHeight + 1000) ?? document.querySelector("[role=listbox]").parentElement;
  const v = [];
  let last = performance.now();
  for (let i = 0; i < 180; i++) {
    box.scrollTop += 900;
    await new Promise(requestAnimationFrame);
    const t = performance.now();
    v.push(t - last);
    last = t;
  }
  return { v, moved: box.scrollTop };
});
show(`scrolling ${Math.round(frames.moved / 58)} rows, one frame`, frames.v);
// Fast scrolling must leave no queue of requests behind.
const call = (c, a = {}) =>
  page.evaluate(
    async ([c, a]) => {
      const t = performance.now();
      await window.__TAURI_INTERNALS__.invoke(c, a);
      return performance.now() - t;
    },
    [c, a],
  );
show("first answer right after scrolling", [await call("counts")]);
const ids = await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke("search", { text: "", state: "any", sort: "arrival" })).ids);
const some = [];
for (let i = 0; i < 7; i++) some.push(await call("rows", { ids: ids.slice(i * 1000, i * 1000 + 50), text: "" }));
show("50 rows", some);
const one = [];
for (let i = 0; i < 7; i++) one.push(await call("detail", { id: ids[i * 1000] }));
show("opening a paper's details", one);
for (const text of ["is:scan", "is:untagged", "is:reminder", "is:expired"]) show(`filter ${text}`, [await call("search", { text, state: "any", sort: "arrival" })]);
await browser.close();
