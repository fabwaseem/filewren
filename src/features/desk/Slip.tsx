// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import clsx from "clsx";
import { type ReactNode, useCallback, useEffect, useRef, useState } from "react";
import { bringBack, fileSlip, setAside } from "@/app/actions";
import { refresh, useDetail, useDrawers, useKnown } from "@/app/queries";
import { app, attempt, useApp } from "@/app/store";
import { Button, Icon, MenuButton, Suggest } from "@/components/ui";
import { CURRENCIES, count, day, inDays, plainAmount, readAmount, readDate, size, sureWord } from "@/lib/format";
import { type Detail, ipc, type Overview, type Slip } from "@/lib/ipc";
import { cmd } from "@/lib/system";
import { type Field, guessFor, REMINDERS, reminderName, same, slipOf, usualLead } from "./filing";

/** Below this a suggestion carries a word of warning. */
const LIKELY = 0.8;
const FIELDS: Record<string, string> = { w: "date", s: "sender", t: "kind", n: "title", a: "amount", d: "drawer", g: "tags" };

export function SlipPane({ id, overview }: { id: number; overview: Overview }) {
  const { data: d } = useDetail(id);
  return (
    <aside aria-label="Filing slip" className="flex w-[clamp(286px,24vw,372px)] flex-none flex-col border-line border-l bg-shelf">
      {d ? <Paper key={`${id}-${d.row.state}`} d={d} overview={overview} /> : null}
    </aside>
  );
}

