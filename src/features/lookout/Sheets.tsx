// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { useQuery } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { client, refresh, useFound, useOverview } from "@/app/queries";
import { app, attempt } from "@/app/store";
import { Button, Select, Sheet } from "@/components/ui";
import { day, label, money } from "@/lib/format";
import { type BankLine, type Finding, ipc, type LetterFill } from "@/lib/ipc";
import { save } from "@/lib/pick";
import { keyNames } from "@/lib/system";
import { mind } from "./Lookout";

const close = () => app().set({ panel: null });

/** A first draft that the person finishes. Nothing is ever sent from here. */
export function Letter({ fill, finding }: { fill: Omit<LetterFill, "from" | "language">; finding: Finding }) {
  const o = useOverview().data;
  const set = o?.archive?.settings ?? {};
  const [language, setLanguage] = useState(() => ({ DE: "deu", FR: "fra" })[set.country ?? ""] ?? "eng");
  const [from, setFrom] = useState(set.address ?? "");
  const [text, setText] = useState("");
  const [title, setTitle] = useState("Letter");
  const own = useRef(false);
  useEffect(() => {
    let on = true;
    const t = setTimeout(() => {
      void attempt(ipc.draftLetter({ fill: { ...fill, language, from } })).then((d) => {
        // What somebody has typed is never written over.
        if (!d || !on || own.current) return;
        setText(d.text);
        setTitle(d.subject);
      });
    }, 120);
    return () => {
      on = false;
      clearTimeout(t);
    };
  }, [fill, language, from]);
  const keep = () => {
    if (from.trim() !== (set.address ?? ""))
      void attempt(ipc.setSetting({ key: "address", value: from.trim() })).then(() => client.invalidateQueries({ queryKey: ["overview"] }));
  };
  const finish = (what: string) => {
    keep();
    close();
    const later = new Date(Date.now() + 14 * 864e5).toISOString().slice(0, 10);
    app().say(`${what} Send it yourself, then ask me again in two weeks?`, {
      stay: true,
      action: { label: "Ask in two weeks", run: () => void mind(finding, "later", later) },
    });
  };
  const pdf = async () => {
    const name = title
      .replace(/[\\/:*?"<>|]/g, " ")
      .replace(/\s+/g, " ")
      .trim();
    const path = await save({ defaultPath: `${name}.pdf`, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    if (path && (await attempt(ipc.saveLetter({ text, path }).then(() => true)))) finish("Letter saved.");
  };
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      finish("Letter copied.");
    } catch {
      app().say("The text could not be copied.", {
        bad: true,
        hint: `Select the text and press ${keyNames("Ctrl C")}, or save it as a PDF.`,
      });
    }
  };
  const again = () => {
    own.current = false;
    void ipc.draftLetter({ fill: { ...fill, language, from } }).then((d) => setText(d.text));
  };
  return (
    <Sheet
      open
      onClose={close}
      title={fill.about === "cancel" ? "Give notice" : fill.about === "ask" ? "Ask for a copy" : "Query a payment"}
      width={680}
      footer={
        <>
          <span className="soft mr-auto self-center text-xs">Filewren does not send anything.</span>
          <Button icon="copy" onClick={() => void copy()} disabled={!text.trim()}>
            Copy text
          </Button>
          <Button look="ink" icon="save" onClick={() => void pdf()} disabled={!text.trim()}>
            Save as PDF…
          </Button>
        </>
      }
    >
      <div className="flex gap-4 pt-2">
        <label className="flex-1">
          <span className="soft text-xs">Your name and address, remembered for the next letter</span>
          <textarea className="field mt-1 w-full" rows={3} value={from} onChange={(e) => setFrom(e.target.value)} onBlur={keep} />
        </label>
        <div className="flex-none">
          <span className="soft block text-xs">Language</span>
          <Select
            label="Language of the letter"
            className="mt-1"
            value={language}
            set={(l) => {
              own.current = false;
              setLanguage(l);
            }}
            options={o?.letterLanguages ?? [["eng", "English"]]}
          />
        </div>
      </div>
      <textarea
        aria-label="The letter"
        className="typed field mt-3 w-full resize-none !px-6 !py-5 leading-[1.45]"
        rows={17}
        value={text}
        onChange={(e) => {
          own.current = true;
          setText(e.target.value);
        }}
      />
      {own.current && (
        <button type="button" className="link text-xs" onClick={again}>
          Start again from the draft
        </button>
      )}
    </Sheet>
  );
}

/** Pick the paper that belongs to a payment. Starts with papers of the same amount. */
export function ChoosePaper({ doc, line }: { doc: number; line: BankLine }) {
  const [text, setText] = useState("");
  const value = (line.minor / 100).toFixed(2);
  const query = text.trim() || `over:${value} under:${value}`;
  const ids =
    useFound(query, "any", text.trim() ? "best" : "date")
      .data?.ids.filter((i) => i !== doc)
      .slice(0, 30) ?? [];
  const rows =
    useQuery({ queryKey: ["docs", "rows", ids.join(), ""], queryFn: () => ipc.rows({ ids, text: "" }), enabled: ids.length > 0 }).data ??
    [];
  const take = async (id: number) => {
    if (await attempt(ipc.bankMark({ doc, key: line.key, what: "paper", paper: id, every: false }).then(() => true))) {
      close();
      refresh();
    }
  };
  return (
    <Sheet open onClose={close} title="Which paper belongs to it?" width={600}>
      <p className="mb-3 [overflow-wrap:anywhere]">
        <span className="typed text-stamp">{day(line.date)}</span> <span className="typed">{line.text}</span>,{" "}
        <span className="typed">{value}</span>
      </p>
      <input
        aria-label="Find the paper"
        className="field w-full"
        placeholder="Sender, amount or any word on the paper"
        value={text}
        onChange={(e) => setText(e.target.value)}
      />
      <p className="soft mt-3 mb-1 text-xs">
        {ids.length
          ? text.trim()
            ? "Found"
            : "Papers with the same amount"
          : text.trim()
            ? "Nothing found"
            : "No paper has this amount. Type a word from it."}
      </p>
      <ul className="h-64 overflow-y-auto">
        {ids.length > 0 &&
          rows.map((r) => {
            const l = label(r);
            return (
              <li key={r.id}>
                <button
                  type="button"
                  className="flex h-11 w-full items-center gap-3 border-line border-t px-1 text-left hover:bg-(--hover)"
                  onClick={() => void take(r.id)}
                >
                  <span className="typed w-[104px] flex-none text-stamp">{day(r.date)}</span>
                  <span className="min-w-0 flex-1 truncate">
                    <b>{l.main}</b>
                    {l.sub && `, ${l.sub}`}
                  </span>
                  <span className="typed">{r.amount !== null && money(r.amount, r.currency)}</span>
                </button>
              </li>
            );
          })}
      </ul>
    </Sheet>
  );
}
