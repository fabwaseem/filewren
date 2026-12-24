// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import clsx from "clsx";
import { useCallback, useEffect, useMemo, useRef } from "react";
import { bringBack, fileAll, pickFiles, saveCopies, saveList, setAside } from "@/app/actions";
import { useDrawers, useFound, useLookout } from "@/app/queries";
import { app, useApp } from "@/app/store";
import { Button, type Choice, Empty, Icon, MenuButton, Select } from "@/components/ui";
import { addChoices, dragStart } from "@/features/bureau/Bureau";
import { about, headline } from "@/features/lookout/say";
import { count, day, label, money, sureWord } from "@/lib/format";
import { type DocRow, type Drawer, ipc, type Overview, type Sort } from "@/lib/ipc";
import { cmd, TRASH } from "@/lib/system";
import { Blotter } from "./Blotter";
import { SlipPane } from "./Slip";

const SORTS: [Sort, string][] = [
  ["best", "Best match"],
  ["date", "Newest first"],
  ["oldest", "Oldest first"],
  ["added", "Last added"],
  ["arrival", "First added"],
  ["sender", "By sender"],
  ["amount", "Largest amount"],
];
const CHUNK = 60;

/** One list, one page, one slip: for the inbox, a drawer, a search and what was set aside. */
export function Desk({ overview }: { overview: Overview }) {
  const { view, query, sort, current, picked, drag } = useApp();
  const drawers = useDrawers().data;
  const drawer = view.at === "drawer" ? drawers?.find((d) => d.id === view.id) : undefined;
  const state = view.at === "inbox" ? "inbox" : view.at === "aside" ? "discarded" : query && view.at === "all" ? "any" : "filed";
  const text = drawer ? `drawer:"${drawer.name}" ${query}` : query;
  const found = useFound(text, state, sort, view.at !== "drawer" || !!drawer);
  const ids = useMemo(() => found.data?.ids ?? [], [found.data]);
  const wide = current === null && view.at !== "inbox";

  // The inbox always has a letter on the blotter. When one is filed, the next takes its place.
  const last = useRef(0);
  useEffect(() => {
    if (!found.data || found.isPlaceholderData) return;
    const i = current === null ? -1 : ids.indexOf(current);
    if (i >= 0) last.current = i;
    else if (view.at === "inbox") app().set({ current: ids[Math.min(last.current, ids.length - 1)] ?? null, evidence: null });
    else if (current !== null) app().set({ current: null });
    const left = picked.filter((p) => ids.includes(p));
    if (left.length !== picked.length) app().set({ picked: left });
  }, [found.data, found.isPlaceholderData, ids, current, view.at, picked]);
  useEffect(() => {
    if (current !== null) void ipc.focus({ id: current });
  }, [current]);

  const step = useCallback(
    (by: number) => {
      const i = current === null ? (by > 0 ? -1 : 0) : ids.indexOf(current);
      const n = ids[Math.max(0, Math.min(ids.length - 1, i + by))];
      if (n !== undefined) app().set({ current: n, evidence: null });
    },
    [current, ids],
  );

  const name = view.at === "inbox" ? "Inbox" : view.at === "aside" ? "Set aside" : (drawer?.name ?? (query ? "Found" : "All papers"));
  const nothing = found.data && ids.length === 0;
  return (
    <div className="flex min-h-0 flex-1">
      <section
        aria-label={name}
        className={clsx("flex min-w-0 flex-col", wide || nothing ? "flex-1" : "w-[clamp(210px,21vw,330px)] flex-none border-line border-r")}
      >
        <header className="flex min-h-12 flex-none items-center gap-2 border-line border-b px-4 py-2">
          <h1 className="min-w-0 truncate !text-lg">{name}</h1>
          <span className="soft whitespace-nowrap text-xs">{ids.length > 0 && ids.length.toLocaleString("en-GB")}</span>
          <span className="flex-1" />
          {wide &&
            found.data?.sums.slice(0, 2).map(([c, sum, n]) => (
              <span
                key={c}
                className="soft whitespace-nowrap text-xs max-[1200px]:hidden"
                title={`Sum of ${count(n, "amount")} in this list`}
              >
                Sum {money(sum, c)}
              </span>
            ))}
          {ids.length > 1 && wide && (
            <Select label="Order" value={sort} set={(v) => app().set({ sort: v as Sort })} options={query ? SORTS : SORTS.slice(1)} />
          )}
          {ids.length > 0 && <ListMenu ids={ids} view={view.at} sorts={!wide} query={query} />}
        </header>
        {query && found.data && (found.data.unknown.length > 0 || found.data.closed.length > 0) && (
          <p className="flex-none border-line border-b px-4 py-2 text-xs">
            {found.data.unknown.length > 0 && `Not understood: ${found.data.unknown.join(", ")}. `}
            {found.data.closed.length > 0 && `Not searched, because locked: ${found.data.closed.join(", ")}.`}
          </p>
        )}
        {picked.length > 0 && <Picked ids={picked} view={view.at} />}
        {nothing ? (
          <Nothing at={view.at} query={query} drawer={drawer} />
        ) : (
          <List ids={ids} query={query} wide={wide} step={step} inbox={view.at === "inbox"} />
        )}
      </section>
      {!wide && !nothing && current !== null && (
        <>
          <Blotter id={current} query={query} step={step} at={ids.indexOf(current)} of={ids.length} overview={overview} />
          <SlipPane id={current} overview={overview} />
        </>
      )}
      {!wide && !nothing && current === null && <div className="flex-1 bg-blotter" />}
      {drag && (
        <div
          className="pointer-events-none fixed z-50 bg-manila px-3 py-2 font-bold shadow-lg"
          style={{ left: drag.x + 12, top: drag.y + 8 }}
        >
          {count(drag.ids.length, "document")}
        </div>
      )}
    </div>
  );
}