function Paper({ d, overview }: { d: Detail; overview: Overview }) {
  const id = d.row.id;
  const draft = useApp((s) => s.drafts[id]);
  const [busy, setBusy] = useState(false);
  const [focus, setFocus] = useState<Field | null>(null);
  const drawers = useDrawers().data ?? [];
  const senders = (useKnown("sender").data ?? []).map((x) => x[0]);
  const kinds = [...new Set([...overview.kinds, ...(useKnown("kind").data ?? []).map((x) => x[0])])];
  const own = slipOf(d);
  const slip = draft ?? own;
  const inbox = d.row.state === "inbox";
  const aside = d.row.state === "discarded";
  const dirty = !!draft && !same(draft, own);
  const settings = overview.archive?.settings ?? {};
  const monthFirst = settings.monthFirst === "1";
  const usual = settings.currency || "GBP";

  const put = useCallback((p: Partial<Slip>) => app().draft(id, { ...(app().drafts[id] ?? slipOf(d)), ...p }), [id, d]);
  const file = useCallback(async () => {
    if (busy) return;
    // Let a field that is being typed in hand over its value first.
    if (document.activeElement instanceof HTMLElement && document.activeElement.closest("[data-slip]")) document.activeElement.blur();
    await new Promise((r) => setTimeout(r));
    const s = app().drafts[id] ?? slipOf(d);
    if (!s.drawer) {
      app().say("Choose a drawer first.", { hint: "Type its name on the slip.", bad: true });
      focusField("drawer");
      return;
    }
    setBusy(true);
    const ok = await fileSlip(id, s, d.row.state);
    setBusy(false);
    if (ok) document.querySelector<HTMLElement>(".list")?.focus();
  }, [busy, d, id]);

  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (app().panel || e.defaultPrevented) return;
      const t = e.target instanceof HTMLElement ? e.target : null;
      if (t?.closest("[role=menu], [role=listbox]:not(.list), select")) return;
      const inField = !!t?.closest("input:not([type=checkbox]), textarea");
      const slipField = !!t?.closest("[data-slip]");
      if (e.key === "Enter" && !e.shiftKey && !aside) {
        if (t?.id === "search" || (t?.tagName === "TEXTAREA" && !cmd(e))) return;
        if (t?.closest("button, a, summary") || (inField && !slipField)) return;
        if (inbox || dirty || inField) {
          e.preventDefault();
          void file();
        }
        return;
      }
      if (e.key === "Escape" && slipField) {
        t?.blur();
        document.querySelector<HTMLElement>(".list")?.focus();
        return;
      }
      if (inField || e.ctrlKey || e.metaKey || e.altKey) return;
      if ((e.key === "Delete" || e.key === "x") && !aside && !app().picked.length) {
        e.preventDefault();
        void setAside([id]);
        return;
      }
      const f = FIELDS[e.key];
      if (f) {
        e.preventDefault();
        focusField(f);
      }
    };
    window.addEventListener("keydown", down);
    return () => window.removeEventListener("keydown", down);
  });

  const look = (f: Field) => {
    setFocus(f);
    const g = guessFor(d, slip, f);
    app().set({ evidence: g?.at && g.page !== null ? { doc: id, page: g.page, at: g.at } : null });
  };
  const g = (f: Field) => guessFor(d, slip, f);
  const why = focus ? g(focus) : null;
  const drawerName = drawers.find((x) => x.id === slip.drawer)?.name ?? "";

  return (
    <>
      <div className="min-h-0 flex-1 overflow-y-auto px-4 pt-4 pb-3">
        <div className="slip-shadow">
          <div className="slip px-4 pt-3 pb-4" data-slip onBlur={() => app().set({ evidence: null })}>
            <div className="mb-3 flex items-center gap-2 pr-6">
              <span className="hole" />
              <span className="min-w-0 flex-1 truncate font-bold text-xs">
                {aside
                  ? "Set aside"
                  : inbox
                    ? "To file"
                    : d.row.checked
                      ? "Filed"
                      : d.row.byItself
                        ? "Filed itself, not looked at yet"
                        : "Filed without checking"}
              </span>
              {d.row.locked && <Icon name="lock" size={14} />}
            </div>
            <DateField
              value={slip.date}
              set={(date) => put({ date })}
              guess={g("date")}
              monthFirst={monthFirst}
              onLook={() => look("date")}
            />
            <Line label="From" k="S" f="sender" guess={g("sender")} onLook={look}>
              <Suggest
                label="From"
                data-field="sender"
                className="line-input"
                data-guess={!!g("sender")}
                value={slip.sender ?? ""}
                set={(sender) => put({ sender: sender || null })}
                items={senders}
                placeholder="Who sent it?"
              />
            </Line>
            <Line label="Type" k="T" f="kind" guess={g("kind")} onLook={look}>
              <Suggest
                label="Type"
                data-field="kind"
                className="line-input"
                data-guess={!!g("kind")}
                value={slip.kind ?? ""}
                set={(kind) => put({ kind: kind || null })}
                items={kinds}
                placeholder="Bill, letter, receipt…"
              />
            </Line>
            <Line label="Title" k="N" f="title" guess={g("title")} onLook={look}>
              <input
                aria-label="Title"
                data-field="title"
                className="line-input"
                data-guess={!!g("title")}
                value={slip.title ?? ""}
                onChange={(e) => put({ title: e.target.value || null })}
                placeholder="Optional"
                spellCheck={false}
              />
            </Line>
            <Line label="Amount" k="A" f="amount" guess={g("amount")} onLook={look}>
              <AmountField value={slip.amount} usual={usual} set={(amount) => put({ amount })} guess={!!g("amount")} />
            </Line>
            <Line label="Drawer" k="D" f="drawer" guess={g("drawer")} onLook={look}>
              <DrawerField name={drawerName} guess={!!g("drawer")} set={(drawer) => put({ drawer })} />
            </Line>
            <Line label="Tags" k="G" f="tags" guess={null} onLook={look}>
              <Tags tags={slip.tags} set={(tags) => put({ tags })} />
            </Line>
            <Reminders d={d} slip={slip} put={put} monthFirst={monthFirst} />
            <label className="mt-2 block">
              <span className="soft text-xs">Note</span>
              <textarea
                aria-label="Note"
                rows={slip.notes ? Math.min(6, slip.notes.split("\n").length + 1) : 1}
                className="line-input !h-auto resize-none !leading-5"
                value={slip.notes}
                onChange={(e) => put({ notes: e.target.value })}
              />
            </label>
          </div>
        </div>
        <p className="mt-2.5 min-h-10 px-1 text-xs" aria-live="polite">
          {why ? (
            <>
              <b className="text-maybe">{sureWord(why.sure).replace(/^./, (c) => c.toUpperCase())}.</b> {why.why}{" "}
              {why.rule !== null && (
                <button type="button" className="link" onMouseDown={(e) => e.preventDefault()} onClick={() => app().go({ at: "rules" })}>
                  See the rule
                </button>
              )}
            </>
          ) : inbox && !d.facts.checked.includes("date") && d.row.sender ? (
            <span className="soft">Dotted lines are suggestions. Point at one to see where it was read.</span>
          ) : null}
        </p>
        {d.twins.length > 0 && !aside && (
          <p className="mb-2 border-maybe border-l-3 py-1 pl-2.5 text-xs">
            Looks like {d.twins.length === 1 ? "a paper" : `${d.twins.length} papers`} you already have:{" "}
            <button type="button" className="link" onClick={() => void attempt(ipc.reveal({ id: d.twins[0]?.[0] ?? id }))}>
              {d.twins[0]?.[1]}
            </button>
          </p>
        )}
        {!inbox && <Retention d={d} overview={overview} />}
        <About d={d} />
      </div>
      <footer className="flex flex-none items-center gap-2 border-line border-t px-4 py-2.5">
        {aside ? (
          <Button look="ink" className="flex-1" onClick={() => void bringBack([id])}>
            Bring back
          </Button>
        ) : (
          <>
            {!inbox && dirty && (
              <Button look="bare" onClick={() => app().draft(id, null)}>
                Discard changes
              </Button>
            )}
            {inbox && (
              <Button onClick={() => void setAside([id])} title="Delete">
                Set aside
              </Button>
            )}
            <Button
              look={inbox || dirty ? "ink" : "plain"}
              className="min-w-0 flex-1"
              disabled={busy || (!inbox && !dirty && d.row.checked)}
              onClick={() => void file()}
            >
              <span className="truncate">
                {inbox
                  ? drawerName
                    ? `File in ${drawerName}`
                    : "File it"
                  : dirty
                    ? "Save changes"
                    : d.row.checked
                      ? "Filed"
                      : "This is right"}
              </span>
              {(inbox || dirty) && <span className="key !border-current !text-current opacity-80">Enter</span>}
            </Button>
          </>
        )}
      </footer>
    </>
  );
}

