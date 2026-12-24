// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { describe, expect, it } from "vitest";
import type { Finding } from "@/lib/ipc";
import { about, headline, months, reason } from "./say";

const base: Finding = {
  key: "k",
  what: "missing",
  sender: "Kingsmere Savings Bank",
  kind: "Bank statement",
  title: null,
  reference: null,
  date: "2026-10-30",
  ends: null,
  docs: [1, 2],
  was: null,
  now: null,
  stake: null,
  every: 1,
  count: 3,
  sameSeason: false,
  renews: false,
  quote: null,
  sure: 0.8,
  unchecked: false,
  state: "open",
  until: null,
};
const gbp = (minor: number) => ({ minor, currency: "GBP" });

describe("what the lookout says", () => {
  it("names the paper and the month", () => {
    expect(headline(base)).toBe("The bank statement for October 2026 is missing");
    expect(headline({ ...base, every: 12, title: "Home insurance" })).toBe("The home insurance for 2026 is missing");
  });
  it("says more or less, never a minus sign", () => {
    const f: Finding = { ...base, what: "differs", kind: "Invoice", was: gbp(25404), now: gbp(26404) };
    expect(headline(f)).toBe("£10.00 more left the account than the invoice says");
    expect(headline({ ...f, now: gbp(24404) })).toBe("£10.00 less left the account than the invoice says");
  });
  it("tells a renewal from an end", () => {
    const f: Finding = { ...base, what: "notice", date: "2027-01-21", ends: "2027-02-20" };
    expect(headline(f)).toContain("21 Jan 2027");
    expect(reason({ ...f, renews: true })).toContain("goes on by itself after 20 Feb 2027");
    expect(reason(f)).toContain("runs until 20 Feb 2027");
  });
  it("calms down bank lines but leaves names alone", () => {
    expect(about({ ...base, sender: "QUILLFEATHER GYM" })).toBe("Quillfeather Gym");
    expect(about({ ...base, sender: "EON Energie" })).toBe("EON Energie");
  });
  it("counts months across a new year", () => {
    expect(months("2025-11-30", "2026-02-01")).toBe(3);
  });
});