function ListMenu({ ids, view, sorts, query }: { ids: number[]; view: string; sorts: boolean; query: string }) {
  const sort = useApp((s) => s.sort);
  return (
    <MenuButton
      align="end"
      choices={(
        [
          ...(sorts
            ? (query ? SORTS : SORTS.slice(1)).map(([v, t]) => ({
                label: t,
                icon: v === sort ? ("check" as const) : undefined,
                run: () => app().set({ sort: v }),
              }))
            : []),
          null,
          { label: "Select all", keys: "Ctrl A", run: () => app().set({ picked: ids }) },
          ...(view === "inbox"
            ? [
                {
                  label: "File all as suggested",
                  icon: "check" as const,
                  note: "Marked as unchecked, so you can look later",
                  run: () => void fileAll(ids),
                },
              ]
            : []),
          { label: "Save this list for a spreadsheet…", icon: "save", run: () => void saveList(ids) },
          ...(view === "aside"
            ? [{ label: `Empty into the ${TRASH}…`, icon: "aside" as const, run: () => app().set({ panel: { is: "purge", ids } }) }]
            : []),
        ] as (Choice | null)[]
      ).filter((c, i, a) => c || (i > 0 && a[i - 1]))}
    >
      <button type="button" aria-label="List options" className="icon-btn">
        <Icon name="more" />
      </button>
    </MenuButton>
  );
}

function Picked({ ids, view }: { ids: number[]; view: string }) {
  const { set } = app();
  return (
    <div className="flex flex-none flex-wrap items-center gap-1.5 border-line border-b bg-(--pick) px-4 py-2">
      <b className="mr-1">{ids.length} selected</b>
      {view === "aside" ? (
        <>
          <Button onClick={() => void bringBack(ids)}>Bring back</Button>
          <Button onClick={() => set({ panel: { is: "purge", ids } })}>To the {TRASH}…</Button>
        </>
      ) : (
        <>
          {view === "inbox" && <Button onClick={() => void fileAll(ids)}>File as suggested</Button>}
          <Button onClick={() => set({ panel: { is: "move", ids } })}>Move…</Button>
          <Button onClick={() => set({ panel: { is: "tag", ids } })}>Tag…</Button>
          <MenuButton
            choices={[
              { label: "Add to a bundle…", icon: "bundle", run: () => set({ panel: { is: "bundle", ids } }) },
              { label: "Save the originals…", icon: "save", run: () => void saveCopies(ids, "", "", false) },
              { label: "Save searchable PDFs…", icon: "save", run: () => void saveCopies(ids, "", "", true) },
              { label: "Save as a list…", icon: "file", run: () => void saveList(ids) },
              null,
              { label: "Set aside", icon: "aside", keys: "Del", run: () => void setAside(ids) },
            ]}
          >
            <Button>More</Button>
          </MenuButton>
        </>
      )}
      <Button look="bare" onClick={() => set({ picked: [] })}>
        Clear
      </Button>
    </div>
  );
}

