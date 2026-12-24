// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
// Opens an empty archive of one's own in the running test copy, for tools/many.py to fill.
import { chromium } from "@playwright/test";

const b = await chromium.connectOverCDP("http://127.0.0.1:9347");
const p = b.contexts()[0].pages()[0];
await p.getByRole("button", { name: "Open my archive" }).click();
await p.getByRole("heading", { name: "The tray is empty" }).waitFor();
await b.close();
