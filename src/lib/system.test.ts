// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { afterEach, expect, test, vi } from "vitest";

const AGENTS = {
  windows: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/140",
  mac: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15",
  linux: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15",
};
const on = async (agent: string) => {
  vi.resetModules();
  vi.stubGlobal("navigator", { userAgent: agent });
  return { ...(await import("./system")), ...(await import("./ipc")) };
};
afterEach(() => vi.unstubAllGlobals());

test("keys carry the names on the keyboard", async () => {
  expect((await on(AGENTS.mac)).keyNames("Ctrl F or /")).toBe("Cmd F or /");
  expect((await on(AGENTS.mac)).keyNames("Alt 1 to 6")).toBe("Option 1 to 6");
  expect((await on(AGENTS.linux)).keyNames("Ctrl F")).toBe("Ctrl F");
});

test("Cmd works on a Mac only", async () => {
  expect((await on(AGENTS.mac)).cmd({ ctrlKey: false, metaKey: true })).toBe(true);
  expect((await on(AGENTS.windows)).cmd({ ctrlKey: false, metaKey: true })).toBe(false);
});

test("scanning is offered on Windows only, and pages are asked for in the system's way", async () => {
  const w = await on(AGENTS.windows);
  expect([w.CAN_SCAN, w.pageUrl(1, 0, 60, 0).startsWith("http://page.localhost/1/")]).toEqual([true, true]);
  for (const a of [AGENTS.mac, AGENTS.linux]) {
    const s = await on(a);
    expect([s.CAN_SCAN, s.pageUrl(1, 0, 60, 0).startsWith("page://localhost/1/")]).toEqual([false, true]);
  }
});
