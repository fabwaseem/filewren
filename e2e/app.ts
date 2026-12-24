// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { type Browser, chromium, type Page } from "@playwright/test";

export const OUT = resolve(".fixtures/e2e-out");
export const paper = (n: string) => resolve(".fixtures/papers", n);
export const out = (n: string) => resolve(OUT, n);
export const DATA = resolve(".fixtures/data/e2e");
export const hash = (p: string) => createHash("sha256").update(readFileSync(p)).digest("hex");

export function clean() {
  if (existsSync(OUT)) rmSync(OUT, { recursive: true });
  mkdirSync(OUT, { recursive: true });
}
export const copy = (from: string, to: string) => cpSync(from, to);

export async function attach(): Promise<{ browser: Browser; page: Page }> {
  const browser = await chromium.connectOverCDP("http://127.0.0.1:9347");
  let page: Page | undefined;
  for (let i = 0; i < 80 && !page; i++) {
    page = browser
      .contexts()[0]
      ?.pages()
      .find((p) => /localhost:1447/.test(p.url()));
    if (!page) await new Promise((r) => setTimeout(r, 250));
  }
  if (!page) throw new Error("Filewren is not running with its test port open.");
  page.setDefaultTimeout(8000);
  await page.setViewportSize({ width: 1440, height: 900 });
  return { browser, page };
}

/** The next Windows file picker answers with this. Everything else reaches the real program. */
export async function answer(page: Page, value: string | string[] | null) {
  await page.evaluate((v) => {
    const w = window as unknown as { __answers?: unknown[] };
    w.__answers = [...(w.__answers ?? []), v];
  }, value);
}

/** Ask the program directly, to compare what the screen says with what is stored. */
export function ask<T>(page: Page, command: string, args: object = {}): Promise<T> {
  return page.evaluate(
    ([c, a]) =>
      (window as unknown as { __TAURI_INTERNALS__: { invoke(c: string, a: object): Promise<T> } }).__TAURI_INTERNALS__.invoke(
        c as string,
        a as object,
      ),
    [command, args] as const,
  );
}
