// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { create } from "zustand";
import type { Added, AppError, BankLine, Finding, LetterFill, Slip, Sort } from "@/lib/ipc";
import { asError } from "@/lib/ipc";

export type View =
  | { at: "inbox" }
  | { at: "drawer"; id: number }
  | { at: "all" }
  | { at: "aside" }
  | { at: "reminders" }
  | { at: "bundles"; id?: number }
  | { at: "rules" }
  | { at: "lookout"; part?: "noticed" | "regular" | "bank"; doc?: number; finding?: string }
  | { at: "settings"; part?: string };

export type Panel =
  | { is: "palette" }
  | { is: "keys" }
  | { is: "scan" }
  | { is: "watch" }
  | { is: "separators" }
  | { is: "added"; results: Added[] }
  | { is: "unlock"; id: number }
  | { is: "lock"; id: number }
  | { is: "drawer"; id: number | null }
  | { is: "split"; id: number }
  | { is: "bundle"; ids: number[] }
  | { is: "tag"; ids: number[] }
  | { is: "move"; ids: number[] }
  | { is: "purge"; ids: number[] }
  | { is: "letter"; fill: Omit<LetterFill, "from" | "language">; finding: Finding }
  | { is: "paper"; doc: number; line: BankLine };

export interface Notice {
  key: number;
  text: string;
  hint?: string;
  bad?: boolean;
  /** Waits for an answer instead of fading away. */
  stay?: boolean;
  action?: { label: string; run: () => void };
}
/** Where a guess was read, so the page can show it. */
export interface Evidence {
  doc: number;
  page: number;
  at: [number, number, number, number];
}

interface State {
  view: View;
  query: string;
  sort: Sort;
  /** The document on the blotter. */
  current: number | null;
  picked: number[];
  panel: Panel | null;
  notices: Notice[];
  job: { what: string; done: number; total: number; name: string } | null;
  reading: { id: number; page: number; pages: number } | null;
  drafts: Record<number, Slip>;
  evidence: Evidence | null;
  drag: { ids: number[]; x: number; y: number; over: number | null } | null;
  dropping: boolean;
  taking: number | null;
  /** Another archive is being opened. Nothing of the old one may stay on screen. */
  switching: boolean;
  go: (view: View) => void;
  search: (q: string) => void;
  set: (p: Partial<State>) => void;
  draft: (id: number, s: Slip | null) => void;
  say: (text: string, more?: Partial<Notice>) => void;
  dismiss: (key: number) => void;
}

let next = 1;

export const useApp = create<State>()((set, get) => ({
  view: { at: "inbox" },
  query: "",
  sort: "arrival",
  current: null,
  picked: [],
  panel: null,
  notices: [],
  job: null,
  reading: null,
  drafts: {},
  evidence: null,
  drag: null,
  dropping: false,
  taking: null,
  switching: false,
  go: (view) =>
    set({
      view,
      query: "",
      current: null,
      picked: [],
      evidence: null,
      sort: view.at === "inbox" ? "arrival" : view.at === "aside" ? "added" : "date",
    }),
  search: (query) =>
    set((s) => ({
      query,
      current: null,
      picked: [],
      evidence: null,
      // Searching looks everywhere, unless a drawer is open.
      view: query && !["drawer", "all"].includes(s.view.at) ? { at: "all" } : s.view,
      sort: query && !s.query ? "best" : !query && s.sort === "best" ? (s.view.at === "inbox" ? "arrival" : "date") : s.sort,
    })),
  set: (p) => set(p),
  draft: (id, d) =>
    set((s) => {
      const drafts = { ...s.drafts };
      if (d) drafts[id] = d;
      else delete drafts[id];
      return { drafts };
    }),
  say: (text, more) => {
    const n: Notice = { key: next++, text, ...more };
    set((s) => ({ notices: [...s.notices.filter((o) => o.text !== text), n].slice(-3) }));
    if (!n.stay) setTimeout(() => get().dismiss(n.key), n.bad ? 20_000 : n.action ? 11_000 : 6_000);
  },
  dismiss: (key) => set((s) => ({ notices: s.notices.filter((n) => n.key !== key) })),
}));

export const app = () => useApp.getState();

/** Show what went wrong and return nothing. */
export async function attempt<T>(p: Promise<T>): Promise<T | undefined> {
  try {
    return await p;
  } catch (e) {
    const x: AppError = asError(e);
    if (x.code !== "cancelled") {
      app().say(x.message, {
        hint: x.hint,
        bad: true,
      });
    }
    return undefined;
  }
}
