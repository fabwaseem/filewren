// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { useQuery } from "@tanstack/react-query";
import clsx from "clsx";
import { useRef, useState } from "react";
import { pickFiles } from "@/app/actions";
import { refresh, useLookout } from "@/app/queries";
import { app, attempt, useApp } from "@/app/store";
import { Button, Empty, Icon, MenuButton } from "@/components/ui";
import { openDoc } from "@/features/reminders/Reminders";
import { count, day, isoOf, label, money } from "@/lib/format";
import { type DocRow, type Finding, ipc, type Look, pageUrl } from "@/lib/ipc";
import { Bank } from "./Bank";
import { Rail, Regular } from "./Regular";
import { about, headline, reason, stake } from "./say";

const TABS = [
  ["noticed", "To see to"],
  ["regular", "Regular papers"],
  ["bank", "Bank statements"],
] as const;
export type LookoutPart = (typeof TABS)[number][0];

export function Lookout() {
  const { data: look, error } = useLookout();
  const view = useApp((s) => s.view);
  const part = (view.at === "lookout" && view.part) || "noticed";
  const open = look?.findings.filter((f) => f.state === "open") ?? [];
  const n = { noticed: open.length, regular: look?.series.length ?? 0, bank: look?.accounts.length ?? 0 };
  const tab = (by: number) => {
    const i = (TABS.findIndex((t) => t[0] === part) + by + TABS.length) % TABS.length;
    app().go({ at: "lookout", part: TABS[i]?.[0] });
    setTimeout(() => document.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]')?.focus());
  };
  return (
    <section aria-label="Lookout" className="flex min-h-0 flex-1 flex-col">
      <header className="flex h-12 flex-none items-stretch gap-6 border-line border-b px-6">
        <h1 className="!text-lg self-center">Lookout</h1>
        <div role="tablist" aria-label="Lookout" className="flex min-w-0 flex-1 gap-1">
          {TABS.map(([id, name]) => (
            <button
              key={id}
              type="button"
              role="tab"
              id={`tab-${id}`}
              aria-selected={part === id}
              aria-controls="lookout-panel"
              tabIndex={part === id ? 0 : -1}
              className="tab"
              onClick={() => app().go({ at: "lookout", part: id })}
              onKeyDown={(e) => {
                if (e.key === "ArrowRight") tab(1);
                else if (e.key === "ArrowLeft") tab(-1);
              }}
            >
              {name}
              {n[id] > 0 && <span className="soft font-medium">{n[id]}</span>}
            </button>
          ))}
        </div>
        {look && look.closed.length > 0 && (
          <span
            className="soft self-center truncate text-xs"
            title="Papers in a locked drawer cannot be looked at, so one that seems missing may be there."
          >
            Not looked in: {look.closed.join(", ")} (locked)
          </span>
        )}
      </header>
      <div id="lookout-panel" role="tabpanel" aria-labelledby={`tab-${part}`} className="flex min-h-0 flex-1">
        {error ? (
          <Empty title="The lookout could not finish" icon="attention">
            <p>
              Your papers are not affected. Close and open this page to try again; if it stays, “Check the archive” in Settings looks for
              the cause.
            </p>
          </Empty>
        ) : !look ? (
          <p className="soft m-auto" role="status">
            Looking through your papers
          </p>
        ) : part === "regular" ? (
          <Regular look={look} />
        ) : part === "bank" ? (
          <Bank look={look} />
        ) : (
          <Noticed look={look} />
        )}
      </div>
    </section>
  );
}

