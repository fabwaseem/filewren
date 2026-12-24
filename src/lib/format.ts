// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import type { DocRow } from "./ipc";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const parts = (iso: string) => {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  return m ? { y: Number(m[1]), m: Number(m[2]), d: Number(m[3]) } : null;
};

/** 14 Dec 2026. Written out, so nobody mixes up day and month. */
export function day(iso: string | null | undefined): string {
  const p = iso ? parts(iso) : null;
  return p ? `${p.d} ${MONTHS[p.m - 1]} ${p.y}` : "";
}

export function monthName(iso: string): string {
  const p = parts(iso);
  return p ? new Intl.DateTimeFormat("en-GB", { month: "long", year: "numeric", timeZone: "UTC" }).format(Date.UTC(p.y, p.m - 1, 1)) : "";
}

export function isoOf(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

const valid = (y: number, m: number, d: number) => {
  const t = new Date(Date.UTC(y, m - 1, d));
  return y >= 1900 && y <= 2200 && t.getUTCMonth() === m - 1 && t.getUTCDate() === d;
};

/**
 * What people type for a date: 14.12.26, 14 dec 2026, 2026-12-14, 1412, today. `monthFirst` decides
 * only when both orders are possible.
 */
export function readDate(text: string, monthFirst = false, now = new Date()): string | null {
  const s = text.trim().toLowerCase();
  if (!s) return null;
  if (s === "today" || s === "t") return isoOf(now);
  if (s === "yesterday") return isoOf(new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1));
  const year = (v: string | undefined) => (v === undefined ? now.getFullYear() : v.length <= 2 ? 2000 + Number(v) : Number(v));
  const make = (y: number, m: number, d: number) =>
    valid(y, m, d) ? `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}` : null;
  let m = /^(\d{4})[-./ ](\d{1,2})[-./ ](\d{1,2})$/.exec(s);
  if (m) return make(Number(m[1]), Number(m[2]), Number(m[3]));
  m = /^(\d{1,2})[-./ ](\d{1,2})(?:[-./ ](\d{2}|\d{4}))?\.?$/.exec(s) ?? /^(\d{2})(\d{2})(\d{4}|\d{2})?$/.exec(s);
  if (m) {
    const [a, b] = [Number(m[1]), Number(m[2])];
    return monthFirst ? (make(year(m[3]), a, b) ?? make(year(m[3]), b, a)) : (make(year(m[3]), b, a) ?? make(year(m[3]), a, b));
  }
  m = /^(\d{1,2})\.?\s*([a-zäéû]{3,})\.?,?\s*(\d{2}|\d{4})?$/.exec(s);
  const w = m ? null : /^([a-z]{3,})\.?\s*(\d{1,2}),?\s*(\d{2}|\d{4})?$/.exec(s);
  const [name, d, y] = m ? [m[2], m[1], m[3]] : w ? [w[1], w[2], w[3]] : [];
  if (!name) return null;
  const i = MONTHS.findIndex((x) => name.startsWith(x.toLowerCase()));
  return i < 0 ? null : make(year(y), i + 1, Number(d));
}

/** 84.20, 1.234,50, £12: hundredths, or null if it is not an amount. */
export function readAmount(text: string): number | null {
  const s = text.replace(/[^\d.,-]/g, "");
  if (!/\d/.test(s)) return null;
  const last = Math.max(s.lastIndexOf("."), s.lastIndexOf(","));
  const tail = s.length - last - 1;
  const cents = last >= 0 && tail <= 2;
  const whole = (cents ? s.slice(0, last) : s).replace(/[^\d]/g, "") || "0";
  const frac = cents ? s.slice(last + 1).padEnd(2, "0") : "00";
  const v = Number(whole) * 100 + Number(frac);
  return Number.isSafeInteger(v) ? (s.startsWith("-") ? -v : v) : null;
}

const SIGNS: Record<string, string> = { GBP: "£", EUR: "€", USD: "$", CAD: "CA$", AUD: "A$", PLN: "zł", CHF: "CHF" };
export const CURRENCIES = Object.keys(SIGNS);

export function money(minor: number, currency: string | null | undefined): string {
  const n = (Math.abs(minor) / 100).toLocaleString("en-GB", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  const c = currency ?? "";
  const s = SIGNS[c] ?? c;
  return `${minor < 0 ? "-" : ""}${s.length > 1 || c === "PLN" ? `${n} ${s}`.trim() : s + n}`;
}
export const plainAmount = (minor: number) => (minor / 100).toFixed(2);

export const size = (b: number) => (b < 1000 ? `${b} bytes` : b < 1e6 ? `${Math.round(b / 1000)} KB` : `${(b / 1e6).toFixed(1)} MB`);
export const count = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString("en-GB")} ${n === 1 ? one : many}`;

export function daysUntil(iso: string, now = new Date()): number {
  const p = parts(iso);
  return p ? Math.round((Date.UTC(p.y, p.m - 1, p.d) - Date.UTC(now.getFullYear(), now.getMonth(), now.getDate())) / 864e5) : 0;
}
export function inDays(iso: string, now = new Date()): string {
  const n = daysUntil(iso, now);
  if (n === 0) return "today";
  if (n === 1) return "tomorrow";
  if (n === -1) return "yesterday";
  const a = Math.abs(n);
  const t = a < 60 ? `${a} days` : a < 730 ? `${Math.round(a / 30.4)} months` : `${Math.round(a / 365)} years`;
  return n < 0 ? `${t} ago` : `in ${t}`;
}

/** Three words, never a percentage: the number is an estimate and should not look exact. */
export const sureWord = (s: number) => (s >= 0.8 ? "likely" : s >= 0.55 ? "unsure" : "a guess");

/** What to call a document in lists. */
export function label(r: Pick<DocRow, "sender" | "kind" | "title" | "sourceName">): { main: string; sub: string } {
  if (!r.sender && !r.kind && !r.title) return { main: r.sourceName, sub: "" };
  return { main: r.sender ?? r.title ?? r.kind ?? r.sourceName, sub: r.sender ? (r.title ?? r.kind ?? "") : r.title ? (r.kind ?? "") : "" };
}

/** A search filter with quotes where they are needed. */
export const filter = (key: string, value: string) => `${key}:${/\s/.test(value) ? `"${value}"` : value}`;

/** Add a filter to a search, or take it out if it is there. */
export function toggleFilter(query: string, f: string): string {
  const has = query.includes(f);
  return (has ? query.replace(f, "") : `${query} ${f}`).replace(/\s+/g, " ").trim();
}

/** Pages split into groups at the given first pages. */
export function groups(count: number, cuts: number[]): number[][] {
  const starts = [0, ...cuts.filter((c) => c > 0 && c < count).sort((a, b) => a - b)];
  return starts.map((s, i) => Array.from({ length: (starts[i + 1] ?? count) - s }, (_, k) => s + k)).filter((g) => g.length > 0);
}