function focusField(f: string) {
  const el = document.querySelector<HTMLInputElement>(`[data-slip] [data-field="${f}"]`);
  el?.focus();
  el?.select?.();
}

function Line({
  label,
  k,
  f,
  guess,
  onLook,
  children,
}: {
  label: string;
  k: string;
  f: Field;
  guess: { sure: number } | null;
  onLook: (f: Field) => void;
  children: ReactNode;
}) {
  return (
    <div className="group mt-1.5" onFocus={() => onLook(f)} onPointerEnter={() => guess && onLook(f)}>
      <div className="flex items-baseline justify-between text-xs">
        <span className="soft">{label}</span>
        {guess && guess.sure < LIKELY ? <span className="text-maybe">{sureWord(guess.sure)}</span> : null}
        <span className="key order-first mr-1.5 !hidden !border-b !px-1 !text-[10px] !leading-[13px] group-hover:!inline-block">{k}</span>
      </div>
      {children}
    </div>
  );
}

/** Shows a written-out date; while typing, whatever was typed. */
function useTyped<T>(value: T, show: (v: T) => string, read: (s: string) => T | undefined, set: (v: T) => void) {
  const [text, setText] = useState<string | null>(null);
  const bad = text !== null && read(text) === undefined;
  return {
    value: text ?? show(value),
    bad,
    props: {
      onChange: (e: React.ChangeEvent<HTMLInputElement>) => setText(e.target.value),
      onBlur: () => {
        if (text === null) return;
        const v = read(text);
        if (v !== undefined) {
          set(v);
          setText(null);
        }
      },
    },
  };
}

function DateField({
  value,
  set,
  guess,
  monthFirst,
  onLook,
}: {
  value: string | null;
  set: (v: string | null) => void;
  guess: { sure: number } | null;
  monthFirst: boolean;
  onLook: () => void;
}) {
  const t = useTyped<string | null>(
    value,
    (v) => day(v),
    (s) => (s.trim() ? (readDate(s, monthFirst) ?? undefined) : null),
    set,
  );
  return (
    <div className="mb-2 text-center" onFocus={onLook} onPointerEnter={() => guess && onLook()}>
      <input
        aria-label="Date on the document"
        aria-invalid={t.bad}
        data-field="date"
        data-guess={!!guess}
        className="stamp -rotate-1 h-10 w-[178px]"
        placeholder="Date on the paper"
        spellCheck={false}
        value={t.value}
        onFocus={(e) => e.target.select()}
        {...t.props}
      />
      <span className={clsx("block h-4 text-xs", t.bad ? "font-bold text-maybe" : "text-maybe")}>
        {t.bad ? "Not a date. Try 14 Dec 2026." : guess && guess.sure < LIKELY ? sureWord(guess.sure) : ""}
      </span>
    </div>
  );
}