function Noticed({ look }: { look: Look }) {
  const view = useApp((s) => s.view);
  const want = view.at === "lookout" ? view.finding : undefined;
  const [all, setAll] = useState(false);
  const open = look.findings.filter((f) => f.state === "open");
  const past = look.findings.filter((f) => f.state !== "open");
  const list = all ? [...open, ...past] : open;
  const at = Math.max(
    0,
    list.findIndex((f) => f.key === want),
  );
  const now = list[at];
  const box = useRef<HTMLDivElement>(null);
  const pick = (i: number) => {
    const f = list[i];
    if (!f) return;
    app().set({ view: { at: "lookout", part: "noticed", finding: f.key } });
    box.current?.querySelector(`[data-i="${i}"]`)?.scrollIntoView({ block: "nearest" });
  };
  if (!list.length)
    return (
      <Empty title={look.lookedAt ? "Nothing needs you" : "Nothing to look at yet"} icon="lookout">
        <p>
          {look.lookedAt < 6
            ? "The lookout compares papers with each other. With a few months of bills, statements and contracts it notices what is missing, what costs more and what is about to renew."
            : `${count(look.lookedAt, "paper")} compared. No gaps, no surprising prices, no notice dates in the next weeks.`}
        </p>
        {look.lookedAt < 6 ? (
          <Button look="ink" icon="add" onClick={() => void pickFiles()}>
            Add papers
          </Button>
        ) : (
          past.length > 0 && <Button onClick={() => setAll(true)}>Show {count(past.length, "thing")} dealt with</Button>
        )}
      </Empty>
    );
  return (
    <>
      <div className="flex w-[clamp(270px,30vw,430px)] flex-none flex-col border-line border-r">
        <div
          ref={box}
          role="listbox"
          aria-label="Things to see to"
          tabIndex={0}
          aria-activedescendant={now ? `finding-${at}` : undefined}
          className="list min-h-0 flex-1 overflow-y-auto"
          onKeyDown={(e) => {
            const by = { ArrowDown: 1, j: 1, ArrowUp: -1, k: -1 }[e.key];
            if (by) {
              e.preventDefault();
              pick(at + by);
            } else if (e.key === "x" && now) void mind(now, "done");
          }}
        >
          {list.map((f, i) => (
            <div
              key={f.key}
              id={`finding-${i}`}
              data-i={i}
              role="option"
              tabIndex={-1}
              aria-selected={i === at}
              data-current={i === at}
              className={clsx("finding", f.state !== "open" && "opacity-65")}
              onClick={() => pick(i)}
              onKeyDown={() => {}}
            >
              <span className="flex items-baseline gap-3">
                <b className="min-w-0 flex-1 text-pretty leading-snug">{headline(f)}</b>
                <span className="typed flex-none">{f.what !== "rise" && f.what !== "differs" && stake(f)}</span>
              </span>
              <span className="soft mt-0.5 flex gap-2 text-xs">
                <span className="min-w-0 flex-1 truncate">
                  {about(f)}
                  {f.what === "nopaper" && `, ${day(f.date)}`}
                </span>
                {f.state === "later" && <span>until {day(f.until)}</span>}
                {f.state === "done" && <span>dealt with</span>}
              </span>
            </div>
          ))}
        </div>
        {past.length > 0 && (
          <button
            type="button"
            className="soft h-9 flex-none border-line border-t px-5 text-left text-xs hover:underline"
            onClick={() => setAll(!all)}
          >
            {all ? "Hide what is dealt with" : `Show ${count(past.length, "thing")} dealt with or put off`}
          </button>
        )}
      </div>
      {now && <Evidence key={now.key} f={now} look={look} />}
    </>
  );
}

export async function mind(f: Finding, what: "" | "done" | "later", until: string | null = null) {
  if (!(await attempt(ipc.mind({ key: f.key, what, until }).then(() => true)))) return;
  refresh();
  if (what)
    app().say(what === "done" ? "Dealt with." : `Put off until ${day(until)}.`, {
      action: { label: "Bring back", run: () => void mind(f, "") },
    });
}

const plus = (days: number) => isoOf(new Date(Date.now() + days * 864e5));

