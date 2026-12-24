// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { job } from "@/app/actions";
import { client, refresh, switchArchive } from "@/app/queries";
import { app, attempt, useApp } from "@/app/store";
import { Button, Icon, IconButton, Select, Toggle } from "@/components/ui";
import { leaveSample } from "@/features/bureau/Bureau";
import { CURRENCIES, count, day } from "@/lib/format";
import { ipc, type Overview, type Report } from "@/lib/ipc";
import { open } from "@/lib/pick";

const again = () => void client.invalidateQueries({ queryKey: ["overview"] });

export function Settings({ overview: o }: { overview: Overview }) {
  const set = o.archive?.settings ?? {};
  const put = (key: string, value: string) => {
    // The control moves at once. If saving fails, the message says so and the stored value comes back.
    client.setQueryData<Overview>(["overview"], (v) =>
      v?.archive ? { ...v, archive: { ...v.archive, settings: { ...v.archive.settings, [key]: value } } } : v,
    );
    void attempt(ipc.setSetting({ key, value })).then(again);
  };
  const langs = (set.languages ?? "eng").split(",");
  const watched = useQuery({ queryKey: ["docs", "watched"], queryFn: ipc.watched }).data ?? [];
  const [mine, setMine] = useState(set.mine ?? "");
  const [address, setAddress] = useState(set.address ?? "");
  const [report, setReport] = useState<Report | null>(null);
  const view = useApp((s) => s.view);
  const part = view.at === "settings" ? view.part : undefined;
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (part) document.getElementById(`set-${part}`)?.scrollIntoView();
  }, [part]);
  const sample = o.archive?.sample;
  const reload = () => {
    refresh();
    void client.invalidateQueries({ queryKey: ["docs", "watched"] });
  };
  return (
    <section aria-label="Settings" className="flex min-h-0 flex-1 flex-col">
      <header className="flex h-12 flex-none items-center border-line border-b px-6">
        <h1 className="!text-lg">Settings</h1>
      </header>
      <div ref={box} className="min-h-0 flex-1 overflow-y-auto px-6 pb-16">
        <div className="max-w-3xl">
          <Part id="look" title="Appearance">
            <Row name="Light or dark">
              <Select
                label="Light or dark"
                value={o.prefs.theme}
                set={(theme) => void attempt(ipc.setTheme({ theme })).then(again)}
                options={[
                  ["", "Same as the system"],
                  ["light", "Light"],
                  ["dark", "Dark"],
                ]}
              />
            </Row>
          </Part>

          <Part id="reading" title="Reading">
            <Row name="Languages of your papers" note="Reading happens on this computer. Fewer languages make it faster and more exact.">
              <div className="grid grid-cols-2 gap-x-5 gap-y-1">
                {o.languages.map((l) => (
                  <label key={l.code} className="flex min-h-6 items-center gap-1.5">
                    <input
                      type="checkbox"
                      className="size-3.5 accent-(--ink)"
                      checked={langs.includes(l.code)}
                      onChange={() => {
                        const v = langs.includes(l.code) ? langs.filter((x) => x !== l.code) : [...langs, l.code];
                        if (v.length) put("languages", v.join());
                      }}
                    />
                    {l.name}
                    {!l.builtIn && <span className="soft text-xs">(Windows)</span>}
                  </label>
                ))}
              </div>
            </Row>
            <Row name="Your currency" note="Used when a paper prints an amount without one.">
              <Select
                label="Your currency"
                value={set.currency ?? "GBP"}
                set={(v) => put("currency", v)}
                options={CURRENCIES.map((c) => [c, c])}
              />
            </Row>
            <Row name="Dates like 03/04/2026" note="Only matters when both readings are possible.">
              <Select
                label="Order of dates"
                value={set.monthFirst ?? "0"}
                set={(v) => put("monthFirst", v)}
                options={[
                  ["0", "3 April"],
                  ["1", "March 4"],
                ]}
              />
            </Row>
            <Row name="Names and addresses of your own" note="One per line. Filewren then does not take you for the sender.">
              <textarea
                aria-label="Names and addresses of your own"
                className="field w-64"
                rows={3}
                value={mine}
                onChange={(e) => setMine(e.target.value)}
                onBlur={() => mine !== (set.mine ?? "") && put("mine", mine)}
              />
            </Row>
            <Row name="Your address" note="For the letters the lookout drafts. It stays on this computer.">
              <textarea
                aria-label="Your address"
                className="field w-64"
                rows={3}
                value={address}
                onChange={(e) => setAddress(e.target.value)}
                onBlur={() => address !== (set.address ?? "") && put("address", address)}
              />
            </Row>
            <Row name="Learn from corrections" note="What it learns is listed under Rules.">
              <Toggle label="Learn from corrections" on={set.learn !== "0"} set={(v) => put("learn", v ? "1" : "0")} />
            </Row>
          </Part>

          <Part id="in" title="Where papers come from">
            {watched.map((w) => (
              <Row
                key={w.id}
                name={<span className="typed [overflow-wrap:anywhere]">{w.path}</span>}
                note={
                  w.error ? (
                    <span className="font-semibold text-maybe">{w.error}</span>
                  ) : w.after === "move" ? (
                    "New files are taken in, then moved to the folder “Added to Filewren” inside it."
                  ) : (
                    "New files are copied in and stay where they are."
                  )
                }
              >
                <div className="flex items-center gap-2">
                  <Select
                    label="After taking a file in"
                    value={w.after}
                    set={(after) => void attempt(ipc.watchSet({ id: w.id, enabled: w.enabled, after })).then(reload)}
                    options={[
                      ["leave", "Leave files there"],
                      ["move", "Move them aside"],
                    ]}
                  />
                  <Toggle
                    label={`Watch ${w.path}`}
                    on={w.enabled}
                    set={(enabled) => void attempt(ipc.watchSet({ id: w.id, enabled, after: w.after })).then(reload)}
                  />
                  <IconButton
                    icon="close"
                    label="Stop watching this folder"
                    onClick={() => void attempt(ipc.watchRemove({ id: w.id })).then(reload)}
                  />
                </div>
              </Row>
            ))}
            <Row name={watched.length ? "Another folder" : "Watched folders"} note="For the folder your scanner or your browser saves to.">
              <Button onClick={() => app().set({ panel: { is: "watch" } })}>Watch a folder…</Button>
            </Row>
            <Row name="Separator sheets" note="Put one between two letters, scan the whole pile at once, and Filewren splits it.">
              <Button onClick={() => app().set({ panel: { is: "separators" } })}>Print sheets…</Button>
            </Row>
          </Part>

          <Part id="keeping" title="Keeping">
            <Row
              name="How long to keep papers"
              note="Shows a hint with its source on filed bills, receipts and tax papers. Filewren never deletes anything by itself."
            >
              <Select
                label="Country"
                value={set.country ?? ""}
                set={(v) => put("country", v)}
                options={[["", "No hints"], ...o.countries]}
              />
            </Row>
            <Row
              name="Searchable copy beside each scan"
              note="A second PDF whose words other programs can find. The original stays as it is."
            >
              <Toggle label="Searchable copy beside each scan" on={set.copies === "1"} set={(v) => put("copies", v ? "1" : "0")} />
            </Row>
            <Row name="Notifications" note="For reminders and new things on the lookout. They show no names or amounts.">
              <Toggle label="Notifications" on={o.prefs.notify} set={(on) => void attempt(ipc.setNotify({ on })).then(again)} />
            </Row>
            <Row
              name="Keep working in the background"
              note="Starts when you sign in and keeps its icon in the system tray when you close the window, so watched folders are filed and dates are not missed."
            >
              <Toggle
                label="Keep working in the background"
                on={o.prefs.background}
                set={(on) => void attempt(ipc.setBackground({ on })).then(again)}
              />
            </Row>
          </Part>

          <Part id="archive" title="Archive">
            <Row
              name={sample ? "Sample archive" : "Folder"}
              note={<span className="typed selectable [overflow-wrap:anywhere]">{o.archive?.root}</span>}
            >
              <Button onClick={() => void attempt(ipc.revealArchive())}>Show it</Button>
            </Row>
            <Row
              name="Check the archive"
              note={
                set.verified
                  ? `Last checked ${day(new Date(Number(set.verified) * 1000).toISOString().slice(0, 10))}. Compares every original with its fingerprint from the day it came in.`
                  : "Compares every original with its fingerprint from the day it came in, and finds files that were moved."
              }
            >
              <Button
                onClick={() =>
                  void job(ipc.verify()).then((r) => {
                    if (r) setReport(r);
                    again();
                  })
                }
              >
                Check now
              </Button>
            </Row>
            {report && <Checked r={report} done={() => setReport(null)} />}
            <Row
              name="Export everything"
              note="All originals in their drawers, with a list for spreadsheets. Locked drawers must be unlocked first."
            >
              <Button
                onClick={() =>
                  void open({ directory: true, title: "Export into which folder?" }).then(async (dir) => {
                    if (typeof dir !== "string") return;
                    const n = await job(ipc.exportAll({ dir }));
                    if (n !== undefined) app().say(`${count(n, "document")} exported.`);
                  })
                }
              >
                Export…
              </Button>
            </Row>
            {sample ? (
              <>
                <Row name="Your own archive" note="The sample papers stay apart from it.">
                  <Button onClick={() => void leaveSample()}>Go to my archive</Button>
                </Row>
                <Row name="Start the sample again" note="Puts the invented papers back as they were.">
                  <Button onClick={() => void switchArchive(() => ipc.openSample({ fresh: true }))}>Start again</Button>
                </Row>
              </>
            ) : (
              <>
                <Row name="Open another archive" note="Also for an archive you moved, or brought over from another computer.">
                  <Button
                    onClick={() =>
                      void open({ directory: true, title: "Which archive?" }).then(async (path) => {
                        if (typeof path === "string") await switchArchive(() => ipc.openArchive({ path }));
                      })
                    }
                  >
                    Choose…
                  </Button>
                </Row>
                <Row name="Sample papers" note="Invented letters and bills for trying things out, kept apart from yours.">
                  <Button onClick={() => void switchArchive(() => ipc.openSample({ fresh: false }))}>Open the sample</Button>
                </Row>
              </>
            )}
          </Part>

          <Part id="about" title="About">
            <Row
              name={`Filewren ${o.version}`}
              note="Filewren does not connect to the internet. The only links it opens, in your browser and when you click them, are the sources of retention hints, the source code and the maker's site."
            >
              <span />
            </Row>
            <Row name="Made by Waseem Anjum" note="Copyright © 2026 Waseem Anjum.">
              <button type="button" className="link" onClick={() => void attempt(ipc.link({ url: "https://fabwaseem.com/" }))}>
                fabwaseem.com
              </button>
            </Row>
            <Row name="Free and open source" note="Under the GNU Affero General Public License, version 3. It comes without any warranty.">
              <span className="flex flex-wrap justify-end gap-x-4 gap-y-1">
                <button type="button" className="link" onClick={() => void attempt(ipc.licence({ which: "own" }))}>
                  Licence
                </button>
                <button
                  type="button"
                  className="link"
                  onClick={() => void attempt(ipc.link({ url: "https://github.com/fabwaseem/filewren" }))}
                >
                  Source code
                </button>
              </span>
            </Row>
            <Row name="Program data" note={<span className="typed selectable [overflow-wrap:anywhere]">{o.data}</span>}>
              <span />
            </Row>
            <Row
              name="Made with"
              note="Tesseract for reading text, PDFium for showing pages, age for encryption, SQLite for the catalogue, and the typefaces Mulish and Courier Prime. Each keeps its own licence."
            >
              <button type="button" className="link" onClick={() => void attempt(ipc.licence({ which: "others" }))}>
                Notices
              </button>
            </Row>
          </Part>
        </div>
      </div>
    </section>
  );
}

