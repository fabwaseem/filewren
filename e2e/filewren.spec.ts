// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { execFileSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";
import { type Browser, expect, type Locator, type Page, test } from "@playwright/test";
import type { Detail, DocRow, Drawer, Found, Overview } from "../src/lib/ipc";
import { answer, ask, attach, clean, copy, DATA, hash, out, paper } from "./app";

let browser: Browser;
let page: Page;
let nav: Locator;
let list: Locator;
let slip: Locator;
let says: Locator;
const errors: string[] = [];

test.beforeAll(async () => {
  clean();
  ({ browser, page } = await attach());
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(`${m.text()} ${m.location().url} in: ${test.info().title}`));
  nav = page.getByRole("navigation", { name: "Bureau" });
  list = page.getByRole("listbox", { name: "Documents" });
  slip = page.locator("[data-slip]");
  says = nav.getByRole("status");
});
test.afterAll(async () => {
  await browser.close();
});

const docs = (text: string, state: string | null = "any") => ask<Found>(page, "search", { text, state, sort: "date" }).then((f) => f.ids);
const rows = (ids: number[]) => ask<DocRow[]>(page, "rows", { ids, text: "" });
const detail = (id: number) => ask<Detail>(page, "detail", { id });
const drawers = () => ask<Drawer[]>(page, "drawers");
const drawer = (name: string) => nav.locator("[data-drawer]", { hasText: name });
const row = (name: string | RegExp) => list.getByRole("option").filter({ hasText: name });
const go = (name: string) => nav.getByRole("button", { name: new RegExp(`^${name}`) }).click();
const menu = async (of: Locator, item: string | RegExp) => {
  await of.click();
  await page.getByRole("menuitem", { name: item }).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
};
const more = (item: string | RegExp) => menu(page.getByRole("button", { name: "More for this document" }), item);
const say = (t: string | RegExp) => expect(says).toContainText(t);
// A notice may fade by itself between looking and clicking, so the page does both at once.
const quiet = () =>
  expect
    .poll(() =>
      says.evaluate((e) => {
        const all = e.querySelectorAll<HTMLElement>('[aria-label="Dismiss"]');
        for (const b of all) b.click();
        return all.length;
      }),
    )
    .toBe(0);
const allRead = () => expect.poll(async () => (await ask<number[]>(page, "counts"))[1], { timeout: 45_000 }).toBe(0);

test("first run opens the sample in one click", async () => {
  await expect(page.getByRole("heading", { name: /put away once and watched/ })).toBeVisible();
  await page.getByRole("button", { name: "Try it with sample papers" }).click();
  await expect(nav).toBeVisible();
  await expect(list.getByRole("option")).toHaveCount(6);
  await expect(nav).toContainText("These are invented sample papers");
  await allRead();
  await expect(row("Tarnbrook Water")).toContainText("£67.52");
  await expect(slip.getByLabel("From", { exact: true })).toHaveValue("Tarnbrook Water");
});

test("a suggestion shows where and why", async () => {
  await slip.getByLabel("From", { exact: true }).focus();
  await expect(page.locator("[data-evidence]")).toBeVisible();
  await expect(page.getByLabel("Filing slip")).toContainText("Likely.");
  await page.keyboard.press("Escape");
  await expect(page.locator("[data-evidence]")).toHaveCount(0);
  await expect(list).toBeFocused();
});

test("the pile clears by keyboard, and undo brings papers back", async () => {
  const before = (await drawers()).find((d) => d.name === "Household")?.count ?? 0;
  await page.keyboard.press("Enter");
  await expect(list.getByRole("option")).toHaveCount(5);
  await expect(drawer("Household")).toContainText(String(before + 1));
  await expect(slip.getByLabel("From", { exact: true })).not.toHaveValue("Tarnbrook Water");
  await page.keyboard.press("x");
  await expect(list.getByRole("option")).toHaveCount(4);
  await say("Set aside");
  await page.keyboard.press("Control+z");
  await expect(list.getByRole("option")).toHaveCount(5);
  await page.keyboard.press("Control+z");
  await expect(list.getByRole("option")).toHaveCount(6);
  await say("Undone");
  await quiet();
});

test("a correction becomes a rule in plain words", async () => {
  await row("Fernbridge Grocers").click();
  await page.keyboard.press("t");
  await expect(slip.getByLabel("Type", { exact: true })).toBeFocused();
  await page.keyboard.type("Groceries");
  await page.keyboard.press("d");
  await expect(slip.getByLabel("Type", { exact: true })).toHaveValue("Groceriesd");
  await slip.getByLabel("Type", { exact: true }).fill("Groceries");
  const d = slip.getByLabel("Drawer", { exact: true });
  await d.fill("mon");
  await page.keyboard.press("Enter");
  await expect(d).toHaveValue("Money");
  await slip.getByLabel("Add a tag").fill("food");
  await page.keyboard.press("Enter");
  await expect(slip.getByRole("button", { name: "Remove the tag food" })).toBeVisible();
  await page.keyboard.press("Enter");
  await say("Learned:");
  await says.getByRole("button", { name: "See rules" }).click();
  await expect(page.getByRole("region", { name: "Rules" })).toContainText("Fernbridge Grocers");
  await quiet();
});

