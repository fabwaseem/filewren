// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { useQuery } from "@tanstack/react-query";
import clsx from "clsx";
import { useEffect, useRef, useState } from "react";
import { job } from "@/app/actions";
import { refresh, useBundles, useFound } from "@/app/queries";
import { app, attempt, useApp } from "@/app/store";
import { Button, Empty, IconButton, MenuButton } from "@/components/ui";
import { openDoc } from "@/features/reminders/Reminders";
import { count, day, label, money } from "@/lib/format";
import { type Bundle, ipc } from "@/lib/ipc";
import { save } from "@/lib/pick";

export const PURPOSES: [string, string, string][] = [
  ["Tax", "Income, payslips and receipts for one year", `year:${new Date().getFullYear()} `],
  ["Insurance claim", "The policy, receipts and photographs", ""],
  ["Other", "Anything you want to hand over together", ""],
];

export function Bundles() {
  const { data } = useBundles();
  const view = useApp((s) => s.view);
  const id = view.at === "bundles" ? view.id : undefined;
  const now = data?.find((b) => b.id === id) ?? data?.[0];
  const make = () => app().set({ panel: { is: "bundle", ids: [] } });
  if (data && !now)
    return (
      <Empty title="Papers that go out together" icon="bundle">
        <p>
          A bundle gathers papers for your tax adviser or an insurance claim. Filewren turns it into one PDF with a list of contents, or a
          ZIP with every original. The papers stay in their drawers.
        </p>
        <Button look="ink" onClick={make}>
          Make a bundle
        </Button>
      </Empty>
    );
  return (
    <div className="flex min-h-0 flex-1">
      <section aria-label="Bundles" className="flex w-[clamp(200px,20vw,290px)] flex-none flex-col border-line border-r">
        <header className="flex h-12 flex-none items-center border-line border-b pr-2 pl-4">
          <h1 className="!text-lg flex-1">Bundles</h1>
          <IconButton icon="add" label="Make a bundle" onClick={make} />
        </header>
        <ul className="min-h-0 flex-1 overflow-y-auto">
          {data?.map((b) => (
            <li key={b.id}>
              <button
                type="button"
                aria-current={b.id === now?.id}
                className={clsx(
                  "block w-full border-line border-b px-4 py-2.5 text-left hover:bg-(--hover)",
                  b.id === now?.id && "!bg-manila",
                )}
                onClick={() => app().go({ at: "bundles", id: b.id })}
              >
                <span className="block truncate font-bold">{b.name}</span>
                <span className="soft text-xs">
                  {b.purpose && `${b.purpose}, `}
                  {count(b.docs.length, "document")}
                </span>
              </button>
            </li>
          ))}
        </ul>
      </section>
      {now && <One key={now.id} b={now} />}
    </div>
  );
}

