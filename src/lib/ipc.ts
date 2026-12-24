// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { invoke } from "@tauri-apps/api/core";
import { WINDOWS } from "./system";

/** Typed by hand to match src-tauri/src/commands (see README on tauri-specta). */
export interface AppError {
  code: string;
  message: string;
  hint: string;
}
export const asError = (e: unknown): AppError =>
  e && typeof e === "object" && "message" in e && "hint" in e
    ? (e as AppError)
    : { code: "internal", message: "Something went wrong inside Filewren.", hint: String(e) };

export interface Language {
  code: string;
  name: string;
  builtIn: boolean;
}
export interface Overview {
  version: string;
  prefs: { theme: "" | "light" | "dark"; notify: boolean; background: boolean; ownArchive: string | null };
  archive: { root: string; sample: boolean; settings: Record<string, string> } | null;
  suggestion: string;
  held: number;
  languages: Language[];
  kinds: string[];
  countries: [string, string][];
  data: string;
  paused: boolean;
  hidden: boolean;
  letterLanguages: [string, string][];
}
export interface Drawer {
  id: number;
  name: string;
  folder: string;
  count: number;
  locked: boolean;
  open: boolean;
}
export interface Money {
  minor: number;
  currency: string;
}
export interface Guess<T> {
  value: T;
  sure: number;
  why: string;
  quote: string | null;
  page: number | null;
  at: [number, number, number, number] | null;
  rule: number | null;
}
export interface Facts {
  date: Guess<string> | null;
  sender: Guess<string> | null;
  kind: Guess<string> | null;
  amount: Guess<Money> | null;
  title: Guess<string> | null;
  drawer: Guess<number> | null;
  tags: Guess<string>[];
  reminders: { kind: string; guess: Guess<string> }[];
  checked: string[];
}
export interface ReminderIn {
  kind: string;
  date: string;
  lead: number;
  note: string;
}
export interface Slip {
  date: string | null;
  sender: string | null;
  kind: string | null;
  title: string | null;
  amount: Money | null;
  drawer: number | null;
  tags: string[];
  notes: string;
  reminders: ReminderIn[];
}
export interface DocRow {
  id: number;
  state: "inbox" | "filed" | "discarded";
  name: string;
  ext: string;
  sourceName: string;
  sourceKind: string;
  date: string | null;
  sender: string | null;
  kind: string | null;
  title: string | null;
  amount: number | null;
  currency: string | null;
  drawer: number | null;
  tags: string[];
  pages: number;
  firstPage: number;
  reading: "waiting" | "reading" | "done" | "failed" | "password";
  added: number;
  filed: number | null;
  locked: boolean;
  checked: boolean;
  byItself: boolean;
  sure: number;
  rev: number;
  snippet: { parts: [string, boolean][] } | null;
  hit: number | null;
}
export interface PageInfo {
  n: number;
  rotation: number;
  skew: number;
  blank: boolean;
  hidden: boolean;
  scanned: boolean;
  conf: number | null;
  words: number;
}
export interface Reminder {
  id: number;
  doc: number;
  kind: string;
  date: string;
  lead: number;
  note: string;
  done: number | null;
  sender: string | null;
  docKind: string | null;
  name: string;
  amount: number | null;
  currency: string | null;
  state: string;
}
export interface Detail {
  row: DocRow;
  facts: Facts;
  notes: string;
  path: string;
  sourcePath: string | null;
  sha256: string;
  bytes: number;
  readError: string | null;
  languages: string | null;
  pageList: PageInfo[];
  reminders: Reminder[];
  keep: { id: number; what: "email" | "stack"; name: string; path: string } | null;
  events: [number, string][];
  retention: { text: string; until: string | null; source: string; url: string; checked: string } | null;
  bundles: [number, string][];
  twins: [number, string][];
}
export interface Found {
  ids: number[];
  sums: [string, number, number][];
  unknown: string[];
  closed: string[];
}
export type Added =
  | { result: "new"; id: number; name: string }
  | { result: "duplicate"; id: number; name: string; of: string; where: string }
  | { result: "skipped"; name: string; why: string };