function AmountField({
  value,
  usual,
  set,
  guess,
}: {
  value: Slip["amount"];
  usual: string;
  set: (v: Slip["amount"]) => void;
  guess: boolean;
}) {
  const cur = value?.currency || usual;
  const t = useTyped<Slip["amount"]>(
    value,
    (v) => (v ? plainAmount(v.minor) : ""),
    (s) => {
      if (!s.trim()) return null;
      const n = readAmount(s);
      return n === null ? undefined : { minor: n, currency: cur };
    },
    set,
  );
  return (
    <div className="flex items-end gap-2">
      <input
        aria-label="Amount"
        aria-invalid={t.bad}
        data-field="amount"
        data-guess={guess}
        inputMode="decimal"
        className="line-input flex-1"
        placeholder="None"
        value={t.value}
        {...t.props}
      />
      <select
        aria-label="Currency"
        className="line-input !w-[62px] flex-none"
        value={cur}
        onChange={(e) => value && set({ ...value, currency: e.target.value })}
      >
        {[...new Set([cur, ...CURRENCIES])].map((c) => (
          <option key={c}>{c}</option>
        ))}
      </select>
    </div>
  );
}

function DrawerField({ name, set, guess }: { name: string; set: (id: number | null) => void; guess: boolean }) {
  const drawers = useDrawers().data ?? [];
  const [text, setText] = useState<string | null>(null);
  const match = (s: string) => drawers.find((d) => d.name.toLowerCase() === s.trim().toLowerCase());
  const typed = text ?? name;
  const unknown = !!text?.trim() && !match(text);
  const settle = (s: string) => {
    const d = match(s) ?? (s.trim() ? drawers.filter((x) => x.name.toLowerCase().startsWith(s.trim().toLowerCase())).at(0) : undefined);
    if (d) {
      if (!d.open) app().set({ panel: { is: "unlock", id: d.id } });
      set(d.id);
      setText(null);
    } else if (!s.trim()) {
      set(null);
      setText(null);
    }
  };
  return (
    <>
      <Suggest
        label="Drawer"
        data-field="drawer"
        data-guess={guess}
        className="line-input"
        placeholder="Where does it belong?"
        value={typed}
        set={setText}
        items={drawers.map((d) => d.name)}
        strict
        onPick={settle}
        onBlur={() => text !== null && settle(text)}
        onFocus={(e) => e.target.select()}
      />
      {unknown && !drawers.some((x) => x.name.toLowerCase().startsWith(typed.trim().toLowerCase())) && (
        <button
          type="button"
          className="link mt-1 text-xs"
          onClick={() =>
            void attempt(ipc.addDrawer({ name: typed })).then((id) => {
              if (!id) return;
              refresh();
              set(id);
              setTimeout(() => setText(null), 120);
            })
          }
        >
          Make a new drawer called “{typed.trim()}”
        </button>
      )}
    </>
  );
}

function Tags({ tags, set }: { tags: string[]; set: (t: string[]) => void }) {
  const known = (useKnown("tag").data ?? []).map((x) => x[0]);
  const [text, setText] = useState("");
  const add = (s: string) => {
    const t = s.trim().replace(/,$/, "");
    if (t && !tags.some((x) => x.toLowerCase() === t.toLowerCase())) set([...tags, t]);
    setText("");
  };
  return (
    <div className="flex flex-wrap items-center gap-1 pt-0.5">
      {tags.map((t) => (
        <span key={t} className="typed flex max-w-full items-center border border-ink/40 pl-1.5 !text-[13px]">
          <span className="truncate">{t}</span>
          <button
            type="button"
            aria-label={`Remove the tag ${t}`}
            className="grid size-5 place-items-center"
            onClick={() => set(tags.filter((x) => x !== t))}
          >
            <Icon name="close" size={10} />
          </button>
        </span>
      ))}
      <div className="min-w-20 flex-1">
        <Suggest
          label="Add a tag"
          data-field="tags"
          className="line-input"
          placeholder={tags.length ? "" : "Add a tag"}
          value={text}
          set={setText}
          items={known.filter((k) => !tags.includes(k))}
          onPick={add}
          onBlur={() => add(text)}
          onKeyDown={(e) => {
            if ((e.key === "Enter" || e.key === ",") && text.trim() && !cmd(e)) {
              e.preventDefault();
              add(text);
            } else if (e.key === "Backspace" && !text && tags.length) set(tags.slice(0, -1));
          }}
        />
      </div>
    </div>
  );
}