test("rules can be switched, written and removed", async () => {
  const rules = page.getByRole("region", { name: "Rules" });
  await rules.getByRole("button", { name: "New rule" }).click();
  const box = page.getByRole("dialog");
  await box.getByLabel("Words", { exact: true }).fill("Radhaus");
  await box.getByLabel("Then").selectOption("tag");
  await box.getByLabel("Value").fill("bicycle");
  await box.getByRole("button", { name: "Save rule" }).click();
  const mine = rules.getByRole("listitem").filter({ hasText: "bicycle" });
  await expect(mine).toContainText("Written by you");
  await go("Inbox");
  await row("Radhaus").click();
  await expect(slip.getByRole("button", { name: "Remove the tag bicycle" })).toBeVisible();
  await go("Rules");
  await mine.getByRole("switch").click();
  await expect(mine.getByRole("switch")).not.toBeChecked();
  await mine.hover();
  await mine.getByRole("button", { name: "Remove" }).click();
  await expect(mine).toHaveCount(0);
});

test("search finds words, marks them and can be saved", async () => {
  const box = page.locator("#search");
  await box.fill("brake pads");
  await expect(list.getByRole("option")).not.toHaveCount(0);
  await expect(list.locator("mark").first()).toBeVisible();
  await page.keyboard.press("Enter");
  await page.keyboard.press("ArrowDown");
  await expect(page.locator("[data-page] span[class*='mix-blend']").first()).toBeVisible();
  await page.getByRole("button", { name: "Save this search" }).click();
  await expect(nav.getByRole("button", { name: "Brake pads", exact: true })).toBeVisible();
  await box.fill("from:tarn");
  await page.keyboard.press("Tab");
  await expect(box).toHaveValue('from:"Tarnbrook Water" ');
  await box.pressSequentially("year:2026-07");
  await expect(list.getByRole("option")).toHaveCount(1);
  await box.fill("over:2000 type:payslip");
  await expect(list.getByRole("option")).toHaveCount(4);
  await box.fill("zzyzx");
  await expect(page.getByRole("heading", { name: "Nothing found" })).toBeVisible();
  await box.press("Escape");
  await expect(box).toHaveValue("");
  await nav.getByRole("button", { name: "Forget the search Brake pads" }).click({ force: true });
  await expect(nav.getByRole("button", { name: "Brake pads", exact: true })).toHaveCount(0);
});

