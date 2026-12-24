// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { type CSSProperties, useEffect, useState } from "react";
import { arrived } from "@/app/queries";
import { attempt, useApp } from "@/app/store";
import { Button, Select } from "@/components/ui";
import { CURRENCIES } from "@/lib/format";
import { ipc, type Overview } from "@/lib/ipc";
import { open } from "@/lib/pick";

const HOME: Record<string, string> = { GB: "GBP", US: "USD", CA: "CAD", DE: "EUR", FR: "EUR" };
const region = () => new Intl.Locale(navigator.language).region ?? "";
const own = () => navigator.language.slice(0, 2);
const CODES: Record<string, string> = { en: "eng", de: "deu", fr: "fra", es: "spa", it: "ita", nl: "nld", pt: "por", pl: "pol" };

/** First run: one screen, one decision, and a way to try it without deciding anything. */
export function Welcome({ overview }: { overview: Overview }) {
  const [path, setPath] = useState(overview.prefs.ownArchive ?? overview.suggestion);
  const [langs, setLangs] = useState<string[]>([...new Set([CODES[own()] ?? "eng", "eng"])]);
  const [currency, setCurrency] = useState(HOME[region()] ?? "EUR");
  const [busy, setBusy] = useState(false);
  const lost = overview.prefs.ownArchive;
  const start = async () => {
    setBusy(true);
    const o = await attempt(ipc.openArchive({ path }));
    if (o) {
      if (!o.archive?.settings.languages) {
        await attempt(ipc.setSetting({ key: "languages", value: langs.join() }));
        await attempt(ipc.setSetting({ key: "currency", value: currency }));
        if (region() === "US") await attempt(ipc.setSetting({ key: "monthFirst", value: "1" }));
      }
      // With the languages and the currency chosen above.
      arrived(await ipc.overview());
    }
    setBusy(false);
  };
  const sample = async () => {
    setBusy(true);
    const o = await attempt(ipc.openSample({ fresh: true }));
    if (o) arrived(o);
    setBusy(false);
  };
  return (
    <main className="flex min-h-0 flex-1 overflow-y-auto bg-shelf">
      <Cabinet />
      <div className="m-auto w-full max-w-[560px] px-10 py-8">
        <h1 className="!text-[27px] !leading-tight">
          {lost ? "Your archive is not where it was" : "Your papers, put away once and watched from then on"}
        </h1>
        <p className="mt-3 max-w-[52ch] text-base text-pretty">
          {lost
            ? "The folder below cannot be opened. If it is on another drive, connect it and try again. Otherwise choose where it is now."
            : "Filewren reads your letters, receipts and PDFs on this computer, files them in ordinary folders and finds any of them by a word. It also tells you when one is missing, costs more, or is about to renew."}
        </p>
        <div className="mt-6 border-line border-t pt-4">
          <span className="soft text-xs">Your archive will live here</span>
          <div className="mt-1 flex items-center gap-2">
            <span className="typed selectable min-w-0 flex-1 [overflow-wrap:anywhere]">{path}</span>
            <Button
              onClick={() =>
                void open({ directory: true, title: "Folder for your archive" }).then((p) => typeof p === "string" && setPath(p))
              }
            >
              Change…
            </Button>
          </div>
        </div>
        {!lost && (
          <div className="mt-4 border-line border-t pt-4">
            <span className="soft text-xs">Languages of your papers. Fewer is faster and more exact.</span>
            <div className="mt-2 flex flex-wrap gap-x-4 gap-y-1.5">
              {overview.languages.map((l) => (
                <label key={l.code} className="flex min-h-6 items-center gap-1.5">
                  <input
                    type="checkbox"
                    className="size-3.5 accent-(--ink)"
                    checked={langs.includes(l.code)}
                    onChange={() =>
                      setLangs((v) => (v.includes(l.code) ? (v.length > 1 ? v.filter((x) => x !== l.code) : v) : [...v, l.code]))
                    }
                  />
                  {l.name}
                </label>
              ))}
            </div>
            <div className="mt-3 flex items-center gap-2">
              <span className="soft text-xs">Your currency</span>
              <Select label="Your currency" value={currency} set={setCurrency} options={CURRENCIES.map((c) => [c, c])} />
            </div>
          </div>
        )}
        <div className="mt-6 flex flex-wrap items-center gap-3">
          <Button look="ink" className="!h-9 !px-5" disabled={busy} onClick={() => void start()}>
            {lost && path === lost ? "Try again" : "Open my archive"}
          </Button>
          <Button className="!h-9 !px-4" disabled={busy} onClick={() => void sample()}>
            Try it with sample papers
          </Button>
        </div>
        <Errors />
        <p className="soft mt-6 text-xs">Free and open source. No account. Nothing leaves this computer.</p>
      </div>
    </main>
  );
}

function Errors() {
  const last = useApp((s) => s.notices.at(-1));
  // Unlike the messages in the bureau, this one stays: nothing else works until it is solved.
  const [n, setN] = useState(last);
  useEffect(() => {
    if (last) setN(last);
  }, [last]);
  return n ? (
    <p role="alert" className="mt-4 border-maybe border-l-3 pl-3">
      <b>{n.text}</b> {n.hint}
    </p>
  ) : null;
}

/** The bureau itself, with one drawer open. */
function Cabinet() {
  const names = ["Household", "Money", "Tax", "Insurance", "Health", "Car", "Work", "Warranties", "Family", "Other", "School", "Garden"];
  return (
    <div
      aria-hidden="true"
      className="hidden w-[36%] max-w-[440px] flex-none flex-col justify-center border-line border-r bg-birch p-8 min-[900px]:flex"
    >
      <div className="grid grid-cols-2 gap-x-4 gap-y-4">
        {names.map((n, i) => (
          <div key={n} className="relative">
            {i === 3 && (
              <div className="slip-shadow absolute -top-9 left-7 w-[96px]">
                <div className="slip h-14 pt-3 text-center" style={{ "--cut": "14px" } as CSSProperties}>
                  <span className="stamp -rotate-3 inline-block px-1 py-0.5 !text-[11px]">14 Dec</span>
                </div>
              </div>
            )}
            <div className="drawer !h-[62px]" data-open={i === 3}>
              <span className="card">{n}</span>
              <span className="pull mx-auto mt-2" />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