const LEADS: [string, string][] = [
  ["0", "on the day"],
  ["3", "3 days before"],
  ["7", "a week before"],
  ["14", "2 weeks before"],
  ["30", "a month before"],
  ["60", "2 months before"],
  ["90", "3 months before"],
];

function Reminders({ d, slip, put, monthFirst }: { d: Detail; slip: Slip; put: (p: Partial<Slip>) => void; monthFirst: boolean }) {
  const list = slip.reminders;
  const change = (i: number, p: Partial<Slip["reminders"][number]>) =>
    put({ reminders: list.map((r, k) => (k === i ? { ...r, ...p } : r)) });
  const add = (kind: string) => {
    const from = slip.date && kind !== "payment" ? slip.date : null;
    const y = from ? `${Number(from.slice(0, 4)) + 1}${from.slice(4)}` : null;
    put({
      reminders: [
        ...list,
        { kind, date: y ?? new Date(Date.now() + 14 * 864e5).toISOString().slice(0, 10), lead: usualLead(kind), note: "" },
      ],
    });
  };
  return (
    <div className="mt-2.5">
      <div className="flex items-center justify-between">
        <span className="soft text-xs">Remind me</span>
        <MenuButton align="end" choices={Object.entries(REMINDERS).map(([k, t]) => ({ label: t, run: () => add(k) }))}>
          <button type="button" className="link text-xs" data-add-reminder>
            Add a date
          </button>
        </MenuButton>
      </div>
      {list.map((r, i) => {
        const g = d.facts.reminders.find((x) => x.kind === r.kind && x.guess.value === r.date && !d.facts.checked.includes("date"));
        return (
          <div
            key={`${r.kind}${i}`}
            className="mt-1.5 border-stamp border-l-2 pl-2"
            onPointerEnter={() =>
              g?.guess.at && g.guess.page !== null && app().set({ evidence: { doc: d.row.id, page: g.guess.page, at: g.guess.at } })
            }
            onPointerLeave={() => app().set({ evidence: null })}
          >
            <div className="flex items-baseline gap-2 text-xs">
              <b className="min-w-0 flex-1 truncate">{reminderName(r.kind)}</b>
              {g && g.guess.sure < LIKELY && (
                <span className="text-maybe" title={g.guess.why}>
                  {sureWord(g.guess.sure)}
                </span>
              )}
              <button
                type="button"
                aria-label={`Remove the reminder ${reminderName(r.kind)}`}
                className="grid size-6 place-items-center self-center"
                onClick={() => put({ reminders: list.filter((_, k) => k !== i) })}
              >
                <Icon name="close" size={11} />
              </button>
            </div>
            <div className="flex flex-wrap items-end gap-x-2">
              <ReminderDate value={r.date} set={(date) => change(i, { date })} monthFirst={monthFirst} guess={!!g} />
              <select
                aria-label="How early to remind"
                className="line-input !w-auto flex-none !font-sans !text-xs"
                value={String(r.lead)}
                onChange={(e) => change(i, { lead: Number(e.target.value) })}
              >
                {(LEADS.some((l) => l[0] === String(r.lead))
                  ? LEADS
                  : [...LEADS, [String(r.lead), `${r.lead} days before`] as [string, string]]
                ).map(([v, t]) => (
                  <option key={v} value={v}>
                    {t}
                  </option>
                ))}
              </select>
            </div>
          </div>
        );
      })}
    </div>
  );
}

