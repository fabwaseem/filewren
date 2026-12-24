// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { useQuery } from "@tanstack/react-query";
import clsx from "clsx";
import { type ReactNode, useState } from "react";
import { job, moveTo, take } from "@/app/actions";
import { client, refresh, reportAdded, useBundles, useDetail, useDrawers, useKnown } from "@/app/queries";
import { app, attempt, useApp } from "@/app/store";
import { Button, Icon, Select, Sheet, Suggest } from "@/components/ui";
import { count, groups } from "@/lib/format";
import { type Added, asError, ipc, pageUrl, type ScanSettings } from "@/lib/ipc";
import { open } from "@/lib/pick";
import { keyNames, TRASH } from "@/lib/system";
import { PURPOSES } from "./bundles/Bundles";
import { printSeparators } from "./bureau/Bureau";
import { ChoosePaper, Letter } from "./lookout/Sheets";
import { Palette } from "./palette/Palette";

const close = () => app().set({ panel: null });

export function Panels() {
  const panel = useApp((s) => s.panel);
  if (!panel) return null;
  const p = panel;
  switch (p.is) {
    case "palette":
      return <Palette />;
    case "keys":
      return <Keys />;
    case "scan":
      return <Scan />;
    case "watch":
      return <Watch />;
    case "separators":
      return <Separators />;
    case "added":
      return <AddedList results={p.results} />;
    case "unlock":
      return <Unlock id={p.id} />;
    case "lock":
      return <Lock id={p.id} />;
    case "drawer":
      return <DrawerName id={p.id} />;
    case "split":
      return <Split id={p.id} />;
    case "bundle":
      return <ToBundle ids={p.ids} />;
    case "tag":
      return <Tag ids={p.ids} />;
    case "move":
      return <Move ids={p.ids} />;
    case "purge":
      return <Purge ids={p.ids} />;
    case "letter":
      return <Letter fill={p.fill} finding={p.finding} />;
    case "paper":
      return <ChoosePaper doc={p.doc} line={p.line} />;
  }
}

const Cancel = ({ children = "Cancel" }: { children?: ReactNode }) => <Button onClick={close}>{children}</Button>;