function Nothing({ at, query, drawer }: { at: string; query: string; drawer?: Drawer }) {
  if (drawer && !drawer.open)
    return (
      <Empty title={`${drawer.name} is locked`} icon="lock">
        <p>Its papers are encrypted and left out of every search until you unlock it.</p>
        <Button look="ink" onClick={() => app().set({ panel: { is: "unlock", id: drawer.id } })}>
          Unlock…
        </Button>
      </Empty>
    );
  if (query)
    return (
      <Empty title="Nothing found" icon="search">
        <p>
          Try fewer words, or only the start of a word: “insur” finds insurance and insured. Pages that are still being read come up once
          they are done.
        </p>
        <Button onClick={() => app().search("")}>Clear the search</Button>
      </Empty>
    );
  if (at === "inbox") return <Done />;
  if (at === "aside")
    return (
      <Empty title="Nothing set aside" icon="aside">
        <p>Papers you set aside wait here, and in the Discarded folder, until you empty it.</p>
      </Empty>
    );
  return (
    <Empty title={drawer ? `${drawer.name} is empty` : "No papers filed yet"} icon="folder">
      <p>{drawer ? "File papers here from the inbox, or drag them onto the drawer." : "Add some, then file them from the inbox."}</p>
      <Button onClick={() => void pickFiles()}>Add papers</Button>
    </Empty>
  );
}

/** The pile is done. This is the moment to show what all that filing is good for. */
function Done() {
  const look = useLookout().data;
  const open = look?.findings.filter((f) => f.state === "open") ?? [];
  return (
    <div className="m-auto w-full max-w-md p-8">
      <h2 className="!text-xl">The tray is empty</h2>
      {open.length > 0 ? (
        <>
          <p className="soft mt-1 mb-3">{open.length === 1 ? "One thing" : `${open.length} things`} the lookout noticed in your papers:</p>
          <ul className="border-line border-b">
            {open.slice(0, 4).map((f) => (
              <li key={f.key}>
                <button
                  type="button"
                  className="flex min-h-11 w-full items-center gap-3 border-line border-t px-1 py-1.5 text-left hover:bg-(--hover)"
                  onClick={() => app().go({ at: "lookout", part: "noticed", finding: f.key })}
                >
                  <span className="min-w-0 flex-1">
                    <b className="block text-pretty leading-snug">{headline(f)}</b>
                    <span className="soft text-xs">{about(f)}</span>
                  </span>
                  <Icon name="right" size={14} className="flex-none text-soft" />
                </button>
              </li>
            ))}
          </ul>
        </>
      ) : (
        <p className="soft mt-1">
          Drop letters, receipts and PDFs here. Filewren reads them, suggests where they belong, and leaves the last word to you.
        </p>
      )}
      <div className="mt-4 flex gap-2">
        <MenuButton choices={addChoices()}>
          <Button look={open.length ? "plain" : "ink"} icon="add">
            Add papers
          </Button>
        </MenuButton>
        {open.length > 4 && <Button onClick={() => app().go({ at: "lookout" })}>See all {open.length}</Button>}
      </div>
    </div>
  );
}

function useRows(ids: number[], query: string, first: number, last: number) {
  const a = Math.floor(first / CHUNK);
  const b = Math.floor(last / CHUNK);
  const one = (n: number) => ids.slice(n * CHUNK, (n + 1) * CHUNK);
  const opt = (n: number) => ({
    queryKey: ["docs", "rows", one(n).join(), query],
    queryFn: () => ipc.rows({ ids: one(n), text: query }),
    placeholderData: keepPreviousData,
    enabled: one(n).length > 0,
  });
  const x = useQuery(opt(a));
  const y = useQuery(opt(b === a ? a : a + 1));
  return useMemo(() => new Map([...(x.data ?? []), ...(y.data ?? [])].map((r) => [r.id, r])), [x.data, y.data]);
}