function ReminderDate({ value, set, monthFirst, guess }: { value: string; set: (v: string) => void; monthFirst: boolean; guess: boolean }) {
  const t = useTyped<string>(
    value,
    (v) => day(v),
    (s) => readDate(s, monthFirst) ?? undefined,
    set,
  );
  return (
    <input
      aria-label="Reminder date"
      aria-invalid={t.bad}
      title={inDays(value)}
      className={clsx("line-input min-w-[112px] flex-1 !text-stamp font-bold", t.bad && "!border-maybe")}
      style={guess ? { borderBottomStyle: "dotted" } : undefined}
      value={t.value}
      {...t.props}
    />
  );
}

function Retention({ d, overview }: { d: Detail; overview: Overview }) {
  const country = overview.archive?.settings.country;
  const r = d.retention;
  if (!country) {
    return d.row.kind && ["Bill", "Invoice", "Receipt", "Tax notice", "Payslip", "Bank statement"].includes(d.row.kind) ? (
      <p className="soft mb-2 px-1 text-xs">
        How long should you keep this?{" "}
        <button type="button" className="link" onClick={() => app().go({ at: "settings", part: "keeping" })}>
          Choose your country
        </button>{" "}
        for a hint.
      </p>
    ) : null;
  }
  if (!r) return null;
  return (
    <div className="mb-2 border-line border-t px-1 pt-2 text-xs">
      <b>How long to keep it{r.until && <span className="typed ml-1.5 text-stamp !text-[13px]">until {day(r.until)}</span>}</b>
      <p className="soft mt-0.5">
        {r.text} A hint, not legal advice.{" "}
        <button type="button" className="link" onClick={() => void attempt(ipc.link({ url: r.url }))}>
          {r.source}
        </button>
        , checked {day(r.checked)}.
      </p>
    </div>
  );
}

function About({ d }: { d: Detail }) {
  const dt = "soft";
  const dd = "selectable [overflow-wrap:anywhere]";
  const [show, setShow] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  return (
    <div className="border-line border-t px-1 pt-1.5">
      <button
        type="button"
        aria-expanded={show}
        className="flex w-full items-center gap-1 py-1 font-semibold text-xs"
        onClick={() => {
          setShow(!show);
          setTimeout(() => box.current?.scrollIntoView({ block: "nearest" }));
        }}
      >
        <Icon name="right" size={13} className={clsx("transition-transform", show && "rotate-90")} />
        About this file
      </button>
      {show && (
        <div ref={box}>
          <dl className="grid grid-cols-[72px_1fr] gap-x-2 gap-y-1 pt-1 text-xs">
            <dt className={dt}>File</dt>
            <dd className={dd}>{d.path}</dd>
            <dt className={dt}>Came as</dt>
            <dd className={dd}>{d.sourcePath ?? d.row.sourceName}</dd>
            {d.keep && (
              <>
                <dt className={dt}>{d.keep.what === "email" ? "Email" : "Stack"}</dt>
                <dd className={dd}>
                  <button type="button" className="link" onClick={() => void attempt(ipc.revealKeep({ path: d.keep?.path ?? "" }))}>
                    {d.keep.name}
                  </button>
                  {d.keep.what === "stack" && (
                    <button
                      type="button"
                      className="link mt-1 block"
                      onClick={() =>
                        void attempt(ipc.unsplit({ keep: d.keep?.id ?? 0 })).then((id) => {
                          if (id) {
                            app().go({ at: "inbox" });
                            app().say("The stack is whole again and back in the inbox. Its parts were set aside.");
                            refresh();
                          }
                        })
                      }
                    >
                      Put the stack back together
                    </button>
                  )}
                </dd>
              </>
            )}
            <dt className={dt}>Size</dt>
            <dd>
              {size(d.bytes)}, {count(d.row.pages, "page")}
            </dd>
            <dt className={dt}>SHA-256</dt>
            <dd className={dd}>{d.sha256}</dd>
            {d.bundles.length > 0 && (
              <>
                <dt className={dt}>Bundles</dt>
                <dd>{d.bundles.map((b) => b[1]).join(", ")}</dd>
              </>
            )}
            <dt className={dt}>History</dt>
            <dd>
              {d.events.map(([at, what], i) => (
                <div key={i}>
                  {day(new Date(at * 1000).toISOString().slice(0, 10))}: {what}
                </div>
              ))}
            </dd>
          </dl>
        </div>
      )}
    </div>
  );
}