const KEYS: [string, [string, string][]][] = [
  [
    "Going through the pile",
    [
      ["Enter", "File it, or save changes"],
      ["↑ ↓ or K J", "Previous, next paper"],
      ["Del or X", "Set aside"],
      ["Ctrl Z", "Undo"],
      ["X on the lookout", "Dealt with"],
    ],
  ],
  [
    "On the slip",
    [
      ["W", "Date (when)"],
      ["S", "Sender"],
      ["T", "Type"],
      ["N", "Title"],
      ["A", "Amount"],
      ["D", "Drawer"],
      ["G", "Tags"],
      ["Esc", "Back to the pile"],
    ],
  ],
  [
    "On the page",
    [
      ["← →", "Previous, next page"],
      ["R", "Turn it"],
      ["+ − 0", "Larger, smaller, fit"],
      ["O", "As it was scanned"],
      ["[ ]", "Tilt a little"],
      ["Ctrl P", "Print"],
    ],
  ],
  [
    "Everywhere",
    [
      ["Ctrl K", "Do anything"],
      ["Ctrl F or /", "Search"],
      ["Ctrl O", "Add files"],
      ["Alt 1 to 6", "Inbox, all papers, reminders, bundles, rules, lookout"],
      ["Space, Ctrl A", "Select one, select all"],
      ["Ctrl ,", "Settings"],
    ],
  ],
];
function Keys() {
  return (
    <Sheet open onClose={close} title="Keyboard shortcuts" width={680}>
      <div className="grid grid-cols-2 gap-x-8 gap-y-5 pt-2 pb-2">
        {KEYS.map(([t, list]) => (
          <section key={t}>
            <h3 className="mb-1.5 text-sm">{t}</h3>
            <dl className="grid grid-cols-[92px_1fr] items-center gap-y-1.5">
              {list.map(([k, what]) => (
                <div key={k} className="contents">
                  <dt>
                    <span className="key">{keyNames(k)}</span>
                  </dt>
                  <dd>{what}</dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </div>
    </Sheet>
  );
}

function Scan() {
  const list = useQuery({ queryKey: ["scanners"], queryFn: ipc.scanners, staleTime: 0, gcTime: 0 });
  const [s, setS] = useState<ScanSettings>(() => {
    try {
      return { scanner: "", from: "feeder", dpi: 300, colour: true, ...JSON.parse(localStorage.getItem("scan") ?? "{}") };
    } catch {
      return { scanner: "", from: "feeder", dpi: 300, colour: true };
    }
  });
  const scanner = list.data?.find((x) => x.id === s.scanner)?.id ?? list.data?.[0]?.id ?? "";
  const go = async () => {
    localStorage.setItem("scan", JSON.stringify({ ...s, scanner }));
    close();
    app().set({ job: { what: "scan", done: 0, total: 0, name: "" } });
    const v = await job(ipc.scan({ settings: { ...s, scanner } }));
    if (v) {
      reportAdded(v);
      app().go({ at: "inbox" });
      refresh();
    }
  };
  return (
    <Sheet
      open
      onClose={close}
      title="Scan"
      onSubmit={() => scanner && void go()}
      footer={
        <>
          <Cancel />
          <Button look="ink" type="submit" disabled={!scanner}>
            Scan
          </Button>
        </>
      }
    >
      {list.isLoading ? (
        <p className="soft py-6">Looking for scanners…</p>
      ) : list.error || !list.data?.length ? (
        <div className="flex flex-col items-start gap-3 py-3">
          <b>{list.error ? asError(list.error).message : "Windows knows no scanner"}</b>
          <p>
            Switch it on and connect it. Many network scanners cannot be started from Windows. Let those save to a folder and have Filewren
            watch it.
          </p>
          <div className="flex gap-2">
            <Button onClick={() => void list.refetch()}>Look again</Button>
            <Button onClick={() => app().set({ panel: { is: "watch" } })}>Watch a folder…</Button>
          </div>
        </div>
      ) : (
        <div className="grid grid-cols-[110px_1fr] items-center gap-y-3 pt-2">
          <span>Scanner</span>
          <Select label="Scanner" value={scanner} set={(v) => setS({ ...s, scanner: v })} options={list.data.map((x) => [x.id, x.name])} />
          <span>Pages from</span>
          <Select
            label="Pages from"
            value={s.from}
            set={(v) => setS({ ...s, from: v as ScanSettings["from"] })}
            options={[
              ["feeder", "Feeder, front sides"],
              ["both", "Feeder, both sides"],
              ["glass", "Glass, one page"],
            ]}
          />
          <span>Sharpness</span>
          <Select
            label="Sharpness"
            value={String(s.dpi)}
            set={(v) => setS({ ...s, dpi: Number(v) })}
            options={[
              ["200", "200 dpi, small files"],
              ["300", "300 dpi, best for reading"],
              ["600", "600 dpi, for tiny print"],
            ]}
          />
          <span>Colour</span>
          <Select
            label="Colour"
            value={s.colour ? "1" : "0"}
            set={(v) => setS({ ...s, colour: v === "1" })}
            options={[
              ["1", "Colour"],
              ["0", "Grey"],
            ]}
          />
          <p className="soft col-span-2 text-xs">
            One scan becomes one document. To scan a pile of letters, lay a separator sheet between them. Blank backs are left out by
            themselves.
          </p>
        </div>
      )}
    </Sheet>
  );
}

function Watch() {
  const [path, setPath] = useState("");
  const [after, setAfter] = useState("leave");
  const [existing, setExisting] = useState(false);
  const n = useQuery({ queryKey: ["watch-count", path], queryFn: () => ipc.watchCount({ path }), enabled: !!path }).data ?? 0;
  const go = async () => {
    if ((await attempt(ipc.watchAdd({ path, after, existing }))) === undefined) return;
    close();
    app().say("Filewren now watches this folder while it is open.");
    void client.invalidateQueries({ queryKey: ["docs", "watched"] });
  };
  return (
    <Sheet
      open
      onClose={close}
      title="Watch a folder"
      onSubmit={() => path && void go()}
      footer={
        <>
          <Cancel />
          <Button look="ink" type="submit" disabled={!path}>
            Watch it
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4 pt-2">
        <div className="flex items-center gap-2">
          <span className={clsx("min-w-0 flex-1 [overflow-wrap:anywhere]", path ? "typed" : "soft")}>
            {path || "The folder your scanner or browser saves to"}
          </span>
          <Button onClick={() => void open({ directory: true, title: "Which folder?" }).then((p) => typeof p === "string" && setPath(p))}>
            Choose…
          </Button>
        </div>
        <fieldset className="flex flex-col gap-2">
          <legend className="soft mb-1.5 text-xs">After a file was copied in and checked</legend>
          {[
            ["leave", "Leave it where it is"],
            ["move", "Move it to a folder “Added to Filewren” inside"],
          ].map(([v, t]) => (
            <label key={v} className="flex items-center gap-2">
              <input type="radio" name="after" className="accent-(--ink)" checked={after === v} onChange={() => setAfter(v ?? "leave")} />
              {t}
            </label>
          ))}
        </fieldset>
        {n > 0 && (
          <label className="flex items-center gap-2">
            <input type="checkbox" className="accent-(--ink)" checked={existing} onChange={(e) => setExisting(e.target.checked)} />
            Also take in the {count(n, "file")} already there
          </label>
        )}
      </div>
    </Sheet>
  );
}

function Separators() {
  const [n, setN] = useState("5");
  return (
    <Sheet
      open
      onClose={close}
      title="Separator sheets"
      onSubmit={() => {
        close();
        void printSeparators(Number(n));
      }}
      footer={
        <>
          <Cancel />
          <Button look="ink" type="submit">
            Save as PDF…
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 pt-1">
        <p>
          Print a few of these and keep them by the scanner. Lay one between two letters and scan the pile in one go. Filewren recognises
          the sheet, splits the pile there, and leaves the sheet out. The whole scan is kept as well.
        </p>
        <div className="flex items-center gap-2">
          How many
          <Select label="How many" value={n} set={setN} options={["1", "3", "5", "10", "20"].map((x) => [x, x])} />
        </div>
      </div>
    </Sheet>
  );
}

function AddedList({ results }: { results: Added[] }) {
  const no = results.filter((r) => r.result === "skipped");
  const dup = results.filter((r) => r.result === "duplicate");
  return (
    <Sheet open onClose={close} title="What happened to the files" width={560} footer={<Cancel>Close</Cancel>}>
      {no.length > 0 && (
        <section className="mt-2">
          <h3 className="mb-1">Not added</h3>
          <ul>
            {no.map((r, i) => (
              <li key={i} className="border-line border-t py-2">
                <span className="typed [overflow-wrap:anywhere]">{r.name}</span>
                <p className="soft text-xs">{r.why}</p>
              </li>
            ))}
          </ul>
        </section>
      )}
      {dup.length > 0 && (
        <section className="mt-4">
          <h3 className="mb-1">Already in your archive, byte for byte</h3>
          <ul>
            {dup.map((r, i) => (
              <li key={i} className="border-line border-t py-2">
                <span className="typed [overflow-wrap:anywhere]">{r.name}</span>
                <p className="soft text-xs">
                  Kept as “{r.of}”{r.where === "discarded" ? ", which you set aside" : r.where === "inbox" ? ", in the inbox" : ""}.
                </p>
              </li>
            ))}
          </ul>
        </section>
      )}
    </Sheet>
  );
}

const useDrawer = (id: number | null) => useDrawers().data?.find((d) => d.id === id);

function Unlock({ id }: { id: number }) {
  const d = useDrawer(id);
  const [v, setV] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const go = async () => {
    setBusy(true);
    setError("");
    try {
      await ipc.unlockDrawer({ id, passphrase: v });
      close();
      refresh();
      app().go({ at: "drawer", id });
    } catch (e) {
      const x = asError(e);
      setError(`${x.message} ${x.hint}`);
    }
    setBusy(false);
  };
  return (
    <Sheet
      open
      onClose={close}
      title={`Unlock ${d?.name ?? "the drawer"}`}
      width={400}
      onSubmit={() => v && !busy && void go()}
      footer={
        <>
          <Cancel />
          <Button look="ink" type="submit" disabled={!v || busy}>
            {busy ? "Unlocking…" : "Unlock"}
          </Button>
        </>
      }
    >
      <label className="block pt-1">
        <span className="soft text-xs">Passphrase</span>
        <input type="password" className="field mt-1 w-full" value={v} onChange={(e) => setV(e.target.value)} />
      </label>
      {error && (
        <p role="alert" className="mt-2 font-semibold text-maybe">
          {error}
        </p>
      )}
      <p className="soft mt-3 text-xs">It stays unlocked until you lock it again or close Filewren.</p>
    </Sheet>
  );
}

function Lock({ id }: { id: number }) {
  const d = useDrawer(id);
  const has = !!d?.locked;
  const [old, setOld] = useState("");
  const [a, setA] = useState("");
  const [b, setB] = useState("");
  const [sure, setSure] = useState(false);
  const ready = a.length >= 10 && a === b && (has ? old : sure);
  const go = async () => {
    close();
    if (has) {
      if (await attempt(ipc.changePassphrase({ id, old, new: a }).then(() => true))) app().say("The passphrase was changed.");
      return;
    }
    if (await job(ipc.lockDrawer({ id, passphrase: a }).then(() => true)))
      app().say(`${d?.name} is encrypted. It stays open until you lock it or close Filewren.`);
    refresh();
  };
  const remove = async () => {
    close();
    if (await job(ipc.removeLock({ id }).then(() => true))) app().say(`${d?.name} is an ordinary drawer again.`);
    refresh();
  };
  return (
    <Sheet
      open
      onClose={close}
      title={has ? `Passphrase of ${d?.name}` : `Lock ${d?.name ?? ""}`}
      onSubmit={() => ready && void go()}
      footer={
        <>
          {has && (
            <Button look="bare" className="mr-auto" onClick={() => void remove()}>
              Remove the lock
            </Button>
          )}
          <Cancel />
          <Button look="ink" type="submit" disabled={!ready}>
            {has ? "Change it" : "Encrypt this drawer"}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 pt-1">
        {!has && (
          <p>
            Every file in this drawer is encrypted with your passphrase, and its words leave the search until you unlock it. The format is
            open (age), so the files can be opened without Filewren, too.
          </p>
        )}
        {has && (
          <label>
            <span className="soft text-xs">Passphrase now</span>
            <input type="password" className="field mt-1 w-full" value={old} onChange={(e) => setOld(e.target.value)} />
          </label>
        )}
        <label>
          <span className="soft text-xs">New passphrase, at least ten characters. Four or five words are easy to remember.</span>
          <input type="password" className="field mt-1 w-full" value={a} onChange={(e) => setA(e.target.value)} />
        </label>
        <label>
          <span className="soft text-xs">Once more</span>
          <input type="password" className="field mt-1 w-full" value={b} onChange={(e) => setB(e.target.value)} />
        </label>
        {b && a !== b && <p className="font-semibold text-maybe">The two are not the same yet.</p>}
        {!has && (
          <label className="flex items-start gap-2">
            <input type="checkbox" className="mt-0.5 accent-(--ink)" checked={sure} onChange={(e) => setSure(e.target.checked)} />
            <span>I have written it down. Nobody can open these papers without it, and it cannot be reset.</span>
          </label>
        )}
      </div>
    </Sheet>
  );
}

function DrawerName({ id }: { id: number | null }) {
  const d = useDrawer(id);
  const [name, setName] = useState(d?.name ?? "");
  const go = async () => {
    const ok = await attempt<unknown>(id === null ? ipc.addDrawer({ name }) : ipc.renameDrawer({ id, name }).then(() => true));
    if (!ok) return;
    refresh();
    close();
    if (typeof ok === "number") take(ok);
  };
  return (
    <Sheet
      open
      onClose={close}
      title={id === null ? "New drawer" : "Rename the drawer"}
      width={400}
      onSubmit={() => name.trim() && void go()}
      footer={
        <>
          <Cancel />
          <Button look="ink" type="submit" disabled={!name.trim() || name === d?.name}>
            {id === null ? "Add drawer" : "Rename"}
          </Button>
        </>
      }
    >
      <label className="block pt-1">
        <span className="soft text-xs">Name on the label. The folder on your disk gets the same name.</span>
        <input className="field mt-1 w-full" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} />
      </label>
    </Sheet>
  );
}

function Split({ id }: { id: number }) {
  const { data: d } = useDetail(id);
  const [cuts, setCuts] = useState<number[]>([]);
  const n = d?.row.pages ?? 0;
  const parts = groups(n, cuts);
  const go = async () => {
    close();
    const v = await attempt(ipc.split({ id, groups: parts }));
    if (v) {
      app().draft(id, null);
      app().go({ at: "inbox" });
      app().say(`Split into ${v.length}. The whole stack is kept under “Kept originals”.`);
      refresh();
    }
  };
  return (
    <Sheet
      open
      onClose={close}
      title="Split into several documents"
      width={820}
      onSubmit={() => parts.length > 1 && void go()}
      footer={
        <>
          <span className="soft mr-auto self-center">
            {parts.length > 1
              ? `${parts.length} documents: ${parts.map((p) => count(p.length, "page")).join(", ")}`
              : "Click between two pages to cut there"}
          </span>
          <Cancel />
          <Button look="ink" type="submit" disabled={parts.length < 2}>
            Split
          </Button>
        </>
      }
    >
      <ol className="flex flex-wrap gap-y-4 pt-2">
        {Array.from({ length: n }, (_, i) => (
          <li key={i} className="flex">
            {i > 0 && (
              <button
                type="button"
                aria-label={`Cut before page ${i + 1}`}
                aria-pressed={cuts.includes(i)}
                className={clsx(
                  "mx-0.5 grid w-7 place-items-center rounded-xs hover:bg-(--pick)",
                  cuts.includes(i) && "bg-ink text-(--on-ink) hover:!bg-ink",
                )}
                onClick={() => setCuts((c) => (c.includes(i) ? c.filter((x) => x !== i) : [...c, i]))}
              >
                <Icon name="scissors" size={15} />
              </button>
            )}
            <figure className="w-[104px]">
              <img
                src={pageUrl(id, i, 240, d?.row.rev ?? 0)}
                alt=""
                loading="lazy"
                className="block w-full border border-line bg-white"
                style={{ minHeight: 120 }}
              />
              <figcaption className="soft mt-1 text-center text-xs">{i + 1}</figcaption>
            </figure>
          </li>
        ))}
      </ol>
    </Sheet>
  );
}

function ToBundle({ ids }: { ids: number[] }) {
  const list = useBundles().data ?? [];
  const [name, setName] = useState("");
  const [purpose, setPurpose] = useState("Tax");
  const add = async (id: number, docs: number[]) => {
    await attempt(ipc.setBundle({ id, docs: [...new Set([...docs, ...ids])] }));
    refresh();
    close();
    app().say(`${count(ids.length, "document")} added to ${list.find((b) => b.id === id)?.name ?? name}.`, {
      action: { label: "Show it", run: () => app().go({ at: "bundles", id }) },
    });
  };
  const make = async () => {
    const id = await attempt(
      ipc.saveBundle({ id: null, name, purpose, query: PURPOSES.find((p) => p[0] === purpose)?.[2] ?? "", note: "" }),
    );
    if (!id) return;
    if (ids.length) return add(id, []);
    refresh();
    close();
    app().go({ at: "bundles", id });
  };
  return (
    <Sheet
      open
      onClose={close}
      title={ids.length ? `Add ${count(ids.length, "document")} to a bundle` : "New bundle"}
      onSubmit={() => name.trim() && void make()}
      footer={
        <>
          <Cancel />
          <Button look="ink" type="submit" disabled={!name.trim()}>
            Make a new bundle
          </Button>
        </>
      }
    >
      {ids.length > 0 && list.length > 0 && (
        <ul className="-mx-2 mb-3 max-h-48 overflow-y-auto border-line border-b pb-2">
          {list.map((b) => (
            <li key={b.id}>
              <button type="button" className="item hover:bg-(--hover)" onClick={() => void add(b.id, b.docs)}>
                <Icon name="bundle" size={16} />
                <span className="flex-1 truncate font-semibold">{b.name}</span>
                <span className="soft text-xs">{count(b.docs.length, "document")}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <label className="block pt-1">
        <span className="soft text-xs">Name of the new bundle</span>
        <input
          className="field mt-1 w-full"
          placeholder={`Tax ${new Date().getFullYear()}`}
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      <fieldset className="mt-3 flex flex-col gap-1.5">
        <legend className="soft mb-1 text-xs">What is it for?</legend>
        {PURPOSES.map(([p, what]) => (
          <label key={p} className="flex items-center gap-2">
            <input type="radio" name="purpose" className="accent-(--ink)" checked={purpose === p} onChange={() => setPurpose(p)} />
            <span>
              {p} <span className="soft text-xs">{what}</span>
            </span>
          </label>
        ))}
      </fieldset>
    </Sheet>
  );
}

function Tag({ ids }: { ids: number[] }) {
  const known = (useKnown("tag").data ?? []).map((t) => t[0]);
  const [tag, setTag] = useState("");
  const go = async (on: boolean) => {
    if (!(await attempt(ipc.tag({ ids, tag, on }).then(() => true)))) return;
    refresh();
    close();
    app().say(
      on ? `Tagged ${count(ids.length, "document")} “${tag.trim()}”.` : `Took “${tag.trim()}” off ${count(ids.length, "document")}.`,
    );
  };
  return (
    <Sheet
      open
      onClose={close}
      title={`Tag ${count(ids.length, "document")}`}
      width={400}
      onSubmit={() => tag.trim() && void go(true)}
      footer={
        <>
          <Button look="bare" className="mr-auto" disabled={!tag.trim()} onClick={() => void go(false)}>
            Take it off
          </Button>
          <Cancel />
          <Button look="ink" type="submit" disabled={!tag.trim()}>
            Add tag
          </Button>
        </>
      }
    >
      <Suggest label="Tag" className="field mt-1 w-full" value={tag} set={setTag} items={known} placeholder="Tag" />
    </Sheet>
  );
}

function Move({ ids }: { ids: number[] }) {
  const drawers = useDrawers().data ?? [];
  return (
    <Sheet open onClose={close} title={`Move ${count(ids.length, "document")} to`} width={400}>
      <ul className="-mx-2">
        {drawers.map((d) => (
          <li key={d.id}>
            <button
              type="button"
              className="item hover:bg-(--hover)"
              onClick={() => {
                if (!d.open) return app().set({ panel: { is: "unlock", id: d.id } });
                close();
                void moveTo(ids, d.id, d.name);
              }}
            >
              <Icon name={d.locked ? "lock" : "folder"} size={16} />
              <span className="flex-1 truncate">{d.name}</span>
              <span className="soft text-xs">{d.count}</span>
            </button>
          </li>
        ))}
      </ul>
    </Sheet>
  );
}

function Purge({ ids }: { ids: number[] }) {
  const go = async () => {
    close();
    const n = await job(ipc.purge({ ids }));
    if (n !== undefined) app().say(`${count(n, "file")} moved to the ${TRASH}.`);
    refresh();
  };
  return (
    <Sheet
      open
      onClose={close}
      title={`Move ${count(ids.length, "document")} to the ${TRASH}?`}
      width={440}
      onSubmit={() => void go()}
      footer={
        <>
          <Cancel>Keep them</Cancel>
          <Button look="ink" type="submit">
            Move to the {TRASH}
          </Button>
        </>
      }
    >
      <p className="pt-1">
        They leave the archive, with their slips and reminders. The files themselves wait in the {TRASH} until you empty it there.
      </p>
    </Sheet>
  );
}