function One({ b }: { b: Bundle }) {
  const rows = useQuery({ queryKey: ["docs", "rows", b.docs.join(), ""], queryFn: () => ipc.rows({ ids: b.docs, text: "" }) }).data ?? [];
  const [name, setName] = useState(b.name);
  const [note, setNote] = useState(b.note);
  const [query, setQuery] = useState(b.query);
  useEffect(() => setNote(b.note), [b.note]);
  const found = useFound(query, "filed", "date", !!query.trim()).data?.ids.filter((i) => !b.docs.includes(i)) ?? [];
  const more =
    useQuery({
      queryKey: ["docs", "rows", found.slice(0, 40).join(), ""],
      queryFn: () => ipc.rows({ ids: found.slice(0, 40), text: "" }),
      enabled: found.length > 0,
    }).data ?? [];
  // Clicks may follow each other faster than the list comes back, so each change builds on the one before, in order.
  const latest = useRef(b.docs);
  const saving = useRef({ last: Promise.resolve() as Promise<unknown>, open: 0 });
  useEffect(() => {
    if (!saving.current.open) latest.current = b.docs;
  }, [b.docs]);
  const put = (change: (was: number[]) => number[]) => {
    const docs = change(latest.current);
    latest.current = docs;
    const s = saving.current;
    s.open++;
    s.last = s.last
      .then(() =>
        attempt(
          ipc.setBundle({ id: b.id, docs }).catch((e) => {
            latest.current = b.docs;
            throw e;
          }),
        ),
      )
      .then(refresh)
      .finally(() => s.open--);
  };
  const keep = (p: Partial<Bundle>) => {
    const n = { name, note, query, ...p };
    if (n.name.trim() && (n.name !== b.name || n.note !== b.note || n.query !== b.query))
      void attempt(ipc.saveBundle({ id: b.id, purpose: b.purpose, name: n.name, note: n.note, query: n.query })).then(refresh);
  };
  const write = async (zip: boolean) => {
    const e = zip ? "zip" : "pdf";
    const path = await save({ defaultPath: `${b.name}.${e}`, filters: [{ name: e.toUpperCase(), extensions: [e] }] });
    if (path && (await job(ipc.writeBundle({ id: b.id, path, zip }).then(() => true))))
      app().say(zip ? "ZIP saved, with every original and a list." : "PDF saved, with a list of contents.");
  };
  const swap = (i: number, by: number) => {
    const id = b.docs[i];
    if (id === undefined) return;
    put((was) => {
      const at = was.indexOf(id);
      if (at < 0) return was;
      const d = was.filter((x) => x !== id);
      d.splice(Math.max(0, at + by), 0, id);
      return d;
    });
  };
  return (
    <section aria-label={b.name} className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-12 flex-none items-center gap-2 border-line border-b px-6">
        <input
          aria-label="Name of the bundle"
          className="min-w-0 flex-1 truncate border-transparent border-b bg-transparent font-bold text-lg outline-none hover:border-edge focus:border-ink"
          value={name}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => keep({})}
        />
        <Button look="ink" icon="save" disabled={!b.docs.length} onClick={() => void write(false)}>
          One PDF…
        </Button>
        <Button icon="save" disabled={!b.docs.length} onClick={() => void write(true)}>
          ZIP…
        </Button>
        <MenuButton
          align="end"
          choices={[
            {
              label: "Delete this bundle",
              icon: "aside",
              note: "The papers stay in their drawers",
              run: () =>
                void attempt(ipc.deleteBundle({ id: b.id })).then(() => {
                  app().go({ at: "bundles" });
                  refresh();
                }),
            },
          ]}
        >
          <IconButton icon="more" label="More" />
        </MenuButton>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-6 pt-4 pb-10">
        <div className="max-w-4xl">
          <label className="block">
            <span className="soft text-xs">A line for whoever receives it</span>
            <input
              className="field mt-1 w-full"
              value={note}
              placeholder="Shown on the first page"
              onChange={(e) => setNote(e.target.value)}
              onBlur={() => keep({})}
            />
          </label>
          {rows.length === 0 ? (
            <p className="soft my-6">Nothing in it yet. Find papers below, or select some in a drawer and choose “Add to a bundle”.</p>
          ) : (
            <ol className="mt-4 border-line border-b">
              {rows.map((r, i) => {
                const l = label(r);
                return (
                  <li key={r.id} className="group flex h-11 items-center gap-3 border-line border-t">
                    <span className="typed w-[104px] flex-none text-stamp">{day(r.date)}</span>
                    <button
                      type="button"
                      className="min-w-0 flex-1 truncate text-left hover:underline"
                      onClick={() => openDoc({ doc: r.id })}
                    >
                      <b>{l.main}</b>
                      {l.sub && `, ${l.sub}`}
                    </button>
                    <span className="typed flex-none">{r.amount !== null && money(r.amount, r.currency)}</span>
                    <span className="flex flex-none opacity-0 focus-within:opacity-100 group-hover:opacity-100">
                      <IconButton icon="up" label="Up" disabled={i === 0} onClick={() => swap(i, -1)} />
                      <IconButton icon="down" label="Down" disabled={i === rows.length - 1} onClick={() => swap(i, 1)} />
                      <IconButton icon="close" label="Take out" onClick={() => put((was) => was.filter((d) => d !== r.id))} />
                    </span>
                  </li>
                );
              })}
            </ol>
          )}
          {b.sums.length > 0 && (
            <p className="mt-2 text-right">
              Sum of all amounts, money in and out alike: <span className="typed">{b.sums.map(([c, s]) => money(s, c)).join(", ")}</span>
            </p>
          )}
          <h2 className="mt-8 mb-1 !text-sm">Find more for it</h2>
          <input
            aria-label="Find papers for this bundle"
            className="field w-full"
            placeholder="payslip, or type:Receipt year:2026"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onBlur={() => keep({})}
          />
          {query.trim() && (
            <>
              <div className="soft mt-2 flex h-8 items-center text-xs">
                <span className="flex-1">
                  {found.length ? `${count(found.length, "more paper")} fit` : "Nothing more fits this search"}
                </span>
                {found.length > 1 && (
                  <button type="button" className="link" onClick={() => put((was) => [...was, ...found.filter((d) => !was.includes(d))])}>
                    Add all {found.length}
                  </button>
                )}
              </div>
              <ul>
                {more.map((r) => {
                  const l = label(r);
                  return (
                    <li key={r.id} className="flex h-10 items-center gap-3 border-line border-t">
                      <span className="typed w-[104px] flex-none text-stamp">{day(r.date)}</span>
                      <span className="min-w-0 flex-1 truncate">
                        <b>{l.main}</b>
                        {l.sub && `, ${l.sub}`}
                      </span>
                      <span className="typed flex-none">{r.amount !== null && money(r.amount, r.currency)}</span>
                      <IconButton
                        icon="add"
                        label={`Add ${l.main}`}
                        onClick={() => put((was) => (was.includes(r.id) ? was : [...was, r.id]))}
                      />
                    </li>
                  );
                })}
              </ul>
            </>
          )}
        </div>
      </div>
    </section>
  );
}
