// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { count } from "@/lib/format";
import { type Added, ipc, type Slip } from "@/lib/ipc";
import { open, save } from "@/lib/pick";
import { client, refresh, reportAdded } from "./queries";
import { app, attempt } from "./store";

const DOCS = { name: "Papers", extensions: ["pdf", "jpg", "jpeg", "png", "tif", "tiff", "webp", "bmp", "gif", "eml", "msg"] };

/** Run something that reports progress, then clear the strip. */
export async function job<T>(p: Promise<T>): Promise<T | undefined> {
  const r = await attempt(p);
  app().set({ job: null });
  return r;
}

export async function addPaths(paths: string[]): Promise<Added[] | undefined> {
  if (!paths.length) return;
  app().set({ job: { what: "add", done: 0, total: paths.length, name: "" } });
  const v = await job(ipc.addFiles({ paths, languages: null }));
  if (v) {
    reportAdded(v);
    if (v.some((x) => x.result === "new") && app().view.at !== "inbox") app().go({ at: "inbox" });
  }
  refresh();
  return v;
}
export async function pickFiles() {
  const p = await open({ multiple: true, filters: [DOCS], title: "Add papers" });
  if (p) await addPaths(Array.isArray(p) ? p : [p]);
}
export async function pickFolder() {
  const p = await open({ directory: true, title: "Add everything in a folder" });
  if (typeof p === "string") await addPaths([p]);
}

export async function undo() {
  const r = await attempt(ipc.undo());
  if (r) {
    for (const id of r[1]) app().draft(id, null);
    app().say(`Undone: ${r[0].charAt(0).toLowerCase()}${r[0].slice(1)}.`);
  } else if (r === null) app().say("There is nothing to undo.");
  refresh();
}
const undoable = { label: "Undo", run: () => void undo() };

export async function setAside(ids: number[]) {
  if (ids.length && (await attempt(ipc.discard({ ids }).then(() => true)))) {
    app().say(
      ids.length === 1
        ? "Set aside. The file is in the Discarded folder."
        : `${count(ids.length, "document")} set aside in the Discarded folder.`,
      { action: undoable },
    );
  }
  refresh();
}
export async function bringBack(ids: number[]) {
  if (await attempt(ipc.restore({ ids }).then(() => true)))
    app().say(`${count(ids.length, "document")} brought back.`, { action: undoable });
  refresh();
}
export async function moveTo(ids: number[], drawer: number, name: string) {
  const ok = await attempt(ipc.move({ ids, drawer }).then(() => true));
  if (ok) {
    take(drawer);
    app().say(`${count(ids.length, "document")} moved to ${name}.`, { action: undoable });
  }
  refresh();
}
export async function fileAll(ids: number[]) {
  const n = await attempt(ipc.fileUnchecked({ ids }));
  if (n !== undefined) {
    const left = ids.length - n;
    app().say(`${count(n, "document")} filed as suggested.${left ? ` ${count(left, "document")} had no drawer and stayed.` : ""}`, {
      action: undoable,
    });
  }
  refresh();
}

/** The drawer slides out for a moment. */
export function take(drawer: number) {
  app().set({ taking: drawer });
  setTimeout(() => app().taking === drawer && app().set({ taking: null }), 420);
}

/** The slip shrinks into its drawer. Purely decoration: the next letter is already there. */
function fly(drawer: number) {
  take(drawer);
  const from = document.querySelector("[data-slip]")?.getBoundingClientRect();
  const to = document.querySelector(`[data-drawer="${drawer}"]`)?.getBoundingClientRect();
  if (!from || !to || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const g = document.createElement("div");
  g.className = "slip";
  g.setAttribute("aria-hidden", "true");
  const w = Math.min(from.width, 300);
  Object.assign(g.style, {
    position: "fixed",
    left: `${from.left}px`,
    top: `${from.top}px`,
    width: `${w}px`,
    height: "150px",
    zIndex: "60",
    pointerEvents: "none",
    transformOrigin: "0 0",
  });
  document.body.append(g);
  const dx = to.left + to.width / 2 - 30 - from.left;
  const dy = to.top + 14 - from.top;
  g.animate(
    [
      { transform: "none", opacity: 1 },
      { transform: `translate(${dx * 0.75}px, ${dy * 0.7 - 30}px) scale(.42)`, opacity: 1, offset: 0.7 },
      { transform: `translate(${dx}px, ${dy}px) scale(.2)`, opacity: 0.3 },
    ],
    { duration: 220, easing: "cubic-bezier(.35,0,.3,1)" },
  ).onfinish = () => g.remove();
}

export async function fileSlip(id: number, slip: Slip, was: "inbox" | "filed" | "discarded"): Promise<boolean> {
  const r = await attempt(ipc.file({ id, slip }));
  if (!r) return false;
  app().draft(id, null);
  if (was === "inbox" && slip.drawer) fly(slip.drawer);
  const first = r.learned[0];
  const text = was === "inbox" ? "Filed." : "Changes saved.";
  if (r.offer) {
    const sender = r.offer;
    // Asked once per sender. The switch is under Rules from then on.
    void ipc.trust({ sender, yes: false });
    app().say(`${text} Papers from ${sender} have been read right every time. Shall they file themselves from now on?`, {
      stay: true,
      action: { label: "Yes, file them", run: () => void trust(sender) },
    });
  } else if (first) {
    app().say(`${text} Learned: ${first.text}${r.learned.length > 1 ? ` And ${count(r.learned.length - 1, "more rule")}.` : ""}`, {
      action: { label: "See rules", run: () => app().go({ at: "rules" }) },
    });
  } else app().say(text, { action: undoable });
  refresh();
  return true;
}

async function trust(sender: string) {
  if (await attempt(ipc.trust({ sender, yes: true }).then(() => true)))
    app().say(`Papers from ${sender} go straight to their drawer when everything on them is clear. One correction ends it.`, {
      action: { label: "See rules", run: () => app().go({ at: "rules" }) },
    });
  refresh();
}

export async function saveCopies(ids: number[], name: string, ext: string, searchable: boolean) {
  const [id] = ids;
  if (ids.length === 1 && id !== undefined) {
    const e = searchable ? "pdf" : ext;
    const path = await save({
      defaultPath: `${name.replace(/\.[^.]+(\.age)?$/, "")}${searchable ? " (searchable)" : ""}.${e}`,
      filters: [{ name: e.toUpperCase(), extensions: [e] }],
    });
    if (path && (await job(ipc.saveCopy({ id, path, searchable }).then(() => true)))) app().say("Copy saved.");
    return;
  }
  const dir = await open({ directory: true, title: "Where should the copies go?" });
  if (typeof dir !== "string") return;
  const n = await job(ipc.saveCopies({ ids, dir, searchable }));
  if (n !== undefined) app().say(`${count(n, "copy", "copies")} saved.`);
}

export async function saveList(ids: number[]) {
  const path = await save({ defaultPath: "Filewren list.csv", filters: [{ name: "Spreadsheet (CSV)", extensions: ["csv"] }] });
  if (path && (await attempt(ipc.saveList({ ids, path }).then(() => true)))) app().say("List saved.");
}

export async function saveSearch(query: string) {
  const name =
    query
      .replace(/\b(from|type|tag|drawer|in|is):/g, "")
      .replace(/"/g, "")
      .trim() || query;
  if ((await attempt(ipc.saveSearch({ name: name.charAt(0).toUpperCase() + name.slice(1), query }))) !== undefined) {
    app().say("Search saved. It is at the lower left.");
    void client.invalidateQueries({ queryKey: ["searches"] });
  }
}
