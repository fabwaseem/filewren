// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { useQuery } from "@tanstack/react-query";
import clsx from "clsx";
import { useState } from "react";
import { refresh } from "@/app/queries";
import { app, attempt, useApp } from "@/app/store";
import { Button, Empty, Icon, MenuButton } from "@/components/ui";
import { openDoc } from "@/features/reminders/Reminders";
import { count, day, label, money } from "@/lib/format";
import { type Account, type BankLine, ipc, type Look } from "@/lib/ipc";

/** Every payment beside the paper that explains it. */
export function Bank({ look }: { look: Look }) {
  const view = useApp((s) => s.view);
  const want = view.at === "lookout" ? view.doc : undefined;
  const now = look.accounts.find((a) => a.doc === want) ?? look.accounts[0];
  if (!now)
    return (
      <Empty title="Payments beside their papers" icon="bank">
        <p>
          Add a bank statement as PDF or scan and file it as “Bank statement”. Filewren reads each payment, checks that the sums add up, and
          looks for the bill, receipt or contract that belongs to it.
        </p>
      </Empty>
    );
  const gather = async () => {
    const id = await attempt(
      ipc.saveBundle({
        id: null,
        name: `Bank ${now.date.slice(0, 7)} with papers`,
        purpose: "Tax",
        query: "",
        note: `${now.sender}, ${day(now.from)} to ${day(now.to)}`,
      }),
    );
    if (id === undefined) return;
    const lines = await attempt(ipc.bankLines({ doc: now.doc }));
    if (!lines) return;
    const docs = [...new Set([now.doc, ...lines.flatMap((l) => (l.paper ? [l.paper.id] : []))])];
    await attempt(ipc.setBundle({ id, docs }));
    refresh();
    app().go({ at: "bundles", id });
    app().say(`${count(docs.length, "paper")} gathered. Save them as one PDF or a ZIP.`);
  };
  return (
    <>
      <ul aria-label="Statements" className="w-[clamp(200px,20vw,290px)] flex-none overflow-y-auto border-line border-r">
        {look.accounts.map((a) => (
          <li key={a.doc}>
            <button
              type="button"
              aria-current={a.doc === now.doc}
              className={clsx(
                "block w-full border-line border-b px-5 py-2.5 text-left hover:bg-(--hover)",
                a.doc === now.doc && "!bg-manila",
              )}
              onClick={() => app().go({ at: "lookout", part: "bank", doc: a.doc })}
            >
              <span className="flex items-baseline gap-2">
                <span className="typed flex-1 text-stamp">{day(a.date)}</span>
                {a.off !== 0 && <Icon name="attention" size={14} className="self-center text-maybe" />}
              </span>
              <span className="block truncate font-bold">{a.sender}</span>
              <span className="soft text-xs">{a.bare ? `${a.bare} of ${a.payments} without a paper` : "Every payment has its paper"}</span>
            </button>
          </li>
        ))}
      </ul>
      <One key={now.doc} a={now} gather={() => void gather()} />
    </>
  );
}

function One({ a, gather }: { a: Account; gather: () => void }) {
  const { data } = useQuery({ queryKey: ["docs", "bank", a.doc], queryFn: () => ipc.bankLines({ doc: a.doc }) });
  const [only, setOnly] = useState(false);
  const lines = (data ?? []).filter((l) => !only || (l.out && !l.paper && !l.said));
  return (
    <section aria-label={`Statement of ${day(a.date)}`} className="flex min-w-0 flex-1 flex-col">
      <header className="flex-none border-line border-b px-6 py-3.5">
        <div className="flex items-start gap-3">
          <div className="min-w-0 flex-1">
            <h2 className="!text-lg">
              {a.bare ? `${a.covered} of ${a.payments} payments have a paper` : `All ${a.payments} payments have a paper`}
            </h2>
            <Sums a={a} />
          </div>
          <Button icon="bundle" onClick={gather}>
            Bundle with papers
          </Button>
          <Button icon="file" onClick={() => openDoc({ doc: a.doc })}>
            Statement
          </Button>
        </div>
        {a.bare > 0 && (
          <label className="mt-2 inline-flex items-center gap-2">
            <input type="checkbox" className="size-3.5 accent-(--ink)" checked={only} onChange={(e) => setOnly(e.target.checked)} />
            Only what has no paper
          </label>
        )}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <table className="ledger">
          <colgroup>
            <col className="w-[132px] max-[1240px]:w-[24px]" />
            <col />
            <col className="w-[116px]" />
            <col className="w-[44%]" />
          </colgroup>
          <thead className="sr-only">
            <tr>
              <th>Date</th>
              <th>What the bank says</th>
              <th>Amount</th>
              <th>Paper</th>
            </tr>
          </thead>
          <tbody>
            {lines.map((l) => (
              <Payment key={l.key} l={l} a={a} />
            ))}
          </tbody>
        </table>
        {data && !lines.length && (
          <p className="soft p-6">{only ? "Every payment has its paper." : "No payments could be read from this statement."}</p>
        )}
      </div>
    </section>
  );
}

