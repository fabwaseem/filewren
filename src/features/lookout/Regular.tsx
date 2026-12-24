// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import clsx from "clsx";
import { useSyncExternalStore } from "react";
import { refresh } from "@/app/queries";
import { app, attempt } from "@/app/store";
import { Empty, IconButton, MenuButton } from "@/components/ui";
import { openDoc } from "@/features/reminders/Reminders";
import { day, money, monthName } from "@/lib/format";
import { type Finding, ipc, type Look, type Series } from "@/lib/ipc";
import { months, often, seriesName } from "./say";

/** Two years where there is room; fewer months, not thinner tabs, on a small window. */
const small = window.matchMedia("(max-width: 1240px)");
const useSpan = () =>
  useSyncExternalStore(
    (f) => {
      small.addEventListener("change", f);
      return () => small.removeEventListener("change", f);
    },
    () => (small.matches ? 15 : 24),
  );
const back = (iso: string, n: number) => {
  const t = Number(iso.slice(0, 4)) * 12 + Number(iso.slice(5, 7)) - 1 - n;
  return `${Math.floor(t / 12)}-${String((t % 12) + 1).padStart(2, "0")}-01`;
};

/** Everything that comes regularly, as rows of index tabs over the last two years. A gap is a missing paper. */
export function Regular({ look }: { look: Look }) {
  if (!look.series.length)
    return (
      <Empty title="No rhythm yet" icon="lookout">
        <p>
          Three monthly or quarterly papers from the same sender are enough, or two yearly ones. From then on Filewren knows when the next
          is due, and shows a gap when one does not come.
        </p>
      </Empty>
    );
  const running = look.series.filter((s) => !s.ended && !s.off);
  const rest = look.series.filter((s) => s.ended || s.off);
  // Pay is regular, too, but it is not a cost.
  const costs = running.filter((s) => s.kind !== "Payslip" && s.kind !== "Bank statement" && s.year !== null);
  const total = new Map<string, number>();
  for (const s of costs) total.set(s.currency, (total.get(s.currency) ?? 0) + (s.year ?? 0));
  return (
    <div className="min-w-0 flex-1 overflow-y-auto px-6 pt-5 pb-10">
      <div className="max-w-[1500px]">
        {costs.length > 1 && (
          <p className="mb-5 text-base">
            {costs.length} regular bills come to{" "}
            <b className="typed !font-bold !text-lg">{[...total].map(([c, m]) => money(m, c)).join(" and ")}</b> over their last full year.
          </p>
        )}
        <Months day={look.day} />
        <ul>
          {running.map((s) => (
            <Line key={s.key} s={s} day={look.day} />
          ))}
        </ul>
        {rest.length > 0 && (
          <>
            <h2 className="mt-8 mb-1 !text-sm">Ended, or not watched</h2>
            <ul className="opacity-75">
              {rest.map((s) => (
                <Line key={s.key} s={s} day={look.day} />
              ))}
            </ul>
          </>
        )}
        <Legend />
      </div>
    </div>
  );
}

const GRID = "grid grid-cols-[clamp(150px,16vw,230px)_minmax(0,1fr)_96px_30px] items-center gap-x-4";

function Months({ day: today }: { day: string }) {
  const span = useSpan();
  const first = back(today, span - 2);
  return (
    <div className={clsx(GRID, "soft text-xs")} aria-hidden="true">
      <span />
      <span className="relative block h-5">
        {Array.from({ length: span }, (_, i) => back(first, -i)).map((m, i) =>
          m.slice(5, 7) === "01" || i === 0 ? (
            <span key={m} className="absolute" style={{ left: `${(i / span) * 100}%` }}>
              {m.slice(5, 7) === "01" ? m.slice(0, 4) : monthName(m).slice(0, 3)}
            </span>
          ) : null,
        )}
      </span>
      <span className="text-right">a year</span>
    </div>
  );
}