function Evidence({ f, look }: { f: Finding; look: Look }) {
  const rows = useQuery({ queryKey: ["docs", "rows", f.docs.join(), ""], queryFn: () => ipc.rows({ ids: f.docs, text: "" }) }).data ?? [];
  const series = look.series.find((s) => s.slots.some((x) => x.docs.some((d) => f.docs.includes(d))));
  const letter = (about: "ask" | "cancel" | "query") => {
    const bill = rows.find((r) => r.kind !== "Bank statement");
    app().set({
      panel: {
        is: "letter",
        fill: {
          about,
          to: about === "query" && f.docs.length === 1 ? "" : (bill?.sender ?? rows[0]?.sender ?? f.sender),
          reference: f.reference,
          what: f.title ?? f.kind ?? "",
          date: (about === "cancel" ? f.ends : f.date) ?? f.date,
          charged: f.now && money(f.now.minor, f.now.currency),
          expected: f.was && money(f.was.minor, f.was.currency),
        },
        finding: f,
      },
    });
  };
  const main = {
    missing: { label: "Write to ask for it…", run: () => letter("ask") },
    late: { label: "Write to ask for it…", run: () => letter("ask") },
    notice: { label: "Write the notice…", run: () => letter("cancel") },
    differs: { label: "Write to query it…", run: () => letter("query") },
    twice:
      f.docs.length === 1 ? { label: "See the statement", run: () => app().go({ at: "lookout", part: "bank", doc: f.docs[0] }) } : null,
    nopaper: { label: "Go through them", run: () => app().go({ at: "lookout", part: "bank", doc: f.docs[0] }) },
    rise: null,
    unpaid: null,
  }[f.what];
  const add = f.what === "missing" || f.what === "late";
  return (
    <article aria-label={headline(f)} className="min-w-0 flex-1 overflow-y-auto px-8 pt-7 pb-10">
      <div className="max-w-5xl">
        <h2 className="!text-xl max-w-[26ch] leading-tight">{headline(f)}</h2>
        <p className="mt-0.5 font-semibold">{about(f)}</p>
        <p className="mt-3 max-w-[60ch] text-base text-pretty">{reason(f)}</p>
        {f.quote && f.what === "notice" && (
          <blockquote className="typed mt-2 max-w-[60ch] border-brass border-l-2 pl-3">{f.quote}</blockquote>
        )}
        {(f.unchecked || f.sure < 0.6) && (
          <p className="mt-2 flex items-center gap-1.5 text-maybe">
            <Icon name="attention" size={15} />
            {f.unchecked
              ? "This rests on a value nobody has checked yet. Look at the paper first."
              : "The rhythm is not very clear, so this may be wrong."}
          </p>
        )}
        <div className="mt-4 flex flex-wrap gap-2">
          {f.state !== "open" ? (
            <Button icon="undo" onClick={() => void mind(f, "")}>
              Bring back
            </Button>
          ) : (
            <>
              {main && (
                <Button look="ink" onClick={main.run}>
                  {main.label}
                </Button>
              )}
              {add && (
                <Button icon="add" onClick={() => void pickFiles()}>
                  I have it
                </Button>
              )}
              <Button look={main ? "plain" : "ink"} icon="check" onClick={() => void mind(f, "done")}>
                {f.what === "rise" ? "I know" : add ? "Not needed" : "Dealt with"}
              </Button>
              <MenuButton
                choices={[
                  { label: "In a week", run: () => void mind(f, "later", plus(7)) },
                  { label: "In a month", run: () => void mind(f, "later", plus(30)) },
                  { label: "In three months", run: () => void mind(f, "later", plus(91)) },
                ]}
              >
                <button type="button" className="btn">
                  Later
                  <Icon name="down" size={14} />
                </button>
              </MenuButton>
            </>
          )}
        </div>
        {series && f.every && (
          <div className="mt-8">
            <Rail s={series} day={look.day} span={Math.min(24, Math.max(12, series.every * 6))} mark={f} labels />
          </div>
        )}
        <div className="mt-7 flex flex-wrap gap-6">
          {rows.slice(0, 3).map((r) => (
            <Sheet key={r.id} r={r} f={f} />
          ))}
        </div>
      </div>
    </article>
  );
}

/** The paper itself, small, with what was read from it underneath. */
function Sheet({ r, f }: { r: DocRow; f: Finding }) {
  const l = label(r);
  return (
    <button type="button" className="group w-[clamp(150px,17vw,340px)] text-left" onClick={() => openDoc({ doc: r.id })}>
      <span className="paper block aspect-[210/250] overflow-hidden group-hover:outline-2 group-hover:outline-ink">
        <img src={pageUrl(r.id, r.firstPage, 460, r.rev)} alt="" className="w-full" loading="lazy" />
      </span>
      <span className="mt-2 flex items-baseline justify-between gap-2">
        <span className="typed text-stamp">{day(r.date)}</span>
        <span className="typed">{r.amount !== null && money(r.amount, r.currency)}</span>
      </span>
      <span className="soft block truncate text-xs">
        {f.docs.length > 1 && r.kind === "Bank statement" && f.what !== "missing" ? "What the bank says" : l.sub || l.main}
      </span>
    </button>
  );
}
