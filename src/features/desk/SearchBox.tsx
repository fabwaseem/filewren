// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import clsx from "clsx";
import { useEffect, useMemo, useRef, useState } from "react";
import { saveSearch } from "@/app/actions";
import { useDrawers, useKnown, useSearches } from "@/app/queries";
import { useApp } from "@/app/store";
import { Icon, IconButton } from "@/components/ui";
import { filter } from "@/lib/format";
import { keyNames } from "@/lib/system";

interface Offer {
  text: string;
  note: string;
  query: string;
}
const HELP: Offer[] = [
  { text: "from:", note: "sender", query: "from:" },
  { text: "type:", note: "bill, receipt, letter…", query: "type:" },
  { text: "tag:", note: "one of your tags", query: "tag:" },
  { text: "year:2026", note: "also year:2026-03, after: and before:", query: `year:${new Date().getFullYear()} ` },
  { text: "over:100", note: "amounts, also under:", query: "over:" },
  { text: "is:unchecked", note: "filed on a guess, never looked at", query: "is:unchecked " },
  { text: "is:self", note: "filed by themselves", query: "is:self " },
];

export function SearchBox() {
  const query = useApp((s) => s.query);
  const view = useApp((s) => s.view);
  const { search } = useApp.getState();
  const [text, setText] = useState(query);
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(-1);
  const input = useRef<HTMLInputElement>(null);
  const senders = useKnown("sender").data;
  const tags = useKnown("tag").data;
  const kinds = useKnown("kind").data;
  const saved = useSearches().data;
  const drawers = useDrawers().data;
  const here = view.at === "drawer" ? drawers?.find((d) => d.id === view.id)?.name : undefined;

  useEffect(() => setText(query), [query]);
  useEffect(() => {
    if (text === query) return;
    const t = setTimeout(() => search(text.trim() ? text : ""), 90);
    return () => clearTimeout(t);
  }, [text, query, search]);

  const offers = useMemo<Offer[]>(() => {
    const m = /(?:^|\s)((?:"[^"]*"?|[^\s"]|"[^"]*")*)$/.exec(text);
    const word = m?.[1] ?? "";
    const before = text.slice(0, text.length - word.length);
    if (!text) return [...(saved ?? []).slice(0, 4).map(([, n, q]) => ({ text: n, note: "saved search", query: q })), ...HELP];
    const [, key, rest] = /^(\w+):"?([^"]*)$/.exec(word) ?? [undefined, "", word];
    const low = (rest ?? "").toLowerCase();
    const out: Offer[] = [];
    const add = (k: string, note: string, list: [string, number][] | undefined) => {
      if (key && key !== k) return;
      if (!key && low.length < 2) return;
      for (const [v, n] of (list ?? []).filter(([v]) => v.toLowerCase().includes(low)).slice(0, key ? 8 : 3))
        out.push({ text: v, note: `${note}, ${n}`, query: `${before}${filter(k, v)} ` });
    };
    add("from", "sender", senders);
    add("type", "type", kinds);
    add("tag", "tag", tags);
    return out;
  }, [text, saved, senders, kinds, tags]);

  const take = (o: Offer) => {
    setText(o.query);
    setAt(-1);
    if (!o.query.endsWith(":")) search(o.query);
    if (o.note === "saved search") setOpen(false);
    input.current?.focus();
  };
  const shown = open && offers.length > 0;
  return (
    <>
      <div className="relative min-w-0 max-w-[620px] flex-1">
        <Icon name="search" size={15} className="pointer-events-none absolute top-[7px] left-2.5 text-soft" />
        <input
          id="search"
          ref={input}
          role="combobox"
          aria-label={here ? `Search in ${here}` : "Search all papers"}
          aria-expanded={shown}
          aria-controls="search-offers"
          aria-activedescendant={at >= 0 ? `offer-${at}` : undefined}
          autoComplete="off"
          spellCheck={false}
          className="field !h-[29px] w-full !pr-16 !pl-8"
          placeholder={here ? `Search in ${here}` : "Search every word on every page"}
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setOpen(true);
            setAt(-1);
          }}
          onFocus={() => setOpen(true)}
          onBlur={() => setOpen(false)}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown" && shown && (at >= 0 || !text)) {
              e.preventDefault();
              setAt((at + 1) % offers.length);
            } else if (e.key === "ArrowUp" && shown && at >= 0) {
              e.preventDefault();
              setAt(at - 1);
            } else if (e.key === "Tab" && shown && text && at < 0 && !e.shiftKey && offers[0]) {
              e.preventDefault();
              take(offers[0]);
            } else if (e.key === "Enter" || e.key === "ArrowDown") {
              e.preventDefault();
              const o = offers[at];
              if (o && e.key === "Enter") return take(o);
              search(text);
              setOpen(false);
              document.querySelector<HTMLElement>(".list")?.focus();
            } else if (e.key === "Escape") {
              if (shown && at >= 0) setAt(-1);
              else if (text) {
                setText("");
                search("");
              } else input.current?.blur();
            }
          }}
        />
        <div className="absolute top-[2px] right-1 flex items-center">
          {text ? (
            <button
              type="button"
              aria-label="Clear search"
              className="icon-btn !size-[25px]"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                setText("");
                search("");
              }}
            >
              <Icon name="close" size={13} />
            </button>
          ) : (
            <span className="key mr-1.5">{keyNames("Ctrl F")}</span>
          )}
        </div>
        {shown && (
          <div
            id="search-offers"
            role="listbox"
            aria-label="Suggestions"
            className="popup absolute top-[34px] right-0 left-0 z-50"
            onMouseDown={(e) => e.preventDefault()}
          >
            {offers.map((o, i) => (
              <div
                key={`${o.text}${o.note}`}
                id={`offer-${i}`}
                role="option"
                tabIndex={-1}
                aria-selected={i === at}
                className={clsx("item", i !== at && "hover:bg-(--hover)")}
                onClick={() => take(o)}
                onKeyDown={() => {}}
              >
                <span className="truncate font-semibold">{o.text}</span>
                <span className="soft truncate">{o.note}</span>
                {text && i === 0 && at < 0 && <span className="key ml-auto">Tab</span>}
              </div>
            ))}
          </div>
        )}
      </div>
      {query && <IconButton icon="star" label="Save this search" onClick={() => void saveSearch(query.trim())} />}
    </>
  );
}
