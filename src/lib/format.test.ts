// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { describe, expect, it } from "vitest";
import { day, daysUntil, filter, groups, inDays, label, money, readAmount, readDate, sureWord, toggleFilter } from "./format";

const now = new Date(2026, 11, 24);

describe("dates", () => {
  it("reads what people type", () => {
    const cases: [string, string | null][] = [
      ["14.12.26", "2026-12-14"],
      ["14/12", "2026-12-14"],
      ["1412", "2026-12-14"],
      ["14122025", "2025-12-14"],
      ["14 dec 2025", "2025-12-14"],
      ["14. Dezember 2025", null],
      ["December 14, 2025", "2025-12-14"],
      ["2025-02-29", null],
      ["2024-2-29", "2024-02-29"],
      ["today", "2026-12-24"],
      ["31/02/2026", null],
      ["soon", null],
      ["", null],
    ];
    for (const [text, want] of cases) expect(readDate(text, false, now), text).toBe(want);
  });
  it("uses the chosen order only when both fit", () => {
    expect(readDate("03/04/26", false)).toBe("2026-04-03");
    expect(readDate("03/04/26", true)).toBe("2026-03-04");
    expect(readDate("25/04/26", true)).toBe("2026-04-25");
  });
  it("counts days across daylight saving", () => {
    expect(day("2026-03-01")).toBe("1 Mar 2026");
    expect(daysUntil("2027-04-01", now)).toBe(98);
    expect(inDays("2026-12-25", now)).toBe("tomorrow");
    expect(inDays("2026-12-14", now)).toBe("10 days ago");
  });
});

describe("amounts", () => {
  it("reads both ways of writing them", () => {
    const cases: [string, number | null][] = [
      ["84.20", 8420],
      ["£1,234.50", 123450],
      ["1.234,5", 123450],
      ["1,234", 123400],
      ["12", 1200],
      ["-3.05", -305],
      ["none", null],
      [".50", 50],
    ];
    for (const [t, want] of cases) expect(readAmount(t), t).toBe(want);
  });
  it("writes them", () => {
    expect(money(123450, "GBP")).toBe("£1,234.50");
    expect(money(-305, "PLN")).toBe("-3.05 zł");
    expect(money(100, null)).toBe("1.00");
  });
});

describe("lists", () => {
  it("names documents by what is known", () => {
    const r = { sender: null, kind: null, title: null, sourceName: "Scan 0001.pdf" };
    expect(label(r)).toEqual({ main: "Scan 0001.pdf", sub: "" });
    expect(label({ ...r, sender: "Tarnbrook Water", kind: "Bill" })).toEqual({ main: "Tarnbrook Water", sub: "Bill" });
  });
  it("puts filters in and out", () => {
    const f = filter("from", "Tarnbrook Water");
    expect(f).toBe('from:"Tarnbrook Water"');
    expect(toggleFilter("water", f)).toBe(`water ${f}`);
    expect(toggleFilter(`water ${f}`, f)).toBe("water");
  });
  it("splits pages", () => {
    expect(groups(5, [2, 4])).toEqual([[0, 1], [2, 3], [4]]);
    expect(groups(2, [0, 2, 9])).toEqual([[0, 1]]);
  });
  it("never calls a weak guess likely", () => {
    expect([0.9, 0.6, 0.3].map(sureWord)).toEqual(["likely", "unsure", "a guess"]);
  });
});
