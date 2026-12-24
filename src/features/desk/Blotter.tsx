// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { useQuery } from "@tanstack/react-query";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { bringBack, saveCopies, setAside } from "@/app/actions";
import { refresh, useDetail } from "@/app/queries";
import { app, attempt, useApp } from "@/app/store";
import { Button, type Choice, Icon, IconButton, MenuButton, Select } from "@/components/ui";
import { count } from "@/lib/format";
import { type Detail, ipc, type Overview, type PageInfo, pageUrl } from "@/lib/ipc";

const STEPS = [0.5, 0.7, 0.85, 1, 1.25, 1.6, 2, 2.6, 3.4];

/** The page on the green blotter, with the tools that change how it is shown. Never the file itself. */
export function Blotter({
  id,
  query,
  step,
  at,
  of,
  overview,
}: {
  id: number;
  query: string;
  step: (by: number) => void;
  at: number;
  of: number;
  overview: Overview;
}) {
  const { data: d } = useDetail(id);
  const [zoom, setZoom] = useState(1);
  const [original, setOriginal] = useState(false);
  const [page, setPage] = useState(0);
  const [width, setWidth] = useState(600);
  const [printing, setPrinting] = useState<Detail | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const evidence = useApp((s) => s.evidence);

  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const o = new ResizeObserver(() => setWidth(el.clientWidth));
    o.observe(el);
    return () => o.disconnect();
  }, []);

  const total = Math.max(1, d?.row.pages ?? 1);
  const pages: PageInfo[] = d?.pageList.length
    ? d.pageList
    : Array.from({ length: d && ["done", "failed", "password"].includes(d.row.reading) ? 1 : total }, (_, n) => ({
        n,
        rotation: 0,
        skew: 0,
        blank: false,
        hidden: false,
        scanned: false,
        conf: null,
        words: 0,
      }));
  const goto = useCallback((n: number) => {
    const el = box.current?.querySelector<HTMLElement>(`[data-page="${n}"]`);
    if (el && box.current) box.current.scrollTop = el.offsetTop - 14;
  }, []);

  // A new letter starts at its top, or at the page with the words that were looked for.
  const hit = d?.row.hit ?? null;
  // biome-ignore lint/correctness/useExhaustiveDependencies: only when another document is laid down
  useLayoutEffect(() => {
    setOriginal(false);
    setPage(0);
    if (box.current) box.current.scrollTop = 0;
  }, [id]);
  const rows = useQuery({ queryKey: ["docs", "hit", id, query], queryFn: () => ipc.rows({ ids: [id], text: query }), enabled: !!query });
  const found = rows.data?.[0]?.hit ?? hit;
  // biome-ignore lint/correctness/useExhaustiveDependencies: jump once per document and search
  useEffect(() => {
    if (query && found) goto(found);
  }, [found, query, id]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: follows the evidence, not the scrolling
  useEffect(() => {
    if (evidence?.doc === id && evidence.page !== page) goto(evidence.page);
  }, [evidence]);

  const info = pages.find((p) => p.n === page);
  const turn = (by: number) => void attempt(ipc.turnPage({ id, page, by })).then(refresh);
  const tilt = (skew: number) => void attempt(ipc.levelPage({ id, page, skew: Math.round(skew * 10) / 10 })).then(refresh);
  const zoomBy = (k: number) =>
    setZoom((z) => (k > 0 ? (STEPS.find((s) => s > z + 0.01) ?? z) : (STEPS.findLast((s) => s < z - 0.01) ?? z)));

  useEffect(() => {
    const print = () => d && setPrinting(d);
    const down = (e: KeyboardEvent) => {
      if (
        app().panel ||
        e.ctrlKey ||
        e.altKey ||
        (e.target instanceof HTMLElement && e.target.closest("input:not([type=checkbox]), textarea, select, [role=menu]"))
      )
        return;
      const go: Record<string, () => void> = {
        ArrowRight: () => goto(Math.min(pages.length - 1, page + 1)),
        ArrowLeft: () => goto(Math.max(0, page - 1)),
        r: () => turn(90),
        "+": () => zoomBy(1),
        "=": () => zoomBy(1),
        "-": () => zoomBy(-1),
        "0": () => setZoom(1),
        "[": () => info && tilt(info.skew - 0.5),
        "]": () => info && tilt(info.skew + 0.5),
        o: () => setOriginal((v) => !v),
        j: () => step(1),
        k: () => step(-1),
      };
      const f = go[e.key];
      if (f) {
        e.preventDefault();
        f();
      }
    };
    document.addEventListener("print-doc", print);
    window.addEventListener("keydown", down);
    return () => {
      document.removeEventListener("print-doc", print);
      window.removeEventListener("keydown", down);
    };
  });

  const { set } = app();
  const inFile = d?.path.endsWith(".age");
  const choices: (Choice | null)[] = d
    ? [
        {
          label: "Open in its own program",
          icon: "open",
          disabled: inFile,
          note: inFile ? "Encrypted on disk. Save a copy instead." : undefined,
          run: () => void attempt(ipc.open({ id })),
        },
        { label: "Show in its folder", icon: "folder", run: () => void attempt(ipc.reveal({ id })) },
        { label: "Print…", icon: "print", keys: "Ctrl P", run: () => setPrinting(d) },
        null,
        { label: "Save the original…", icon: "save", run: () => void saveCopies([id], d.row.name, d.row.ext, false) },
        {
          label: "Save a searchable PDF…",
          icon: "save",
          note: "Straightened, without blank pages",
          disabled: d.row.reading !== "done",
          run: () => void saveCopies([id], d.row.name, d.row.ext, true),
        },
        { label: "Copy all text", icon: "copy", disabled: d.row.reading !== "done", run: () => void copyText(d) },
        null,
        {
          label: "Split into several documents…",
          icon: "scissors",
          disabled: total < 2 || d.row.locked,
          run: () => set({ panel: { is: "split", id } }),
        },
        { label: "Add to a bundle…", icon: "bundle", run: () => set({ panel: { is: "bundle", ids: [id] } }) },
        info?.scanned
          ? Math.abs(info.skew) > 0.1
            ? { label: "Do not straighten this page", icon: "scan", note: "Or tilt it with the keys [ and ]", run: () => tilt(0) }
            : { label: "Tilt this page a little", icon: "scan", note: "The keys [ and ] do it, too", run: () => tilt(info.skew + 0.5) }
          : null,
        info && !info.hidden && total > 1
          ? {
              label: `Leave out page ${page + 1}`,
              icon: "hide",
              note: "The original keeps it",
              run: () => void attempt(ipc.showPage({ id, page, show: false })).then(refresh),
            }
          : null,
        null,
        d.row.state === "discarded"
          ? { label: "Bring back", icon: "undo", run: () => void bringBack([id]) }
          : { label: "Set aside", icon: "aside", keys: "Del", run: () => void setAside([id]) },
      ]
    : [];

  const scanned = pages.some((p) => p.scanned && (p.rotation || Math.abs(p.skew) > 0.1));
  const fit = Math.max(120, Math.min(width - 44, 900));
  return (
    <section aria-label="Page" className="on-blotter flex min-w-0 flex-1 flex-col bg-blotter">
      <div className="flex h-12 flex-none items-center gap-0.5 overflow-hidden px-3">
        <IconButton icon="up" label="Previous document" keys="K" disabled={at <= 0} onClick={() => step(-1)} />
        <IconButton icon="down" label="Next document" keys="J" disabled={at >= of - 1} onClick={() => step(1)} />
        <span className="mx-2 whitespace-nowrap text-xs">{pages.length > 1 ? `Page ${page + 1} of ${pages.length}` : ""}</span>
        <span className="flex-1" />
        <IconButton
          icon="minus"
          label="Smaller"
          keys="-"
          disabled={zoom <= (STEPS[0] ?? 0)}
          onClick={() => zoomBy(-1)}
          className="max-[1180px]:hidden"
        />
        <Button
          look="bare"
          className="!border-transparent !px-1 min-w-11 text-xs max-[1180px]:hidden"
          aria-label="Fit the width"
          onClick={() => setZoom(1)}
        >
          {zoom === 1 ? "Fit" : `${Math.round(zoom * 100)}%`}
        </Button>
        <IconButton
          icon="add"
          label="Larger"
          keys="+"
          disabled={zoom >= (STEPS.at(-1) ?? 9)}
          onClick={() => zoomBy(1)}
          className="max-[1180px]:hidden"
        />
        {scanned && (
          <IconButton
            icon="scan"
            label={original ? "Show it straightened" : "Show it as it was scanned"}
            keys="O"
            aria-pressed={original}
            onClick={() => setOriginal(!original)}
          />
        )}
        <IconButton
          icon="turn"
          label="Turn this page"
          keys="R"
          onClick={() => turn(90)}
          disabled={!d || d.row.reading === "password" || d.row.reading === "failed"}
        />
        <MenuButton choices={choices.filter((c, i, a) => c || (i > 0 && a[i - 1] && i < a.length - 1))} align="end">
          <button type="button" aria-label="More for this document" className="icon-btn">
            <Icon name="more" />
          </button>
        </MenuButton>
      </div>
      <div
        ref={box}
        tabIndex={-1}
        className="relative min-h-0 flex-1 overflow-auto px-[22px] pt-1 pb-8 outline-none"
        style={{ scrollbarColor: "var(--on-blotter) transparent", scrollbarGutter: "stable" }}
        onScroll={(e) => {
          const top = e.currentTarget.scrollTop + e.currentTarget.clientHeight * 0.35;
          let n = 0;
          for (const el of e.currentTarget.querySelectorAll<HTMLElement>("[data-page]"))
            if (el.offsetTop <= top) n = Number(el.dataset.page);
          if (n !== page) setPage(n);
        }}
      >
        {d?.row.reading === "password" ? (
          <Password id={id} tried={d.readError} />
        ) : d?.row.reading === "failed" ? (
          <div className="mx-auto mt-16 flex max-w-sm flex-col items-center gap-3 text-center">
            <Icon name="attention" size={30} />
            <h2>This document could not be read</h2>
            <p>{d.readError}</p>
            <p>You can still file it by hand and find it by what you write on the slip.</p>
            <div className="flex gap-2">
              <Button onClick={() => void attempt(ipc.readAgain({ id, languages: null })).then(refresh)}>Try again</Button>
              <Button onClick={() => void attempt(ipc.open({ id }))}>Open in its own program</Button>
            </div>
          </div>
        ) : (
          d && (
            <div className="mx-auto flex flex-col gap-3.5" style={{ width: fit * zoom }}>
              {pages.map((p) => (
                <Page key={p.n} d={d} p={p} width={fit * zoom} original={original} query={query} many={pages.length > 1} />
              ))}
              <Reading d={d} overview={overview} />
            </div>
          )
        )}
      </div>
      {printing && <Print d={printing} done={() => setPrinting(null)} />}
    </section>
  );
}