function Part({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section id={`set-${id}`} aria-labelledby={`t-${id}`} className="pt-7">
      <h2 id={`t-${id}`}>{title}</h2>
      <div className="mt-2">{children}</div>
    </section>
  );
}
function Row({ name, note, children }: { name: ReactNode; note?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex min-h-12 items-center gap-6 border-line border-t py-2.5">
      <div className="min-w-0 flex-1">
        <div className="font-semibold">{name}</div>
        {note && <div className="soft mt-0.5 max-w-[62ch] text-pretty text-xs">{note}</div>}
      </div>
      {children}
    </div>
  );
}

function Checked({ r, done }: { r: Report; done: () => void }) {
  const fine = !r.missing.length && !r.altered.length;
  const list = (title: string, items: string[], action?: ReactNode) =>
    items.length > 0 && (
      <div className="mt-2">
        <div className="flex items-center gap-3 font-semibold">
          {title} {action}
        </div>
        <ul className="typed max-h-32 overflow-y-auto !text-[13px]">
          {items.map((i) => (
            <li key={i} className="truncate" title={i}>
              {i}
            </li>
          ))}
        </ul>
      </div>
    );
  return (
    <div className="mb-3 border-line border-l-3 bg-lift px-4 py-3" role="status">
      <div className="flex items-start gap-2">
        <Icon name={fine ? "check" : "attention"} className={fine ? "text-sure" : "text-maybe"} />
        <div className="min-w-0 flex-1">
          <b>
            {fine
              ? `All ${count(r.checked, "original")} are exactly as they came in.`
              : `${count(r.good, "original")} of ${r.checked} are exactly as they came in.`}
          </b>
          {list("Found again after being moved or renamed", r.foundAgain)}
          {list(
            "Changed by another program since they came in",
            r.altered.map((p) => p.path),
          )}
          {list(
            "Not found",
            r.missing.map((p) => p.path),
          )}
          {list(
            "Files in the archive that Filewren does not know",
            r.strays,
            <button
              type="button"
              className="link font-normal"
              onClick={() =>
                void attempt(ipc.adopt({ paths: r.strays })).then((n) => {
                  if (n) app().say(`${count(n, "document")} added to the inbox.`);
                  refresh();
                  done();
                })
              }
            >
              Add them to the inbox
            </button>,
          )}
        </div>
        <IconButton icon="close" label="Close the result" onClick={done} />
      </div>
    </div>
  );
}
