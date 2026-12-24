// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { keepPreviousData, QueryClient, useQuery } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { count } from "@/lib/format";
import { type Added, ipc, type Overview, type Sort } from "@/lib/ipc";
import { app, attempt } from "./store";

export const client = new QueryClient({
  defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY, retry: false, refetchOnWindowFocus: false } },
});

export const useOverview = () => useQuery({ queryKey: ["overview"], queryFn: ipc.overview });
export const useDrawers = () => useQuery({ queryKey: ["docs", "drawers"], queryFn: ipc.drawers });
export const useCounts = () => useQuery({ queryKey: ["docs", "counts"], queryFn: ipc.counts });
export const useKnown = (what: "sender" | "kind" | "tag") =>
  useQuery({ queryKey: ["docs", "known", what], queryFn: () => ipc.known({ what }) });
export const useSearches = () => useQuery({ queryKey: ["searches"], queryFn: ipc.searches });
export const useDetail = (id: number | null) =>
  useQuery({
    queryKey: ["docs", "detail", id],
    queryFn: () => ipc.detail({ id: id ?? 0 }),
    enabled: id !== null,
    placeholderData: (old) => (old?.row.id === id ? old : undefined),
  });
export const useFound = (text: string, state: string | null, sort: Sort, on = true) =>
  useQuery({
    queryKey: ["docs", "found", text, state, sort],
    queryFn: () => ipc.search({ text, state, sort }),
    enabled: on,
    placeholderData: keepPreviousData,
  });
export const useBundles = () => useQuery({ queryKey: ["docs", "bundles"], queryFn: ipc.bundles });
export const useLookout = () => useQuery({ queryKey: ["docs", "lookout"], queryFn: ipc.lookout, placeholderData: keepPreviousData });
export const useRules = () => useQuery({ queryKey: ["docs", "rules"], queryFn: ipc.rules });
export const useReminders = (done: boolean) => useQuery({ queryKey: ["docs", "reminders", done], queryFn: () => ipc.reminders({ done }) });

/** Everything that depends on the archive. Changes arrive in bursts, so they are gathered. */
let timer: ReturnType<typeof setTimeout> | undefined;
export function refresh() {
  clearTimeout(timer);
  timer = setTimeout(() => {
    void client.invalidateQueries({ queryKey: ["docs"] });
    void client.invalidateQueries({ queryKey: ["overview"] });
  }, 40);
}

/** Papers have the same numbers in every archive, so whatever is known about the old one has to go. */
export function arrived(v: Overview) {
  client.removeQueries({ predicate: (q) => q.queryKey[0] !== "overview" });
  app().go({ at: "inbox" });
  app().set({ drafts: {}, evidence: null, reading: null, panel: null, notices: [] });
  client.setQueryData(["overview"], v);
}

/** Every change from an open archive to another one goes through here. */
export async function switchArchive(open: () => Promise<Overview>) {
  app().set({ switching: true });
  // The old papers leave the screen before the engine lets go of them.
  await new Promise((r) => setTimeout(r));
  const v = await attempt(open());
  if (v) arrived(v);
  app().set({ switching: false });
}

export function reportAdded(v: Added[]) {
  const n = (r: Added["result"]) => v.filter((x) => x.result === r).length;
  const [fresh, same, no] = [n("new"), n("duplicate"), n("skipped")];
  if (!v.length) return;
  const text = [
    fresh && `${count(fresh, "document")} added.`,
    same && `${count(same, "file")} already here.`,
    no && `${count(no, "file")} not added.`,
  ]
    .filter(Boolean)
    .join(" ");
  app().say(text, {
    bad: no > 0 && !fresh,
    action: same || no ? { label: "Show", run: () => app().set({ panel: { is: "added", results: v } }) } : undefined,
  });
}

export function listenAll(): () => void {
  const off = [
    listen("changed", refresh),
    listen<{ id: number; page: number; pages: number }>("reading", (e) => {
      app().set({ reading: e.payload });
    }),
    listen<{ what: string; done: number; total: number; name: string }>("progress", (e) => app().set({ job: e.payload })),
    listen<{ ids: number[] }>("trusted", (e) => {
      const n = e.payload.ids.length;
      app().say(`${count(n, "paper")} filed ${n === 1 ? "itself" : "themselves"}.`, {
        action: { label: "Show", run: () => app().search("is:self") },
      });
    }),
    listen<{ added: number; results: Added[] }>("watched", (e) => reportAdded(e.payload.results)),
  ];
  return () => {
    for (const o of off) void o.then((f) => f());
  };
}