test("drawers can be added, renamed, ordered and removed", async () => {
  await nav.getByRole("button", { name: "New drawer" }).click();
  await page.getByRole("dialog").getByRole("textbox").fill("Garden: pots & plants");
  await page.getByRole("button", { name: "Add drawer" }).click();
  await expect(drawer("Garden")).toBeVisible();
  const d = (await drawers()).find((x) => x.name.startsWith("Garden"));
  expect(d?.folder).not.toMatch(/[<>:"/\\|?*]/);
  const opts = nav.getByRole("button", { name: /^More for Garden/ });
  await menu(opts, "Rename…");
  await page.getByRole("dialog").getByRole("textbox").fill("Allotment");
  await page.getByRole("button", { name: "Rename", exact: true }).click();
  const it = nav.getByRole("button", { name: "More for Allotment" });
  await menu(it, "Move earlier");
  await expect.poll(async () => (await drawers()).at(-2)?.name).toBe("Allotment");
  await menu(it, "Remove this drawer");
  await expect(drawer("Allotment")).toHaveCount(0);
});

test("a drawer can be locked, and its words leave the search", async () => {
  const more = nav.getByRole("button", { name: "More for Health" });
  const before = await docs("crown", null);
  expect(before.length).toBe(1);
  await menu(more, "Lock with a passphrase…");
  const box = page.getByRole("dialog");
  const pass = box.locator("input[type=password]");
  await pass.nth(0).fill("four quiet wooden herons");
  await pass.nth(1).fill("four quiet wooden heron");
  await expect(box).toContainText("not the same yet");
  await pass.nth(1).fill("four quiet wooden herons");
  await box.getByRole("checkbox").check();
  await box.getByRole("button", { name: "Encrypt this drawer" }).click();
  await say("is encrypted");
  await menu(more, "Lock now");
  await expect.poll(() => docs("crown", null)).toHaveLength(0);
  await expect(nav.getByRole("button", { name: /^Health ?, .*, locked/ })).toBeVisible();
  await drawer("Health").click();
  await box.locator("input").fill("wrong");
  await page.keyboard.press("Enter");
  await expect(box.getByRole("alert")).toBeVisible();
  await box.locator("input").fill("four quiet wooden herons");
  await page.keyboard.press("Enter");
  await expect(list.getByRole("option")).toHaveCount(1);
  await row("Fernbridge Dental").click();
  await expect
    .poll(() =>
      page
        .locator("[data-page] img")
        .first()
        .evaluate((i: HTMLImageElement) => i.naturalWidth),
    )
    .toBeGreaterThan(100);
  expect((await detail(before[0] ?? 0)).path).toMatch(/\.age$/);
  await menu(more, "Passphrase…");
  await page.getByRole("button", { name: "Remove the lock" }).click();
  await say("ordinary drawer again");
  await expect.poll(async () => (await detail((await docs("crown", null))[0] ?? 0)).path).toMatch(/\.pdf$/);
  await quiet();
});

test("many papers at once: tag, move, drag, copies and a list", async () => {
  await go("All papers");
  await page.locator("#search").fill("type:payslip");
  await expect(list.getByRole("option")).toHaveCount(4);
  await list.focus();
  await page.keyboard.press("Control+a");
  await expect(page.getByText("4 selected")).toBeVisible();
  await page.getByRole("button", { name: "Tag…" }).click();
  await page.getByRole("dialog").getByLabel("Tag", { exact: true }).fill("joinery");
  await page.getByRole("button", { name: "Add tag" }).click();
  await expect.poll(() => docs("tag:joinery")).toHaveLength(4);
  await page.getByRole("button", { name: "Move…" }).click();
  await page.getByRole("dialog").getByRole("button", { name: /^Tax/ }).click();
  await expect.poll(() => docs("drawer:Tax type:payslip")).toHaveLength(4);
  const actions = page.getByRole("button", { name: "More", exact: true });
  mkdirSync(out("copies"), { recursive: true });
  await answer(page, out("copies"));
  await menu(actions, "Save the originals…");
  await say("4 copies saved");
  expect(readdirSync(out("copies"))).toHaveLength(4);
  await answer(page, out("list.csv"));
  await menu(actions, "Save as a list…");
  await say("List saved");
  expect(readFileSync(out("list.csv"), "utf8")).toContain("Pemberley Joinery Ltd");
  // Drag all four back with the pointer.
  const from = await list.getByRole("option").first().boundingBox();
  const to = await drawer("Work").boundingBox();
  if (!from || !to) throw new Error("not on screen");
  await page.mouse.move(from.x + 200, from.y + 20);
  await page.mouse.down();
  await page.mouse.move(from.x + 100, from.y + 60, { steps: 4 });
  await page.mouse.move(to.x + 30, to.y + 20, { steps: 6 });
  await expect(page.getByText("4 documents", { exact: true })).toBeVisible();
  await page.mouse.up();
  await expect.poll(() => docs("drawer:Work type:payslip")).toHaveLength(4);
  await page.locator("#search").fill("");
  await quiet();
});

test("reminders can be done, moved and saved for a calendar", async () => {
  await go("Reminders");
  const r = page.getByRole("region", { name: "Reminders" });
  const first = r.getByRole("listitem").filter({ hasText: "Service due" });
  await expect(first).toContainText("Ravelin Garage");
  await menu(first.getByRole("button", { name: "Later" }), "A month later");
  await expect
    .poll(
      async () => (await ask<{ kind: string; date: string }[]>(page, "reminders", { done: false })).find((x) => x.kind === "service")?.date,
    )
    .toMatch(/^20\d\d-/);
  await first.getByRole("button", { name: "Done" }).click();
  await expect(first).toHaveCount(0);
  await r.getByRole("button", { name: "Show what is done" }).click();
  await first.getByRole("button", { name: "Open again" }).click();
  await r.getByRole("button", { name: "Show what is open" }).click();
  await expect(first).toBeVisible();
  await answer(page, out("dates.ics"));
  await r.getByRole("button", { name: "Save for my calendar…" }).click();
  await say("saved. Open the file");
  expect(readFileSync(out("dates.ics"), "utf8")).toContain("BEGIN:VEVENT");
  await quiet();
});

test("a bundle becomes one PDF or a ZIP", async () => {
  await go("Bundles");
  await page.getByRole("button", { name: "Make a bundle" }).first().click();
  const box = page.getByRole("dialog");
  await box.getByLabel("Name of the new bundle").fill("Kitchen claim: Aquila");
  await box.getByRole("radio", { name: /Insurance claim/ }).check();
  await box.getByRole("button", { name: "Make a new bundle" }).click();
  const b = page.getByRole("region", { name: "Kitchen claim" });
  const find = b.getByLabel("Find papers for this bundle");
  await find.fill("aquila");
  await b.getByRole("button", { name: /^Add Brightwell/ }).click();
  await find.fill("type:insurance");
  await expect(b.getByRole("button", { name: /^Add all 3/ })).toBeVisible();
  // Two clicks before the first is saved: neither may be lost.
  await b.evaluate((e) => {
    const all = [...e.querySelectorAll<HTMLElement>('button[aria-label^="Add "]')].slice(0, 2);
    for (const x of all) x.click();
  });
  await expect(b.locator("ol > li")).toHaveCount(3);
  await b.getByRole("button", { name: /^Add / }).click();
  await expect(b.locator("ol > li")).toHaveCount(4);
  const last = await b.locator("ol > li").last().innerText();
  await b.locator("ol > li").last().hover();
  await b.locator("ol > li").last().getByRole("button", { name: "Up" }).click();
  await expect.poll(() => b.locator("ol > li").nth(2).innerText()).toBe(last);
  await answer(page, out("bundle.pdf"));
  await b.getByRole("button", { name: "One PDF…" }).click();
  await say("PDF saved");
  await answer(page, out("bundle.zip"));
  await b.getByRole("button", { name: "ZIP…" }).click();
  await say("ZIP saved");
  const py =
    "import sys,fitz,zipfile;d=fitz.open(sys.argv[1]);print(len(d),len(d.get_toc()),d[0].get_text().count('Aquila'));print(len(zipfile.ZipFile(sys.argv[2]).namelist()))";
  const [pdf, zip] = execFileSync("python", ["-I", "-c", py, out("bundle.pdf"), out("bundle.zip")], { encoding: "utf8" })
    .trim()
    .split(/\r?\n/);
  expect(Number(pdf?.split(" ")[0])).toBeGreaterThanOrEqual(4);
  expect(Number(pdf?.split(" ")[1])).toBeGreaterThanOrEqual(3);
  expect(Number(zip)).toBeGreaterThanOrEqual(4);
  await quiet();
});

test("the lookout notices what is missing, dearer, about to renew or charged wrongly", async () => {
  await go("Lookout");
  const finds = page.getByRole("listbox", { name: "Things to see to" });
  for (const t of [
    "Last day to give notice: 21 Jan 2027",
    "The bank statement for October 2026 is missing",
    "Home insurance costs £43.50 a year more",
    "£10.00 more left the account than the invoice says",
    "The bill due in December 2026 has not come",
    "Paid twice?",
  ])
    await expect(finds).toContainText(t);
  const n = await finds.getByRole("option").count();
  // By keyboard alone: down to a finding, away with it, and back.
  await finds.focus();
  await page.keyboard.press("ArrowDown");
  await expect(finds.getByRole("option").nth(1)).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("x");
  await expect(finds.getByRole("option")).toHaveCount(n - 1);
  await says.getByRole("button", { name: "Bring back" }).click();
  await expect(finds.getByRole("option")).toHaveCount(n);
  await quiet();
  const later = finds.getByRole("option", { name: /Home insurance/ });
  await later.click();
  await menu(page.getByRole("button", { name: "Later" }), "In a month");
  await expect(later).toHaveCount(0);
  await page.getByRole("button", { name: /dealt with or put off/ }).click();
  await later.click();
  await page.getByRole("button", { name: "Bring back" }).first().click();
  await expect(finds.getByRole("option")).toHaveCount(n);
  await quiet();
});

test("a finding becomes a letter, in the language it needs", async () => {
  await page.getByRole("option", { name: /give notice/ }).click();
  await page.getByRole("button", { name: "Write the notice…" }).click();
  const box = page.getByRole("dialog");
  const text = box.getByLabel("The letter", { exact: true });
  await expect(text).toHaveValue(/Skylark Broadband[\s\S]*SKY-7741-2290[\s\S]*20 February 2027/);
  await box.getByLabel(/Your name and address/).fill("Rosalind Achterberg\n14 Larkspur Lane");
  await expect(text).toHaveValue(/^Rosalind Achterberg/);
  await box.getByLabel("Language of the letter").selectOption("deu");
  await expect(text).toHaveValue(/20\. Februar 2027/);
  await box.getByLabel("Language of the letter").selectOption("eng");
  await expect(text).toHaveValue(/20 February 2027/);
  await text.press("Control+End");
  await text.pressSequentially("\nRosalind");
  await answer(page, out("notice.pdf"));
  await box.getByRole("button", { name: "Save as PDF…" }).click();
  await say("Letter saved");
  const got = execFileSync(
    "python",
    ["-I", "-c", "import sys,fitz;sys.stdout.reconfigure(encoding='utf8');print(fitz.open(sys.argv[1])[0].get_text())", out("notice.pdf")],
    {
      encoding: "utf8",
    },
  );
  expect(got).toContain("SKY-7741-2290");
  expect(got.trim().endsWith("Rosalind")).toBe(true);
  await quiet();
});

test("every payment stands beside its paper", async () => {
  await page.getByRole("tab", { name: /^Bank/ }).click();
  const st = page.getByRole("region", { name: "Statement of 30 Nov 2026" });
  await expect(st).toContainText("the payments add up to the bank's closing balance");
  await expect(st.getByRole("row", { name: /TARNBROOK/ })).toContainText("Tarnbrook Water, Bill, 14 Oct 2026");
  await expect(st.getByRole("row", { name: /RAVELIN/ })).toContainText("says £254.04");
  await expect(st.getByRole("heading")).toContainText("4 of 7");
  await menu(st.getByRole("button", { name: "More for QUILLFEATHER GYM" }).first(), /Never for this payee/);
  await expect(st.getByRole("row", { name: /QUILLFEATHER.*No paper needed/ })).toHaveCount(2);
  await st.getByRole("button", { name: /No paper found/ }).click();
  const box = page.getByRole("dialog");
  await box.getByLabel("Find the paper").fill("grocers");
  await box
    .getByRole("button", { name: /Fernbridge Grocers/ })
    .first()
    .click();
  await expect(st.getByRole("heading")).toContainText("All 7");
  await st.getByRole("button", { name: "Bundle with papers" }).click();
  await expect(page.getByRole("region", { name: "Bank 2026-11 with papers" }).locator("ol > li")).toHaveCount(7);
  await quiet();
});

test("regular papers show their rhythm, and one can be left out", async () => {
  await go("Lookout");
  await page.getByRole("tab", { name: /^Regular/ }).click();
  const water = page.getByRole("listitem").filter({ hasText: "Tarnbrook Water" }).first();
  await expect(water).toContainText("every three months");
  await expect(page.getByRole("list", { name: /Kingsmere Savings Bank/ })).toContainText("Missing, around 30 Oct 2026");
  const bank = page.getByRole("button", { name: /^More for Kingsmere/ });
  await menu(bank, /Stop watching/);
  await expect(page.getByRole("heading", { name: "Ended, or not watched" })).toBeVisible();
  await menu(bank, "Watch it again");
  await expect(page.getByRole("heading", { name: "Ended, or not watched" })).toHaveCount(0);
});

test("a trusted sender files itself until the first correction", async () => {
  await go("Rules");
  await page.getByRole("button", { name: "New rule" }).click();
  const box = page.getByRole("dialog");
  await box.getByLabel("When").selectOption("sender");
  await box.getByLabel("Sender", { exact: true }).fill("Tarnbrook Water");
  await page.keyboard.press("Tab");
  await box.getByLabel("Then").selectOption("auto");
  await box.getByRole("button", { name: "Save rule" }).click();
  await expect.poll(() => docs("is:self", null).then((v) => v.length), { timeout: 30_000 }).toBe(1);
  await say("filed itself");
  await says.getByRole("button", { name: "Show" }).click();
  await list.getByRole("option").first().click();
  await expect(page.getByLabel("Filing slip")).toContainText("Filed itself, not looked at yet");
  await slip.getByLabel("Type", { exact: true }).fill("Letter");
  // With the list of suggestions still open: one click must be enough.
  await page.locator("button", { hasText: "Save changes" }).click();
  await expect
    .poll(async () => (await ask<{ target: string; enabled: boolean }[]>(page, "rules")).find((r) => r.target === "auto")?.enabled)
    .toBe(false);
  await page.locator("#search").fill("");
  await quiet();
});

test("your own archive starts empty and takes every kind of file unharmed", async () => {
  await page.getByRole("button", { name: "Start my own archive" }).click();
  await page.getByRole("button", { name: "Open my archive" }).click();
  await expect(page.getByRole("heading", { name: "The tray is empty" })).toBeVisible();
  const files = [
    "scan-deu.pdf",
    "two-pages.tif",
    "statement mail.eml",
    "protected.pdf",
    "damaged.pdf",
    "empty.pdf",
    "not really.pdf",
    "three-pages-blank-middle.pdf",
    "upside-down.pdf",
    "skew-minus-6.pdf",
  ].map(paper);
  files.push(
    ...readdirSync(".fixtures/papers")
      .filter((f) => /^(A very|Ünï)/.test(f))
      .map(paper),
  );
  const before = files.map(hash);
  await answer(page, files);
  await page.keyboard.press("Control+o");
  await say(/documents? added/);
  await says.getByRole("button", { name: "Show" }).click();
  await expect(page.getByRole("dialog")).toContainText("not really.pdf");
  await page.keyboard.press("Escape");
  await allRead();
  expect(files.map(hash)).toEqual(before);
  const inside = await Promise.all((await docs("", "inbox")).map(detail));
  const root = (await ask<Overview>(page, "app_overview")).archive?.root;
  for (const d of inside) {
    expect(hash(`${root}\\${d.path}`), d.path).toBe(d.sha256);
    if (d.row.sourceKind !== "email") expect(before, d.row.sourceName).toContain(d.sha256);
  }
  await answer(page, [paper("scan-deu.pdf")]);
  await page.keyboard.press("Control+o");
  await say("already here");
  await quiet();
});

test("a password opens a protected PDF, and a damaged one can still be filed", async () => {
  const id = (await rows(await docs("", "inbox"))).find((r) => r.reading === "password")?.id;
  expect(id).toBeTruthy();
  await list.locator(`#doc-${id}`).click();
  await page.getByLabel("Password of this PDF").fill("canal-museum");
  await page.getByRole("button", { name: "Open it" }).click();
  await expect.poll(async () => (await detail(id ?? 0)).row.reading).toBe("done");
  await expect
    .poll(() =>
      page
        .locator("[data-page] img")
        .first()
        .evaluate((i: HTMLImageElement) => i.naturalWidth),
    )
    .toBeGreaterThan(100);
  const bad = (await rows(await docs("", "inbox"))).find((r) => r.reading === "failed")?.id;
  if (bad) {
    await list.locator(`#doc-${bad}`).click();
    await expect(page.getByRole("heading", { name: "This document could not be read" })).toBeVisible();
  }
});

test("page tools: turn, tilt, blank pages, original view, zoom, copy, save, print", async () => {
  const all = await rows(await docs("", "inbox"));
  const three = all.find((r) => r.sourceName.startsWith("three-pages"));
  await list.locator(`#doc-${three?.id}`).click();
  await expect(page.getByText("Page 2 is blank")).toBeVisible();
  await page.getByRole("button", { name: "Show it", exact: true }).click();
  await expect(page.getByText("Page 2 is blank")).toHaveCount(0);
  const skew = all.find((r) => r.sourceName.startsWith("skew"))?.id ?? 0;
  await list.locator(`#doc-${skew}`).click();
  const was = await detail(skew);
  expect(Math.abs(was.pageList[0]?.skew ?? 0)).toBeGreaterThan(4);
  const img = page.locator("[data-page] img").first();
  await page.getByRole("button", { name: "Show it as it was scanned" }).click();
  await expect(img).toHaveAttribute("src", /original/);
  await page.keyboard.press("o");
  await expect(img).not.toHaveAttribute("src", /original/);
  await more("Do not straighten this page");
  await expect.poll(async () => (await detail(skew)).pageList[0]?.skew).toBe(0);
  await page.keyboard.press("]");
  await expect.poll(async () => (await detail(skew)).pageList[0]?.skew).toBe(0.5);
  await page.keyboard.press("r");
  await expect.poll(async () => (await detail(skew)).pageList[0]?.rotation).toBe(90);
  for (let i = 0; i < 3; i++) await page.getByRole("button", { name: "Turn this page" }).click();
  await expect.poll(async () => (await detail(skew)).pageList[0]?.rotation).toBe(0);
  const w = (await img.boundingBox())?.width ?? 0;
  await page.keyboard.press("+");
  await expect.poll(async () => (await img.boundingBox())?.width).toBeGreaterThan(w * 1.1);
  await page.keyboard.press("0");
  await allRead();
  await answer(page, out("copy.pdf"));
  await more("Save the original…");
  await say("Copy saved");
  expect(hash(out("copy.pdf"))).toBe(was.sha256);
  await quiet();
  await answer(page, out("searchable.pdf"));
  await more("Save a searchable PDF…");
  await say("Copy saved");
  const words = execFileSync(
    "python",
    ["-I", "-c", "import sys,fitz;print(len(fitz.open(sys.argv[1])[0].get_text().split()))", out("searchable.pdf")],
    { encoding: "utf8" },
  );
  expect(Number(words)).toBeGreaterThan(20);
  await page.evaluate(() => {
    const w = window as unknown as { __prints: number };
    w.__prints = 0;
    window.print = () => {
      w.__prints = document.querySelectorAll("#print img").length;
    };
  });
  await page.keyboard.press("Control+p");
  await expect.poll(() => page.evaluate(() => (window as unknown as { __prints: number }).__prints)).toBe(1);
  await quiet();
});

test("a stack can be split by hand and joined again", async () => {
  const three = (await rows(await docs("", "inbox"))).find((r) => r.sourceName.startsWith("three-pages"))?.id;
  await list.locator(`#doc-${three}`).click();
  const n = (await docs("", "inbox")).length;
  await more("Split into several documents…");
  await page.getByRole("button", { name: "Cut before page 2" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Split", exact: true }).click();
  await say("Split into 2");
  await allRead();
  await expect.poll(async () => (await docs("", "inbox")).length).toBe(n + 1);
  await quiet();
  const part = (await rows(await docs("", "inbox"))).find((r) => r.sourceKind === "split" || /three-pages/.test(r.sourceName))?.id;
  await list.locator(`#doc-${part}`).click();
  await page.getByRole("button", { name: "About this file" }).click();
  await page.getByRole("button", { name: "Put the stack back together" }).click();
  await say("whole again");
  await expect.poll(async () => (await docs("", "inbox")).length).toBe(n);
  await quiet();
});

test("the scanner's pages become one document, and a watched folder is emptied into the inbox", async () => {
  const n = (await docs("", "inbox")).length;
  await menu(nav.getByRole("button", { name: "Add papers" }), /From the scanner/);
  await page.getByRole("dialog").getByRole("button", { name: "Scan", exact: true }).click();
  await expect.poll(async () => (await docs("", "inbox")).length, { timeout: 30_000 }).toBeGreaterThan(n);
  await quiet();
  mkdirSync(out("watched"), { recursive: true });
  copy(paper("scan-fra.pdf"), out("watched/already there.pdf"));
  await menu(nav.getByRole("button", { name: "Add papers" }), /Watch a folder/);
  const box = page.getByRole("dialog");
  await answer(page, out("watched"));
  await box.getByRole("button", { name: "Choose…" }).click();
  await box.getByRole("radio", { name: /Move it/ }).check();
  await box.getByRole("checkbox", { name: /Also take in/ }).check();
  await box.getByRole("button", { name: "Watch it" }).click();
  await expect.poll(() => docs("électricité valbrume", "inbox").then((v) => v.length), { timeout: 30_000 }).toBeGreaterThan(0);
  copy(paper("scan-spa.pdf"), out("watched/new one.pdf"));
  await expect.poll(() => existsSync(out("watched/Added to Filewren/new one.pdf")), { timeout: 30_000 }).toBe(true);
  expect(hash(out("watched/Added to Filewren/new one.pdf"))).toBe(hash(paper("scan-spa.pdf")));
  await allRead();
  await answer(page, out("separators.pdf"));
  await menu(nav.getByRole("button", { name: "Add papers" }), /Print separator/);
  await box.getByRole("button", { name: "Save as PDF…" }).click();
  await say("Separator sheets saved");
  await quiet();
});

test("settings: hints with a source, checking the archive, export, stray files", async () => {
  await go("Inbox");
  await page.getByRole("button", { name: "List options" }).click();
  await page.getByRole("menuitem", { name: /File all as suggested/ }).click();
  await say("filed as suggested");
  await quiet();
  await nav.getByRole("button", { name: "Settings" }).click();
  const s = page.getByRole("region", { name: "Settings", exact: true });
  await s.getByLabel("Light or dark").selectOption("dark");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await s.getByLabel("Light or dark").selectOption("light");
  await s.getByLabel("Country").selectOption("GB");
  await s.getByRole("checkbox", { name: "German" }).click();
  await expect(s.getByRole("checkbox", { name: "German" })).toBeChecked();
  await expect.poll(async () => (await ask<Overview>(page, "app_overview")).archive?.settings.languages).toContain("deu");
  const root = (await ask<Overview>(page, "app_overview")).archive?.root ?? "";
  const one = (await Promise.all((await docs("", null)).map(detail)))[0];
  if (!one) throw new Error("nothing filed");
  const path = `${root}\\${one.path}`;
  const good = readFileSync(path);
  // Originals are write-protected, so an accident takes some effort.
  expect(() => writeFileSync(path, good)).toThrow();
  chmodSync(path, 0o666);
  writeFileSync(path, Buffer.concat([good, Buffer.from("changed by something else")]));
  copy(paper("scan-nld.pdf"), `${root}\\Other\\put here by hand.pdf`);
  await s.getByRole("button", { name: "Check now" }).click();
  await expect(s.getByText("Changed by another program since they came in")).toBeVisible();
  await expect(s.getByText(/put here by hand/)).toBeVisible();
  await s.getByRole("button", { name: "Add them to the inbox" }).click();
  await say("added to the inbox");
  writeFileSync(path, good);
  await s.getByRole("button", { name: "Check now" }).click();
  await expect(s.getByText(/are exactly as they came in/)).toBeVisible();
  mkdirSync(out("export"), { recursive: true });
  await answer(page, out("export"));
  await s.getByRole("button", { name: "Export…" }).click();
  await say("exported");
  const seen = (dir: string): string[] =>
    readdirSync(dir, { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? seen(`${dir}/${f.name}`) : [`${dir}/${f.name}`]));
  expect(seen(out("export")).length).toBeGreaterThan(10);
  await quiet();
});

test("About names the maker, and only listed addresses can be opened", async () => {
  await nav.getByRole("button", { name: "Settings" }).click();
  const about = page.getByRole("region", { name: "About", exact: true });
  await expect(about).toContainText("Made by Waseem Anjum");
  await expect(about).toContainText("Copyright © 2026 Waseem Anjum.");
  await expect(about).toContainText("GNU Affero General Public License, version 3");
  await page.evaluate(async () => {
    const w = window as unknown as {
      opened: string[];
      __TAURI_INTERNALS__: {
        invoke: (c: string, a: unknown) => Promise<unknown>;
        transformCallback: (f: (e: { payload: string }) => void) => number;
      };
    };
    w.opened = [];
    const t = w.__TAURI_INTERNALS__;
    await t.invoke("plugin:event|listen", {
      event: "would-open",
      target: { kind: "Any" },
      handler: t.transformCallback((e) => w.opened.push(e.payload)),
    });
  });
  const opened = () => page.evaluate(() => (window as unknown as { opened: string[] }).opened);
  await about.getByRole("button", { name: "fabwaseem.com" }).click();
  await expect.poll(opened).toEqual(["https://fabwaseem.com/"]);
  await about.getByRole("button", { name: "Source code" }).click();
  await expect.poll(opened).toHaveLength(2);
  expect((await opened())[1]).toBe("https://github.com/fabwaseem/filewren");
  await about.getByRole("button", { name: "Licence", exact: true }).click();
  await about.getByRole("button", { name: "Notices" }).click();
  await expect.poll(opened).toHaveLength(4);
  const shown = (await opened()).slice(2);
  expect(shown.map((f) => basename(f, ".txt"))).toEqual(["LICENSE", "THIRD-PARTY.md"]);
  for (const f of shown) expect(existsSync(f)).toBe(true);
  await expect(ask(page, "link_open", { url: "https://fabwaseem.com.example.org/" })).rejects.toThrow();
  expect(await opened()).toHaveLength(4);
});

test("set aside, bring back, and the Recycle Bin only after asking", async () => {
  await allRead();
  await go("Inbox");
  const n = (await docs("", "inbox")).length;
  await list.getByRole("option").first().click();
  await page.keyboard.press("Delete");
  await expect.poll(async () => (await docs("", "inbox")).length).toBe(n - 1);
  await go("Set aside");
  await list.getByRole("option").first().click();
  await page.getByRole("button", { name: "Bring back" }).click();
  await expect.poll(async () => (await docs("", "inbox")).length).toBe(n);
  await page.getByRole("button", { name: "List options" }).click();
  await page.getByRole("menuitem", { name: /Empty into the Recycle Bin/ }).click();
  await expect(page.getByRole("dialog")).toContainText("Recycle Bin");
  await page.getByRole("button", { name: "Keep them" }).click();
  await quiet();
});

test("the palette and the list of shortcuts", async () => {
  await page.keyboard.press("Control+k");
  await page.keyboard.type("remind");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("region", { name: "Reminders" })).toBeVisible();
  await page.keyboard.press("Control+k");
  await page.keyboard.type("scan");
  await expect(page.getByRole("dialog").getByRole("option").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("?");
  await expect(page.getByRole("dialog", { name: "Keyboard shortcuts" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Alt+1");
  await expect(page.getByRole("region", { name: "Inbox" })).toBeVisible();
});

test("hundreds of papers come in without a limit", async () => {
  test.setTimeout(150_000);
  mkdirSync(out("many"), { recursive: true });
  for (let i = 0; i < 200; i++) {
    const text = `BT /F1 14 Tf 60 740 Td (Note number ${i} from Quillfeather Stationers) Tj ET`;
    writeFileSync(
      out(`many/note ${i}.pdf`),
      `%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>endobj\n4 0 obj<</Length ${text.length}>>stream\n${text}\nendstream endobj\n5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF`,
    );
  }
  await answer(page, out("many"));
  await menu(nav.getByRole("button", { name: "Add papers" }), /Everything in a folder/);
  await expect.poll(async () => (await ask<Overview>(page, "app_overview")).held, { timeout: 60_000 }).toBeGreaterThan(210);
  await expect(nav).not.toContainText(/free|trial|Pro\b/);
  await allRead();
  expect((await docs("quillfeather")).length).toBeGreaterThanOrEqual(200);
  await quiet();
});

test("nothing went wrong unseen", async () => {
  expect(errors).toEqual([]);
  expect(basename(DATA)).toBe("e2e");
});