export interface Watched {
  id: number;
  path: string;
  after: "leave" | "move";
  enabled: boolean;
  error: string | null;
}
export interface Rule {
  id: number;
  field: "text" | "sender";
  phrase: string;
  target: "sender" | "kind" | "drawer" | "tag" | "auto";
  value: string;
  origin: "learned" | "yours";
  hits: number;
  misses: number;
  enabled: boolean;
  sure: number;
  sentence: string;
}
export interface Bundle {
  id: number;
  name: string;
  purpose: string;
  query: string;
  note: string;
  docs: number[];
  sums: [string, number][];
}
export interface Report {
  checked: number;
  good: number;
  foundAgain: string[];
  missing: { id: number; path: string }[];
  altered: { id: number; path: string }[];
  strays: string[];
}
export interface Finding {
  key: string;
  what: "missing" | "late" | "rise" | "notice" | "twice" | "differs" | "nopaper" | "unpaid";
  sender: string;
  kind: string | null;
  title: string | null;
  reference: string | null;
  date: string;
  ends: string | null;
  docs: number[];
  was: Money | null;
  now: Money | null;
  stake: Money | null;
  every: number | null;
  count: number;
  sameSeason: boolean;
  renews: boolean;
  quote: string | null;
  sure: number;
  unchecked: boolean;
  state: "open" | "done" | "later";
  until: string | null;
}
export interface Series {
  key: string;
  sender: string;
  kind: string;
  title: string | null;
  reference: string | null;
  off: boolean;
  every: number;
  slots: { date: string; docs: number[]; amount: number | null }[];
  next: string;
  late: boolean;
  ended: boolean;
  year: number | null;
  yearBefore: number | null;
  currency: string;
  sure: number;
}
export interface Account {
  doc: number;
  sender: string;
  reference: string | null;
  date: string;
  from: string;
  to: string;
  currency: string;
  /** Zero when the payments add up to the closing balance; null when that could not be checked. */
  off: number | null;
  payments: number;
  covered: number;
  bare: number;
}
export interface BankLine {
  key: string;
  date: string;
  text: string;
  out: boolean;
  minor: number;
  balance: number | null;
  match: { is: "paper" | "perhaps" | "differs" | "none" };
  said: "paper" | "needless" | null;
  paper: {
    id: number;
    sender: string | null;
    kind: string | null;
    title: string | null;
    date: string | null;
    amount: number | null;
  } | null;
}
export interface Look {
  day: string;
  findings: Finding[];
  series: Series[];
  accounts: Account[];
  closed: string[];
  lookedAt: number;
}
export interface LetterFill {
  about: "ask" | "cancel" | "query";
  language: string;
  from: string;
  to: string;
  reference: string | null;
  what: string;
  date: string;
  charged: string | null;
  expected: string | null;
}
export interface ScanSettings {
  scanner: string;
  from: "glass" | "feeder" | "both";
  dpi: number;
  colour: boolean;
}
export type Sort = "best" | "date" | "oldest" | "added" | "sender" | "amount" | "arrival";
export interface Word {
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
  line: number;
}

const call =
  <A extends object, R>(name: string) =>
  (a: A) =>
    invoke<R>(name, a as Record<string, unknown>);
const bare =
  <R>(name: string) =>
  () =>
    invoke<R>(name);

