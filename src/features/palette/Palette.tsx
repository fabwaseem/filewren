// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { Dialog } from "@base-ui/react/dialog";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState } from "react";
import { pickFiles, pickFolder, undo } from "@/app/actions";
import { client, useDrawers, useSearches } from "@/app/queries";
import { app, attempt } from "@/app/store";
import { Icon, type IconName } from "@/components/ui";
import { openDoc } from "@/features/reminders/Reminders";
import { day, label } from "@/lib/format";
import { ipc } from "@/lib/ipc";
import { CAN_SCAN, keyNames } from "@/lib/system";

interface Entry {
  icon: IconName;
  text: string;
  note?: string;
  run: () => void;
}

/** Everything Filewren can do, by typing a few letters of it. */
export function Palette() {
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const drawers = useDrawers().data ?? [];
  const searches = useSearches().data ?? [];
  const last = useQuery({ queryKey: ["docs", "undo"], queryFn: ipc.undoLabel, staleTime: 0 }).data;
  const q = text.trim().toLowerCase();
  const found = useQuery({
    queryKey: ["docs", "palette", q],
    queryFn: async () => ipc.rows({ ids: (await ipc.search({ text: q, state: "any", sort: "best" })).ids.slice(0, 6), text: "" }),
    enabled: q.length > 1,
    placeholderData: (o) => o,
  }).data;
  const { set, go } = app();
  const all = useMemo<Entry[]>(() => {
    const theme = (theme: string) => () =>
      void attempt(ipc.setTheme({ theme })).then(() => client.invalidateQueries({ queryKey: ["overview"] }));
    return [
      { icon: "tray", text: "Inbox", note: "Alt 1", run: () => go({ at: "inbox" }) },
      { icon: "file", text: "Add files…", note: "Ctrl O", run: () => void pickFiles() },
      { icon: "folder", text: "Add everything in a folder…", run: () => void pickFolder() },
      ...(CAN_SCAN ? [{ icon: "scan" as const, text: "Scan…", run: () => set({ panel: { is: "scan" } }) }] : []),
      { icon: "undo", text: last ? `Undo: ${last.toLowerCase()}` : "Undo", note: "Ctrl Z", run: () => void undo() },
      { icon: "search", text: "All papers", note: "Alt 2", run: () => go({ at: "all" }) },
      { icon: "bell", text: "Reminders", note: "Alt 3", run: () => go({ at: "reminders" }) },
      { icon: "bundle", text: "Bundles", note: "Alt 4", run: () => go({ at: "bundles" }) },
      { icon: "bundle", text: "Make a bundle…", run: () => set({ panel: { is: "bundle", ids: [] } }) },
      { icon: "rules", text: "Rules", note: "Alt 5", run: () => go({ at: "rules" }) },
      { icon: "lookout", text: "Lookout", note: "Alt 6", run: () => go({ at: "lookout" }) },
      { icon: "lookout", text: "Regular papers and what they cost", run: () => go({ at: "lookout", part: "regular" }) },
      { icon: "bank", text: "Bank payments and their papers", run: () => go({ at: "lookout", part: "bank" }) },
      { icon: "aside", text: "Papers set aside", run: () => go({ at: "aside" }) },
      { icon: "add", text: "New drawer…", run: () => set({ panel: { is: "drawer", id: null } }) },
      { icon: "watch", text: "Watch a folder…", run: () => set({ panel: { is: "watch" } }) },
      { icon: "print", text: "Print separator sheets…", run: () => set({ panel: { is: "separators" } }) },
      { icon: "gear", text: "Settings", note: "Ctrl ,", run: () => go({ at: "settings" }) },
      { icon: "check", text: "Check the archive", run: () => go({ at: "settings", part: "archive" }) },
      { icon: "save", text: "Export everything", run: () => go({ at: "settings", part: "archive" }) },
      { icon: "eye", text: "Light theme", run: theme("light") },
      { icon: "eye", text: "Dark theme", run: theme("dark") },
      { icon: "eye", text: "Theme same as the system", run: theme("") },
      { icon: "help", text: "Keyboard shortcuts", note: "?", run: () => set({ panel: { is: "keys" } }) },
      ...drawers.map(
        (d): Entry => ({
          icon: d.locked ? "lock" : "folder",
          text: d.name,
          note: "drawer",
          run: () => (d.open ? go({ at: "drawer", id: d.id }) : set({ panel: { is: "unlock", id: d.id } })),
        }),
      ),
      ...drawers
        .filter((d) => d.locked && d.open)
        .map((d): Entry => ({ icon: "lock", text: `Lock ${d.name} now`, run: () => void attempt(ipc.relockDrawer({ id: d.id })) })),
      ...searches.map(([, n, s]): Entry => ({ icon: "star", text: n, note: "saved search", run: () => app().search(s) })),
    ];
  }, [drawers, searches, last, go, set]);
  const shown: Entry[] = [
    ...all.filter((e) => q.split(/\s+/).every((w) => e.text.toLowerCase().includes(w))).slice(0, q ? 8 : 40),
    ...(q.length > 1
      ? [
          ...(found ?? []).map((r): Entry => {
            const l = label(r);
            return { icon: "file", text: `${l.main}${l.sub ? `, ${l.sub}` : ""}`, note: day(r.date), run: () => openDoc({ doc: r.id }) };
          }),
          { icon: "search" as const, text: `Search for “${text.trim()}”`, run: () => app().search(text.trim()) },
        ]
      : []),
  ];
  // biome-ignore lint/correctness/useExhaustiveDependencies: back to the top for every new word
  useEffect(() => setAt(0), [q]);
  useEffect(() => {
    list.current?.children[at]?.scrollIntoView({ block: "nearest" });
  }, [at]);
  const close = () => set({ panel: null });
  const run = (e: Entry | undefined) => {
    close();
    // After the dialog has gone, so what it opens can take the keyboard.
    setTimeout(() => e?.run());
  };
  return (
    <Dialog.Root open onOpenChange={(o) => !o && close()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-40 bg-black/25" />
        <Dialog.Popup
          className="popup fixed top-[12vh] left-1/2 z-40 w-[560px] max-w-[calc(100vw-40px)] -translate-x-1/2 !p-0"
          aria-label="Do anything"
        >
          <input
            role="combobox"
            aria-expanded="true"
            aria-controls="palette-list"
            aria-activedescendant={`palette-${at}`}
            aria-label="What would you like to do?"
            placeholder="What would you like to do? Or type words from a paper"
            className="h-12 w-full border-line border-b bg-transparent px-4 text-base outline-none"
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                setAt((at + (e.key === "ArrowDown" ? 1 : -1) + shown.length) % Math.max(1, shown.length));
              } else if (e.key === "Enter") {
                e.preventDefault();
                run(shown[at]);
              }
            }}
          />
          <div id="palette-list" ref={list} role="listbox" aria-label="Actions" className="max-h-[46vh] overflow-y-auto p-1">
            {shown.map((e, i) => (
              <div
                key={`${e.icon}${e.text}${i}`}
                id={`palette-${i}`}
                role="option"
                tabIndex={-1}
                aria-selected={i === at}
                className="item"
                onPointerMove={() => setAt(i)}
                onClick={() => run(e)}
                onKeyDown={() => {}}
              >
                <Icon name={e.icon} size={16} />
                <span className="min-w-0 flex-1 truncate">{e.text}</span>
                {e.note && <span className="soft text-xs">{keyNames(e.note)}</span>}
              </div>
            ))}
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