function Page({
  d,
  p,
  width,
  original,
  query,
  many,
}: {
  d: Detail;
  p: PageInfo;
  width: number;
  original: boolean;
  query: string;
  many: boolean;
}) {
  const evidence = useApp((s) => (s.evidence?.doc === d.row.id && s.evidence.page === p.n ? s.evidence.at : null));
  const [shape, setShape] = useState(Math.SQRT1_2);
  const [bad, setBad] = useState(false);
  const marks = useQuery({
    queryKey: ["docs", "marks", d.row.id, p.n, query],
    queryFn: () => ipc.marks({ id: d.row.id, page: p.n, text: query }),
    enabled: !!query && !original && p.words > 0,
  }).data;
  if (p.hidden) {
    return (
      <div data-page={p.n} className="flex items-center gap-3 border border-(--blotter-line) border-dashed px-3 py-1.5 text-xs">
        <Icon name="hide" size={14} />
        <span className="flex-1">
          {p.blank ? `Page ${p.n + 1} is blank` : `Page ${p.n + 1} is left out`}. The original keeps it; copies do not show it.
        </span>
        <button
          type="button"
          className="link"
          onClick={() => void attempt(ipc.showPage({ id: d.row.id, page: p.n, show: true })).then(refresh)}
        >
          Show it
        </button>
      </div>
    );
  }
  // Rounded up in steps, so a small resize does not draw every page again.
  const px = Math.min(3200, Math.ceil((width * devicePixelRatio) / 240) * 240);
  const pc = (v: number) => `${v * 100}%`;
  return (
    <div data-page={p.n} className="paper relative" style={{ aspectRatio: shape }}>
      {bad ? (
        <p className="grid h-full place-items-center p-6 text-center text-[#2a241b]">
          This page cannot be shown. Open the document in its own program.
        </p>
      ) : (
        <img
          key={d.row.id}
          src={pageUrl(d.row.id, p.n, px, d.row.rev, original)}
          loading="lazy"
          draggable={false}
          alt={many ? `Page ${p.n + 1}` : "The document"}
          className="block h-full w-full"
          onLoad={(e) => setShape(e.currentTarget.naturalWidth / Math.max(1, e.currentTarget.naturalHeight))}
          onError={() => setBad(true)}
        />
      )}
      {!original &&
        marks?.map((m, i) => (
          <span
            key={i}
            className="absolute bg-[#ffd84a]/50 mix-blend-multiply"
            style={{ left: pc(m[0] - 0.003), top: pc(m[1] - 0.002), width: pc(m[2] + 0.006), height: pc(m[3] + 0.004) }}
          />
        ))}
      {!original && evidence && (
        <span
          data-evidence
          className="absolute rounded-xs border-2 border-[#7d4a00] bg-[#f1d9a2]/35 mix-blend-multiply"
          style={{
            left: pc(evidence[0] - 0.008),
            top: pc(evidence[1] - 0.005),
            width: pc(evidence[2] + 0.016),
            height: pc(evidence[3] + 0.01),
          }}
        />
      )}
    </div>
  );
}