function List({
  ids,
  query,
  wide,
  step,
  inbox,
}: {
  ids: number[];
  query: string;
  wide: boolean;
  step: (by: number) => void;
  inbox: boolean;
}) {
  const { current, picked, drafts } = useApp();
  const inDrawer = useApp((s) => s.view.at === "drawer");
  const { set } = app();
  const box = useRef<HTMLDivElement>(null);
  const anchor = useRef<number | null>(null);
  const drawers = useDrawers().data;
  const height = query ? (wide ? 66 : 92) : wide ? 46 : 60;
  const v = useVirtualizer({ count: ids.length, getScrollElement: () => box.current, estimateSize: () => height, overscan: 6 });
  const seen = v.getVirtualItems();
  const rows = useRows(ids, query, seen[0]?.index ?? 0, seen.at(-1)?.index ?? 0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: measured again when the row height changes
  useEffect(() => {
    v.measure();
  }, [height]);
  useEffect(() => {
    const i = current === null ? -1 : ids.indexOf(current);
    if (i >= 0) v.scrollToIndex(i);
  }, [current, ids, v]);

  const pick = (id: number, e: { shiftKey: boolean }) => {
    const from = anchor.current ?? current ?? id;
    if (e.shiftKey) {
      const [a, b] = [ids.indexOf(from), ids.indexOf(id)].sort((x, y) => x - y);
      set({ picked: ids.slice(a, (b ?? 0) + 1) });
    } else {
      anchor.current = id;
      set({ picked: picked.includes(id) ? picked.filter((p) => p !== id) : [...picked, id] });
    }
  };
  const select = (id: number) => {
    anchor.current = id;
    set({ current: id, picked: [], evidence: null });
  };
  return (
    <div
      ref={box}
      role="listbox"
      aria-label="Documents"
      aria-multiselectable="true"
      aria-activedescendant={current !== null ? `doc-${current}` : undefined}
      tabIndex={0}
      className="list min-h-0 flex-1 overflow-y-auto"
      onKeyDown={(e) => {
        const run = (f: () => void) => {
          e.preventDefault();
          e.stopPropagation();
          f();
        };
        if (e.key === "ArrowDown") return run(() => step(1));
        if (e.key === "ArrowUp") return run(() => step(-1));
        if (e.key === "PageDown" && wide) return run(() => step(10));
        if (e.key === "Home") return run(() => step(-ids.length));
        if (e.key === "End") return run(() => step(ids.length));
        if (e.key === " " && current !== null) return run(() => pick(current, { shiftKey: false }));
        if (cmd(e) && e.key.toLowerCase() === "a") return run(() => set({ picked: ids }));
        if (e.key === "Delete" && picked.length > 0) return run(() => void setAside(picked));
        if (e.key === "Escape") return run(() => set(picked.length ? { picked: [] } : inbox ? {} : { current: null }));
      }}
    >
      <div className="relative" style={{ height: v.getTotalSize() }}>
        {seen.map((s) => {
          const id = ids[s.index];
          if (id === undefined) return null;
          const r = rows.get(id);
          return (
            <div
              key={id}
              id={`doc-${id}`}
              role="option"
              tabIndex={-1}
              aria-selected={picked.includes(id)}
              data-current={id === current}
              className="row"
              style={{ height: s.size, transform: `translateY(${s.start}px)` }}
              onPointerDown={(e) => dragStart(e, () => (picked.includes(id) ? picked : [id]))}
              onClick={(e) => (cmd(e) || e.shiftKey ? pick(id, e) : select(id))}
              onKeyDown={() => {}}
            >
              {r && (
                <RowBody
                  r={r}
                  wide={wide}
                  drawer={inDrawer ? undefined : drawers?.find((d) => d.id === r.drawer)?.name}
                  edited={!!drafts[id]}
                  picked={picked.includes(id)}
                  onPick={(e) => pick(id, e)}
                />
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

function Snip({ r }: { r: DocRow }) {
  if (!r.snippet) return null;
  return (
    <span className="soft typed !text-[13px]">
      {r.snippet.parts.map(([t, hit], i) => {
        if (!hit) return <span key={i}>{t}</span>;
        const word = t.replace(/[\s,.;:]+$/, "");
        return (
          <span key={i}>
            <mark className="text-ink">{word}</mark>
            {t.slice(word.length)}
          </span>
        );
      })}
    </span>
  );
}

function State({ r, edited, narrow }: { r: DocRow; edited: boolean; narrow?: boolean }) {
  if (r.reading === "waiting" || r.reading === "reading") return <span className="soft text-xs">reading…</span>;
  if (r.reading === "failed") return <span className="font-semibold text-maybe text-xs">could not be read</span>;
  if (r.reading === "password") return <span className="font-semibold text-maybe text-xs">needs a password</span>;
  if (edited) return <span className="font-semibold text-xs">edited</span>;
  if (!r.checked && r.sender) {
    return (
      <span
        className="flex items-center gap-1 text-maybe text-xs"
        title={
          r.byItself
            ? "Filed itself, as you allowed for this sender. Nobody has looked at it yet."
            : "Suggested by Filewren. Nobody has checked it yet."
        }
      >
        <span className="size-2 rounded-full border-[1.5px] border-current" />
        <span className={narrow ? "max-[1240px]:sr-only" : undefined}>{r.byItself ? "filed itself" : sureWord(r.sure)}</span>
      </span>
    );
  }
  return null;
}

function RowBody({
  r,
  wide,
  drawer,
  edited,
  picked,
  onPick,
}: {
  r: DocRow;
  wide: boolean;
  drawer?: string;
  edited: boolean;
  picked: boolean;
  onPick: (e: { shiftKey: boolean }) => void;
}) {
  const l = label(r);
  const box = (
    // Only a picture of the choice: the row itself says "selected", and Space or Ctrl click chooses it.
    <span
      aria-hidden="true"
      data-box
      className={clsx(
        "grid size-3.5 flex-none place-items-center rounded-xs border",
        picked ? "border-ink bg-ink text-front" : "border-edge bg-front",
      )}
      onPointerDown={(e) => e.stopPropagation()}
      onClick={(e) => {
        e.stopPropagation();
        onPick({ shiftKey: e.shiftKey });
      }}
    >
      {picked && <Icon name="check" size={11} />}
    </span>
  );
  if (wide) {
    return (
      <div className="flex h-full flex-col justify-center gap-0.5 px-4">
        <div className="grid grid-cols-[14px_104px_minmax(120px,1.3fr)_minmax(80px,1.300fr)_minmax(0,1fr)_100px] items-center gap-3">
          {box}
          <span className="typed whitespace-nowrap text-stamp">
            {day(r.date) || <span className="soft font-sans text-xs">no date</span>}
          </span>
          <span className="flex min-w-0 items-center gap-1.5">
            {r.locked && <Icon name="lock" size={13} className="flex-none text-soft" />}
            <span className="truncate font-bold">{l.main}</span>
          </span>
          <span className="truncate">{l.sub}</span>
          <span className="flex min-w-0 items-center gap-1.5 overflow-hidden">
            <State r={r} edited={edited} />
            {r.state === "inbox" ? (
              <span className="soft whitespace-nowrap text-xs">in the inbox</span>
            ) : (
              drawer && <span className="soft truncate text-xs">{drawer}</span>
            )}
            {r.tags.slice(0, 2).map((t) => (
              <span key={t} className="truncate border-edge border-l-2 bg-front px-1.5 text-xs">
                {t}
              </span>
            ))}
          </span>
          <span className="typed truncate text-right" title={r.amount !== null ? money(r.amount, r.currency) : undefined}>
            {r.amount !== null && money(r.amount, r.currency)}
          </span>
        </div>
        {r.snippet && (
          <div className="truncate pl-[26px]">
            <Snip r={r} />
          </div>
        )}
      </div>
    );
  }
  return (
    <div className="flex h-full flex-col justify-center px-4">
      <div className="flex items-baseline gap-2">
        <span className="min-w-0 flex-1 truncate font-bold">{l.main}</span>
        {picked ? box : <span className="typed whitespace-nowrap !text-[13px]">{r.amount !== null && money(r.amount, r.currency)}</span>}
      </div>
      <div className="flex items-baseline gap-2">
        <span className="typed whitespace-nowrap text-stamp !text-[13px]">{day(r.date)}</span>
        <span className="soft min-w-0 flex-1 truncate">{l.sub}</span>
        <State r={r} edited={edited} narrow />
      </div>
      {r.snippet && (
        <div className="line-clamp-2 leading-tight">
          <Snip r={r} />
        </div>
      )}
    </div>
  );
}
