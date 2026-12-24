// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { count, day, money, monthName } from "@/lib/format";
import type { Finding, Money, Series } from "@/lib/ipc";

const cash = (m: Money | null) => (m ? money(m.minor, m.currency) : "");
const thing = (f: Pick<Finding, "title" | "kind">) => f.title ?? f.kind ?? "Paper";
const lower = (s: string) => s.charAt(0).toLowerCase() + s.slice(1);
/** Bank lines shout. */
const calm = (s: string) => (s === s.toUpperCase() ? s.toLowerCase().replace(/(^|\s)\p{L}/gu, (c) => c.toUpperCase()) : s);

export const often = (every: number) =>
  ({ 1: "every month", 2: "every two months", 3: "every three months", 6: "twice a year" })[every] ?? "once a year";

/** For yearly papers the year is enough; for all others the month matters. */
const period = (f: Finding) => (f.every === 12 ? `for ${f.date.slice(0, 4)}` : `for ${monthName(f.date)}`);

export function headline(f: Finding): string {
  switch (f.what) {
    case "missing":
      return `The ${lower(thing(f))} ${period(f)} is missing`;
    case "late":
      return `The ${lower(thing(f))} due in ${monthName(f.date)} has not come`;
    case "rise":
      return `${thing(f)} costs ${cash(f.stake)} a year more`;
    case "notice":
      return `Last day to give notice: ${day(f.date)}`;
    case "twice":
      return f.docs.length > 1 ? `The same ${lower(thing(f))} twice` : "Paid twice?";
    case "differs": {
      const by = (f.now?.minor ?? 0) - (f.was?.minor ?? 0);
      return `${money(Math.abs(by), f.now?.currency)} ${by > 0 ? "more" : "less"} left the account than the ${lower(thing(f))} says`;
    }
    case "nopaper":
      return `${count(f.count, "payment")} without a paper`;
    case "unpaid":
      return `No payment found for this ${lower(thing(f))}`;
  }
}

export const about = (f: Finding) => calm(f.sender);

/** Why it says so, in full sentences. Every number in it can be checked in the papers shown below. */
export function reason(f: Finding): string {
  switch (f.what) {
    case "missing":
      return `One comes ${often(f.every ?? 1)}. Filewren has the one before and the one after, but nothing in between.`;
    case "late":
      return `One comes ${often(f.every ?? 1)}, so this one was due around ${day(f.date)}. It may still be lying around at home, or it now only comes online.`;
    case "rise":
      return `${cash(f.was)} became ${cash(f.now)}${f.sameSeason ? ", compared with the same time a year earlier" : ""}.`;
    case "notice":
      return f.renews
        ? `Without notice it goes on by itself after ${day(f.ends)}.`
        : `It runs until ${day(f.ends)}. Notice has to arrive before that.`;
    case "twice":
      return f.docs.length > 1
        ? `Two papers with the same amount${f.reference ? ` and the number ${f.reference}` : ""}. Make sure it is paid only once.`
        : `${cash(f.now)} went to the same payee twice within three weeks. That can be right, or it can be a mistake.`;
    case "differs":
      return `The bank took ${cash(f.now)} on ${day(f.date)}. The paper says ${cash(f.was)}.`;
    case "nopaper":
      return `${cash(f.now)} left the account with no bill, receipt or contract to show for it. Whoever does the tax return will ask.`;
    case "unpaid":
      return `${cash(f.now)}, and none of the statements from the two months after it shows this amount.`;
  }
}

/** The money in the right-hand column of the list. */
export const stake = (f: Finding) => cash(f.what === "nopaper" ? f.now : f.stake);

export const seriesName = (s: Pick<Series, "title" | "kind">) => s.title ?? s.kind;

/** Months from `a` to `b`, both as YYYY-MM-DD. */
export function months(a: string, b: string): number {
  const n = (s: string) => Number(s.slice(0, 4)) * 12 + Number(s.slice(5, 7)) - 1;
  return n(b) - n(a);
}