function Line({ s, day: today }: { s: Series; day: string }) {
  const span = useSpan();
  const watch = () => void attempt(ipc.mind({ key: s.key, what: s.off ? "" : "off", until: null }).then(() => true)).then(refresh);
  const change = s.year !== null && s.yearBefore ? s.year - s.yearBefore : null;
  return (
    <li className={clsx(GRID, "border-line border-t py-2.5")}>
      <span className="min-w-0">
        <button
          type="button"
          className="block w-full truncate text-left font-bold hover:underline"
          onClick={() => app().search(`from:"${s.sender}"`)}
        >
          {s.sender}
        </button>
        <span className="soft block truncate text-xs">
          {seriesName(s)}, {s.ended ? "seems to have ended" : often(s.every)}
        </span>
      </span>
      <Rail s={s} day={today} span={span} />
      <span className="text-right">
        <span className="typed block">{s.year !== null && s.year > 0 && money(s.year, s.currency)}</span>
        {change !== null && Math.abs(change) > 100 && s.kind !== "Bank statement" && (
          <span className={clsx("block text-xs", change > 0 && s.kind !== "Payslip" ? "font-semibold text-maybe" : "soft")}>
            {change > 0 ? "up" : "down"} {money(Math.abs(change), s.currency)}
          </span>
        )}
      </span>
      <MenuButton
        align="end"
        choices={[
          {
            label: s.off ? "Watch it again" : "Stop watching this",
            icon: s.off ? "eye" : "hide",
            note: s.off ? undefined : "No more questions about gaps or prices",
            run: watch,
          },
          { label: "Show its papers", icon: "search", run: () => app().search(`from:"${s.sender}"`) },
        ]}
      >
        <IconButton icon="more" label={`More for ${s.sender}, ${seriesName(s)}`} />
      </MenuButton>
    </li>
  );
}

/** One row of index tabs. Filled: it is here. Dashed and open: it is missing. Dotted: expected. */
export function Rail({ s, day: today, span, mark, labels }: { s: Series; day: string; span: number; mark?: Finding; labels?: boolean }) {
  const first = back(today, span - 2);
  // Papers stand in their month, so a statement of the 31st is not taken for the next one.
  const x = (iso: string) => (months(first, iso) / span) * 100;
  const now = ((months(first, today) + Number(today.slice(8, 10)) / 31) / span) * 100;
  const wide = 100 / span;
  const slots = s.slots.filter((t) => t.date >= first);
  const rail = (
    <ol className="rail" aria-label={`${s.sender}, ${seriesName(s)}, ${often(s.every)}`}>
      <span className="rail-now" style={{ left: `${now}%` }} aria-hidden="true" />
      {slots.map((t) => {
        const doc = t.docs[t.docs.length - 1];
        const style = { left: `${x(t.date)}%`, width: `${wide}%` };
        const hot = mark && (doc === undefined ? mark.date === t.date : mark.docs.includes(doc) && mark.what === "rise");
        if (doc === undefined)
          return (
            <li key={t.date} className="rail-tab" data-is="gap" data-hot={!!hot} style={style} title={`Missing: around ${day(t.date)}`}>
              <span className="sr-only">Missing, around {day(t.date)}</span>
              <span aria-hidden="true">?</span>
            </li>
          );
        const text = `${day(t.date)}${t.amount ? `, ${money(t.amount, s.currency)}` : ""}`;
        return (
          <li key={t.date} className="contents">
            <button
              type="button"
              className="rail-tab"
              data-is="here"
              data-hot={!!hot}
              style={style}
              title={text}
              aria-label={`${text}. Open`}
              onClick={() => openDoc({ doc })}
            />
          </li>
        );
      })}
      {!s.ended && !s.off && x(s.next) < 100 - wide / 2 && (
        <li
          className="rail-tab"
          data-is={s.late ? "late" : "next"}
          style={{ left: `${x(s.next)}%`, width: `${wide}%` }}
          title={`${s.late ? "Was expected" : "Expected"} around ${day(s.next)}`}
        >
          <span className="sr-only">
            {s.late ? "Was expected" : "Expected"} around {day(s.next)}
          </span>
          {s.late && <span aria-hidden="true">?</span>}
        </li>
      )}
    </ol>
  );
  if (!labels) return rail;
  const step = span > 12 ? 3 : 1;
  return (
    <div>
      {rail}
      <div className="rail-months" aria-hidden="true">
        {Array.from({ length: Math.ceil(span / step) }, (_, i) => back(first, -i * step)).map((m, i) => (
          <span key={m} style={{ left: `${((i * step) / span) * 100}%` }}>
            {m.slice(5, 7) === "01" ? m.slice(0, 4) : monthName(m).slice(0, 3)}
          </span>
        ))}
      </div>
    </div>
  );
}

function Legend() {
  return (
    <p className="soft mt-6 flex flex-wrap items-center gap-x-5 gap-y-1 text-xs" aria-hidden="true">
      {(
        [
          ["here", "in the archive"],
          ["gap", "missing"],
          ["next", "expected"],
        ] as const
      ).map(([is, text]) => (
        <span key={is} className="flex items-center gap-1.5">
          <span className="rail-tab !relative !w-5" data-is={is}>
            {is === "gap" && "?"}
          </span>
          {text}
        </span>
      ))}
    </p>
  );
}