function Sums({ a }: { a: Account }) {
  if (a.off === 0)
    return (
      <p className="flex items-center gap-1.5 text-sure">
        <Icon name="check" size={15} />
        Read right: the payments add up to the bank's closing balance.
      </p>
    );
  return (
    <p className="flex items-center gap-1.5 text-maybe">
      <Icon name="attention" size={15} />
      {a.off === null
        ? "The statement shows no opening and closing balance, so the sums could not be checked."
        : `The payments are ${money(Math.abs(a.off), a.currency)} away from the closing balance. At least one line was misread, so compare with the statement.`}
    </p>
  );
}

function Payment({ l, a }: { l: BankLine; a: Account }) {
  const mark = (what: "" | "needless", every = false) =>
    void attempt(ipc.bankMark({ doc: a.doc, key: l.key, what, paper: null, every }).then(() => true)).then(refresh);
  const choose = () => app().set({ panel: { is: "paper", doc: a.doc, line: l } });
  const p = l.paper;
  const is = l.match.is;
  return (
    <tr>
      <td className="typed text-stamp">
        <span className="max-[1240px]:hidden">{day(l.date)}</span>
      </td>
      <td>
        <span className="typed block text-stamp min-[1241px]:hidden">{day(l.date)}</span>
        <span className="typed block [overflow-wrap:anywhere]">{l.text}</span>
      </td>
      <td className="typed text-right">
        {l.out ? "" : "+"}
        {money(l.minor, a.currency)}
      </td>
      <td>
        <div className="flex items-center gap-2">
          {p ? (
            <>
              <Icon
                name={is === "differs" ? "attention" : "check"}
                size={15}
                className={clsx("flex-none", is === "paper" ? "text-sure" : "text-maybe")}
              />
              <button type="button" className="min-w-0 flex-1 truncate text-left hover:underline" onClick={() => openDoc({ doc: p.id })}>
                <b>{label({ ...p, sourceName: "" }).main}</b>
                <span className="soft">
                  , {p.title ?? p.kind}, {day(p.date)}
                </span>
                {is === "differs" && <span className="block text-maybe">says {money(p.amount ?? 0, a.currency)}</span>}
                {is === "perhaps" && <span className="block text-maybe">same amount, but another name</span>}
              </button>
            </>
          ) : l.said === "needless" ? (
            <span className="soft flex-1">No paper needed</span>
          ) : l.out ? (
            <button type="button" className="missing-paper flex-1" onClick={choose}>
              No paper found. Choose one…
            </button>
          ) : (
            <span className="soft flex-1">Money in</span>
          )}
          <MenuButton
            align="end"
            choices={[
              { label: p ? "Choose another paper…" : "Choose its paper…", icon: "search", run: choose },
              ...(l.said || p ? [] : [{ label: "No paper needed", icon: "check" as const, run: () => mark("needless") }]),
              ...(l.said || p
                ? []
                : [
                    {
                      label: "Never for this payee",
                      icon: "hide" as const,
                      note: "Cash, transfers, small shops",
                      run: () => mark("needless", true),
                    },
                  ]),
              ...(l.said ? [{ label: "Let Filewren look again", icon: "undo" as const, run: () => mark("") }] : []),
            ]}
          >
            <button type="button" className="icon-btn" aria-label={`More for ${l.text}`}>
              <Icon name="more" />
            </button>
          </MenuButton>
        </div>
      </td>
    </tr>
  );
}
