// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { describe, expect, it } from "vitest";
import type { Detail } from "@/lib/ipc";
import { guessFor, same, slipOf, usualLead } from "./filing";

const g = <T>(value: T, sure = 0.9) => ({ value, sure, why: "Follows “Bill date”.", quote: null, page: 0, at: null, rule: null });
const doc = (checked: string[] = []): Detail =>
  ({
    row: {
      id: 1,
      state: "inbox",
      date: "2026-12-14",
      sender: "Tarnbrook Water",
      kind: "Bill",
      title: null,
      amount: 6752,
      currency: "GBP",
      drawer: 1,
      tags: ["b", "a"],
    },
    facts: {
      date: g("2026-12-14"),
      sender: g("Tarnbrook Water"),
      kind: g("Bill"),
      amount: g({ minor: 6752, currency: "GBP" }),
      title: null,
      drawer: g(1),
      tags: [],
      reminders: [
        { kind: "payment", guess: g("2027-01-11") },
        { kind: "expiry", guess: g("2030-01-01", 0.3) },
      ],
      checked,
    },
    notes: "",
    reminders: [],
  }) as unknown as Detail;

describe("filing slip", () => {
  it("offers only reminders that are fairly sure", () => {
    expect(slipOf(doc()).reminders).toEqual([{ kind: "payment", date: "2027-01-11", lead: usualLead("payment"), note: "" }]);
  });
  it("marks guesses until they are changed or checked", () => {
    const d = doc();
    const s = slipOf(d);
    expect(guessFor(d, s, "sender")?.sure).toBe(0.9);
    expect(guessFor(d, s, "amount")).not.toBeNull();
    expect(guessFor(d, { ...s, sender: "Other" }, "sender")).toBeNull();
    expect(guessFor(doc(["sender"]), s, "sender")).toBeNull();
    expect(guessFor(d, s, "title")).toBeNull();
  });
  it("does not call reordered tags a change", () => {
    const s = slipOf(doc());
    expect(same(s, { ...s, tags: ["a", "b"] })).toBe(true);
    expect(same(s, { ...s, notes: "x" })).toBe(false);
  });
});