/** What the reader made of it, and in which language. */
function Reading({ d, overview }: { d: Detail; overview: Overview }) {
  const [pick, setPick] = useState(false);
  const scans = d.pageList.filter((p) => p.scanned && !p.blank);
  if (d.row.reading === "waiting" || d.row.reading === "reading")
    return <p className="py-1 text-center text-xs">Reading the text. You can fill in the slip already.</p>;
  if (!scans.length) return null;
  const conf = scans.reduce((a, p) => a + (p.conf ?? 0), 0) / scans.length;
  const words = scans.reduce((a, p) => a + p.words, 0);
  const text = !words
    ? "No text was found on this scan."
    : conf >= 85
      ? "The text was read clearly."
      : conf >= 65
        ? "Some words may be wrong."
        : "This was hard to read. Check it closely.";
  return (
    <div className="flex flex-wrap items-center justify-center gap-x-3 gap-y-1 py-1 text-xs">
      <span>{text}</span>
      {pick ? (
        <Select
          label="Language of this document"
          value=""
          className="!h-7 text-ink"
          set={(v) => {
            setPick(false);
            if (v) void attempt(ipc.readAgain({ id: d.row.id, languages: v })).then(refresh);
          }}
          options={[["", "Choose the language"], ...overview.languages.map((l): [string, string] => [l.code, l.name])]}
        />
      ) : (
        <button type="button" className="link" onClick={() => setPick(true)}>
          Read it in another language
        </button>
      )}
    </div>
  );
}

