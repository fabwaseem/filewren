// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import type { Detail, Guess, Slip } from "@/lib/ipc";

export const REMINDERS: Record<string, string> = {
  payment: "Payment due",
  renewal: "Renewal",
  expiry: "Runs out",
  warranty: "Warranty ends",
  reply: "Reply by",
  service: "Service due",
};
export const reminderName = (k: string) => REMINDERS[k] ?? k.charAt(0).toUpperCase() + k.slice(1);
/** Days of notice that usually make sense. */
export const usualLead = (kind: string) => ({ payment: 3, renewal: 30, expiry: 30, warranty: 30, reply: 3, service: 14 })[kind] ?? 7;

export type Field = "date" | "sender" | "kind" | "title" | "amount" | "drawer" | "tags";

/** The slip as Filewren would fill it in, or as it was filed. */
export function slipOf(d: Detail): Slip {
  const r = d.row;
  const open = d.reminders.filter((x) => x.done === null);
  return {
    date: r.date,
    sender: r.sender,
    kind: r.kind,
    title: r.title,
    amount: r.amount === null ? null : { minor: r.amount, currency: r.currency ?? "" },
    drawer: r.drawer,
    tags: r.tags,
    notes: d.notes,
    reminders:
      r.state === "inbox" && !open.length
        ? d.facts.reminders
            .filter((g) => g.guess.sure >= 0.5)
            .map((g) => ({ kind: g.kind, date: g.guess.value, lead: usualLead(g.kind), note: "" }))
        : open.map((x) => ({ kind: x.kind, date: x.date, lead: x.lead, note: x.note })),
  };
}

/** The guess behind a value, as long as nobody has checked or changed it. */
export function guessFor(d: Detail, s: Slip, f: Field): Guess<unknown> | null {
  if (f === "tags" || d.facts.checked.includes(f)) return null;
  const g = d.facts[f] as Guess<unknown> | null;
  if (!g) return null;
  const v = s[f];
  const same = f === "amount" ? JSON.stringify(v) === JSON.stringify(g.value) : v === g.value;
  return same ? g : null;
}

export const same = (a: Slip, b: Slip) =>
  JSON.stringify({ ...a, tags: [...a.tags].sort() }) === JSON.stringify({ ...b, tags: [...b.tags].sort() });