export const ipc = {
  overview: bare<Overview>("app_overview"),
  setTheme: call<{ theme: string }, void>("theme_set"),
  setNotify: call<{ on: boolean }, void>("notify_set"),
  setBackground: call<{ on: boolean }, void>("background_set"),
  setSetting: call<{ key: string; value: string }, void>("setting_set"),
  openArchive: call<{ path: string }, Overview>("archive_open"),
  openSample: call<{ fresh: boolean }, Overview>("sample_open"),
  closeArchive: bare<Overview>("archive_close"),
  counts: bare<[number, number, number, number]>("counts"),
  pause: call<{ on: boolean }, void>("reading_pause"),
  focus: call<{ id: number }, void>("focus_doc"),
  stop: bare<void>("job_stop"),

  drawers: bare<Drawer[]>("drawers"),
  addDrawer: call<{ name: string }, number>("drawer_add"),
  renameDrawer: call<{ id: number; name: string }, void>("drawer_rename"),
  sortDrawers: call<{ ids: number[] }, void>("drawer_sort"),
  removeDrawer: call<{ id: number }, void>("drawer_remove"),
  revealDrawer: call<{ id: number }, void>("drawer_reveal"),
  lockDrawer: call<{ id: number; passphrase: string }, void>("drawer_lock_new"),
  unlockDrawer: call<{ id: number; passphrase: string }, number>("drawer_unlock"),
  relockDrawer: call<{ id: number }, void>("drawer_relock"),
  changePassphrase: call<{ id: number; old: string; new: string }, void>("drawer_passphrase"),
  removeLock: call<{ id: number }, void>("drawer_lock_remove"),

  addFiles: call<{ paths: string[]; languages: string | null }, Added[]>("add_files"),
  scanners: bare<{ id: string; name: string }[]>("scanners"),
  scan: call<{ settings: ScanSettings }, Added[]>("scan"),
  saveSeparators: call<{ path: string; count: number }, void>("separators_save"),
  watched: bare<Watched[]>("watched"),
  watchCount: call<{ path: string }, number>("watch_count"),
  watchAdd: call<{ path: string; after: string; existing: boolean }, number>("watch_add"),
  watchSet: call<{ id: number; enabled: boolean; after: string }, void>("watch_set"),
  watchRemove: call<{ id: number }, void>("watch_remove"),

  search: call<{ text: string; state: string | null; sort: Sort }, Found>("search"),
  rows: call<{ ids: number[]; text: string }, DocRow[]>("rows"),
  detail: call<{ id: number }, Detail>("detail"),
  marks: call<{ id: number; page: number; text: string }, [number, number, number, number][]>("marks"),
  words: call<{ id: number; page: number }, Word[]>("page_words"),
  known: call<{ what: "sender" | "kind" | "tag" | "year" }, [string, number][]>("known"),
  searches: bare<[number, string, string][]>("searches"),
  saveSearch: call<{ name: string; query: string }, number>("search_save"),
  deleteSearch: call<{ id: number }, void>("search_delete"),

  file: call<{ id: number; slip: Slip }, { learned: { id: number; text: string }[]; offer: string | null; path: string }>("file_doc"),
  fileUnchecked: call<{ ids: number[] }, number>("file_unchecked"),
  move: call<{ ids: number[]; drawer: number }, void>("move_docs"),
  tag: call<{ ids: number[]; tag: string; on: boolean }, void>("tag_docs"),
  discard: call<{ ids: number[] }, void>("discard"),
  restore: call<{ ids: number[] }, void>("restore"),
  purge: call<{ ids: number[] }, number>("purge"),
  undo: bare<[string, number[]] | null>("undo"),
  undoLabel: bare<string | null>("undo_label"),

  turnPage: call<{ id: number; page: number; by: number }, void>("page_turn"),
  levelPage: call<{ id: number; page: number; skew: number }, void>("page_level"),
  showPage: call<{ id: number; page: number; show: boolean }, void>("page_show"),
  readAgain: call<{ id: number; languages: string | null }, void>("read_again"),
  setPassword: call<{ id: number; password: string }, void>("password_set"),
  split: call<{ id: number; groups: number[][] }, number[]>("split"),
  unsplit: call<{ keep: number }, number>("unsplit"),

  open: call<{ id: number }, void>("open_doc"),
  reveal: call<{ id: number }, void>("reveal_doc"),
  revealKeep: call<{ path: string }, void>("reveal_keep"),
  revealArchive: bare<void>("reveal_archive"),
  link: call<{ url: string }, void>("link_open"),
  licence: call<{ which: "own" | "others" }, void>("licence_open"),
  saveCopy: call<{ id: number; path: string; searchable: boolean }, void>("save_copy"),
  saveCopies: call<{ ids: number[]; dir: string; searchable: boolean }, number>("save_copies"),
  saveList: call<{ ids: number[]; path: string }, void>("list_save"),

  reminders: call<{ done: boolean }, Reminder[]>("reminders"),
  reminderDone: call<{ id: number; doc: number; done: boolean }, void>("reminder_done"),
  reminderMove: call<{ id: number; doc: number; date: string }, void>("reminder_move"),
  saveCalendar: call<{ ids: number[]; path: string }, number>("calendar_save"),

  lookout: bare<Look>("lookout"),
  mind: call<{ key: string; what: string; until: string | null }, void>("finding_mind"),
  bankLines: call<{ doc: number }, BankLine[]>("bank_lines"),
  bankMark: call<{ doc: number; key: string; what: string; paper: number | null; every: boolean }, void>("bank_mark"),
  draftLetter: call<{ fill: LetterFill }, { subject: string; text: string }>("letter_draft"),
  saveLetter: call<{ text: string; path: string }, void>("letter_save"),
  trust: call<{ sender: string; yes: boolean }, void>("trust_sender"),

  rules: bare<Rule[]>("rules"),
  saveRule: call<{ id: number | null; field: string; phrase: string; target: string; value: string }, number>("rule_save"),
  switchRule: call<{ id: number; on: boolean }, void>("rule_switch"),
  deleteRule: call<{ id: number }, void>("rule_delete"),

  bundles: bare<Bundle[]>("bundles"),
  saveBundle: call<{ id: number | null; name: string; purpose: string; query: string; note: string }, number>("bundle_save"),
  deleteBundle: call<{ id: number }, void>("bundle_delete"),
  setBundle: call<{ id: number; docs: number[] }, void>("bundle_set"),
  writeBundle: call<{ id: number; path: string; zip: boolean }, void>("bundle_write"),

  verify: bare<Report>("verify"),
  adopt: call<{ paths: string[] }, number>("adopt"),
  exportAll: call<{ dir: string }, number>("export_all"),
};

/** Windows serves a program's own addresses in another form than macOS and Linux. */
const PAGES = WINDOWS ? "http://page.localhost" : "page://localhost";

/** Address of a page picture. `rev` changes whenever the page looks different. */
export const pageUrl = (id: number, n: number, width: number, rev: number, original = false) =>
  `${PAGES}/${id}/${n}/${Math.round(width)}/${rev}${original ? "/original" : ""}`;