function Password({ id, tried }: { id: number; tried: string | null }) {
  const [v, setV] = useState("");
  const [sent, setSent] = useState(false);
  return (
    <form
      className="mx-auto mt-16 flex max-w-xs flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        setSent(true);
        void attempt(ipc.setPassword({ id, password: v })).then(refresh);
      }}
    >
      <h2>This PDF is protected</h2>
      <p>
        {sent && tried ? "That password did not open it. Try again." : "Enter its password to read and show it."} Filewren keeps it only
        until you close the program.
      </p>
      <input
        type="password"
        aria-label="Password of this PDF"
        className="field text-ink"
        value={v}
        onChange={(e) => setV(e.target.value)}
      />
      <Button type="submit" disabled={!v}>
        Open it
      </Button>
    </form>
  );
}

async function copyText(d: Detail) {
  const pages = await attempt(Promise.all(d.pageList.filter((p) => !p.hidden).map((p) => ipc.words({ id: d.row.id, page: p.n }))));
  if (!pages) return;
  const text = pages
    .map((ws) => {
      let line = ws[0]?.line;
      return ws
        .map((w, i) => {
          const gap = i === 0 ? "" : w.line === line ? " " : "\n";
          line = w.line;
          return gap + w.text;
        })
        .join("");
    })
    .join("\n\n");
  await navigator.clipboard.writeText(text);
  app().say(`Text of ${count(pages.length, "page")} copied.`);
}

/** Page pictures for the print dialog of Windows. */
function Print({ d, done }: { d: Detail; done: () => void }) {
  const list = d.pageList.length ? d.pageList.filter((p) => !p.hidden) : [{ n: 0 }];
  const left = useRef(list.length);
  const ready = () => {
    left.current--;
    if (left.current === 0) {
      window.print();
      done();
    }
  };
  return createPortal(
    <div id="print">
      {list.map((p) => (
        <img key={p.n} alt="" src={pageUrl(d.row.id, p.n, 1700, d.row.rev)} onLoad={ready} onError={ready} />
      ))}
    </div>,
    document.body,
  );
}
