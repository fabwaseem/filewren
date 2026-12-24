// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import clsx from "clsx";
import { fileAll, moveTo, pickFiles, pickFolder } from "@/app/actions";
import { client, refresh, switchArchive, useCounts, useDrawers, useLookout, useSearches } from "@/app/queries";
import { app, attempt, useApp, type View } from "@/app/store";
import { Button, type Choice, Icon, IconButton, type IconName, MenuButton } from "@/components/ui";
import { count } from "@/lib/format";
import { type Drawer, ipc, type Overview } from "@/lib/ipc";
import { save } from "@/lib/pick";
import { CAN_SCAN } from "@/lib/system";

export const addChoices = (): (Choice | null)[] => [
  { label: "Files…", icon: "file", keys: "Ctrl O", note: "PDFs, pictures, saved emails", run: () => void pickFiles() },
  { label: "Everything in a folder…", icon: "folder", run: () => void pickFolder() },
  ...(CAN_SCAN ? [{ label: "From the scanner…", icon: "scan" as const, run: () => app().set({ panel: { is: "scan" } }) }] : []),
  null,
  { label: "Watch a folder…", icon: "watch", note: "Takes in whatever lands there", run: () => app().set({ panel: { is: "watch" } }) },
  {
    label: "Print separator sheets…",
    icon: "print",
    note: "To scan many letters in one go",
    run: () => app().set({ panel: { is: "separators" } }),
  },
];

export function Bureau({ overview }: { overview: Overview }) {
  const view = useApp((s) => s.view);
  const query = useApp((s) => s.query);
  const counts = useCounts().data ?? [0, 0, 0, 0];
  const drawers = useDrawers().data ?? [];
  const noticed = useLookout().data?.findings.filter((f) => f.state === "open").length ?? 0;
  const searches = useSearches().data ?? [];
  const reading = useApp((s) => s.reading);
  const sample = overview.archive?.sample;
  return (
    <nav aria-label="Bureau" className="flex w-[clamp(214px,18vw,252px)] flex-none flex-col border-line border-r bg-birch">
      {sample && (
        <div className="mx-3 mt-3 border border-edge border-dashed px-2.5 py-2 text-xs leading-snug">
          These are invented sample papers.{" "}
          <button type="button" className="link" onClick={() => void leaveSample()}>
            Start my own archive
          </button>
        </div>
      )}
      <div className="px-3 pt-3">
        <MenuButton choices={addChoices()}>
          <Button look="ink" icon="add" className="w-full">
            Add papers
          </Button>
        </MenuButton>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-3 pt-3 pb-3 [scrollbar-width:thin]">
        <button
          type="button"
          data-open={view.at === "inbox"}
          aria-current={view.at === "inbox" ? "page" : undefined}
          className="drawer !h-[46px] w-full !flex-row !items-center gap-2.5 !px-3 !pt-0"
          onClick={() => app().go({ at: "inbox" })}
        >
          <Icon name="tray" />
          <span className="flex-1 font-bold text-base">Inbox</span>
          {counts[1] > 0 && <span className="soft text-xs">{overview.paused ? "paused" : `reading ${counts[1]}`}</span>}
          <b className="min-w-6 text-right text-base">{counts[0]}</b>
        </button>
        {counts[1] > 0 && (
          <div className="soft flex h-7 items-center gap-1 pl-1 text-xs">
            <span className="min-w-0 flex-1 truncate">
              {overview.paused
                ? "Reading is paused"
                : reading && reading.pages > 1
                  ? `Page ${reading.page} of ${reading.pages}`
                  : "Reading the text"}
            </span>
            <button
              type="button"
              className="link px-1"
              onClick={() =>
                void attempt(ipc.pause({ on: !overview.paused })).then(() => {
                  void client.invalidateQueries({ queryKey: ["overview"] });
                })
              }
            >
              {overview.paused ? "Go on" : "Pause"}
            </button>
          </div>
        )}

        <div className="mt-4 mb-1.5 flex items-center">
          <h2 className="flex-1 pl-0.5 !text-sm">Drawers</h2>
          <IconButton icon="add" label="New drawer" className="!size-6" onClick={() => app().set({ panel: { is: "drawer", id: null } })} />
        </div>
        <div className="grid grid-cols-2 gap-x-2 gap-y-2.5">
          {drawers.map((d) => (
            <Front key={d.id} d={d} open={view.at === "drawer" && view.id === d.id} />
          ))}
        </div>

        <div className="mt-4 flex flex-col">
          <Row icon="search" name="All papers" to={{ at: "all" }} on={view.at === "all" && !query} note={overview.held - counts[0]} />
          <Row icon="lookout" name="Lookout" to={{ at: "lookout" }} on={view.at === "lookout"} mark={noticed} />
          <Row icon="bell" name="Reminders" to={{ at: "reminders" }} on={view.at === "reminders"} due={counts[3]} />
          <Row icon="bundle" name="Bundles" to={{ at: "bundles" }} on={view.at === "bundles"} />
          <Row icon="rules" name="Rules" to={{ at: "rules" }} on={view.at === "rules"} />
          <Row icon="aside" name="Set aside" to={{ at: "aside" }} on={view.at === "aside"} note={counts[2]} />
        </div>

        {searches.length > 0 && (
          <>
            <h2 className="mt-4 mb-1 pl-0.5 !text-sm">Saved searches</h2>
            <ul>
              {searches.map(([id, name, q]) => (
                <li key={id} className="group relative">
                  <button
                    type="button"
                    className={clsx("item !min-h-7 !pr-8 hover:bg-(--hover)", query === q && "bg-(--pick) font-bold")}
                    onClick={() => app().search(q)}
                  >
                    <span className="truncate">{name}</span>
                  </button>
                  <button
                    type="button"
                    aria-label={`Forget the search ${name}`}
                    className="icon-btn !size-6 absolute top-0.5 right-1 opacity-0 focus-visible:opacity-100 group-hover:opacity-100"
                    onClick={() => void attempt(ipc.deleteSearch({ id })).then(() => client.invalidateQueries({ queryKey: ["searches"] }))}
                  >
                    <Icon name="close" size={12} />
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
      </div>
      <Messages />
      <div className="flex h-10 flex-none items-center gap-1 border-line border-t pr-1.5 pl-4">
        <span className="soft min-w-0 flex-1 truncate text-xs">{count(overview.held, "document")}</span>
        <IconButton icon="help" label="Keyboard shortcuts" keys="?" onClick={() => app().set({ panel: { is: "keys" } })} />
        <IconButton
          icon="gear"
          label="Settings"
          keys="Ctrl ,"
          aria-pressed={view.at === "settings"}
          onClick={() => app().go({ at: "settings" })}
        />
      </div>
    </nav>
  );
}

export const leaveSample = () => switchArchive(ipc.closeArchive);

function Row({
  icon,
  name,
  to,
  on,
  note,
  due,
  mark,
}: {
  icon: IconName;
  name: string;
  to: View;
  on: boolean;
  note?: number;
  due?: number;
  mark?: number;
}) {
  return (
    <button
      type="button"
      aria-current={on ? "page" : undefined}
      className={clsx("item hover:bg-(--hover)", on && "bg-(--pick) font-bold")}
      onClick={() => app().go(to)}
    >
      <Icon name={icon} size={16} />
      <span className="flex-1 truncate">{name}</span>
      {!!note && <span className="soft text-xs">{note.toLocaleString("en-GB")}</span>}
      {!!mark && (
        <span className="rounded-xs bg-manila px-1.5 font-bold text-xs" title={`${count(mark, "thing")} to see to`}>
          {mark}
        </span>
      )}
      {!!due && (
        <span className="typed rounded-xs border border-stamp px-1 text-stamp !text-xs" title={`${count(due, "date")} coming up or past`}>
          {due}
        </span>
      )}
    </button>
  );
}

function Front({ d, open }: { d: Drawer; open: boolean }) {
  const taking = useApp((s) => s.taking === d.id);
  const over = useApp((s) => s.drag?.over === d.id);
  const { set, go } = app();
  const order = (useDrawers().data ?? []).map((x) => x.id);
  const at = order.indexOf(d.id);
  const shift = (by: number) => {
    const ids = order.filter((x) => x !== d.id);
    ids.splice(at + by, 0, d.id);
    void attempt(ipc.sortDrawers({ ids })).then(refresh);
  };
  const choices: (Choice | null)[] = [
    { label: "Rename…", icon: "edit", run: () => set({ panel: { is: "drawer", id: d.id } }) },
    { label: "Show the folder", icon: "folder", run: () => void attempt(ipc.revealDrawer({ id: d.id })) },
    d.locked
      ? d.open
        ? { label: "Lock now", icon: "lock", run: () => void attempt(ipc.relockDrawer({ id: d.id })) }
        : { label: "Unlock…", icon: "unlock", run: () => set({ panel: { is: "unlock", id: d.id } }) }
      : { label: "Lock with a passphrase…", icon: "lock", run: () => set({ panel: { is: "lock", id: d.id } }) },
    ...(d.locked
      ? [{ label: "Passphrase…", icon: "edit" as const, disabled: !d.open, run: () => set({ panel: { is: "lock", id: d.id } }) }]
      : []),
    null,
    { label: "Move earlier", icon: "up", disabled: at <= 0, run: () => shift(-1) },
    { label: "Move later", icon: "down", disabled: at >= order.length - 1, run: () => shift(1) },
    null,
    {
      label: "Remove this drawer",
      icon: "close",
      note: d.count ? "Only when it is empty" : undefined,
      disabled: d.count > 0,
      run: () => void attempt(ipc.removeDrawer({ id: d.id })).then(() => app().view.at === "drawer" && go({ at: "all" })),
    },
  ];
  return (
    <div className="group relative">
      <button
        type="button"
        data-drawer={d.id}
        data-open={open}
        data-taking={taking}
        data-over={over}
        aria-current={open ? "page" : undefined}
        className="drawer w-full"
        onClick={() => (d.open ? go({ at: "drawer", id: d.id }) : set({ panel: { is: "unlock", id: d.id } }))}
      >
        <span className="card" title={d.name}>
          {d.name}
        </span>
        <span className="relative flex h-[18px] items-start justify-center">
          {d.locked ? <Icon name={d.open ? "unlock" : "lock"} size={14} className="mt-0.5 text-soft" /> : <span className="pull mt-1" />}
          <span aria-hidden="true" className="soft absolute top-0.5 right-0.5 text-xs leading-none">
            {d.count || ""}
          </span>
          <span className="sr-only">{`, ${count(d.count, "document")}${d.locked ? (d.open ? ", unlocked" : ", locked") : ""}`}</span>
        </span>
      </button>
      <MenuButton choices={choices}>
        <button
          type="button"
          aria-label={`More for ${d.name}`}
          className="absolute bottom-0 left-0.5 grid size-6 place-items-center rounded-xs opacity-0 hover:bg-(--pick) focus-visible:opacity-100 group-hover:opacity-100 data-popup-open:opacity-100"
        >
          <Icon name="more" size={14} />
        </button>
      </MenuButton>
    </div>
  );
}

const JOBS: Record<string, string> = {
  add: "Copying and checking",
  scan: "Scanning",
  copy: "Saving copies",
  bundle: "Putting the bundle together",
  verify: "Checking every file",
  export: "Exporting",
  lock: "Encrypting",
  unlock: "Decrypting",
};

/** Messages have a place of their own here. They cover nothing and never take the keyboard. */
function Messages() {
  const notices = useApp((s) => s.notices);
  const job = useApp((s) => s.job);
  return (
    <div role="status" aria-live="polite" className="max-h-[45%] flex-none overflow-y-auto">
      {job && (
        <div className="border-line border-t px-4 py-2.5">
          <div className="flex items-center gap-2">
            <span className="min-w-0 flex-1 truncate font-semibold">
              {JOBS[job.what] ?? "Working"}
              {job.total > 1
                ? ` ${Math.min(job.done + 1, job.total)} of ${job.total}`
                : job.what === "scan" && job.done
                  ? `, ${count(job.done, "page")}`
                  : ""}
            </span>
            <button type="button" className="link text-xs" onClick={() => void ipc.stop()}>
              Stop
            </button>
          </div>
          {job.total > 0 && (
            <div className="mt-1.5 h-1 bg-(--pick)">
              <div className="h-full bg-ink" style={{ width: `${(job.done / job.total) * 100}%` }} />
            </div>
          )}
        </div>
      )}
      {notices.map((n) => (
        <div key={n.key} className="flex gap-2 border-line border-t py-2 pr-1.5 pl-4">
          {n.bad && <Icon name="attention" size={16} className="mt-0.5 flex-none text-maybe" />}
          <div className="min-w-0 flex-1 [overflow-wrap:anywhere]">
            <span className={clsx(n.bad && "font-bold")}>{n.text}</span> {n.hint}{" "}
            {n.action && (
              <button
                type="button"
                className="link"
                onClick={() => {
                  n.action?.run();
                  app().dismiss(n.key);
                }}
              >
                {n.action.label}
              </button>
            )}
          </div>
          <button type="button" aria-label="Dismiss" className="icon-btn !size-6" onClick={() => app().dismiss(n.key)}>
            <Icon name="close" size={12} />
          </button>
        </div>
      ))}
    </div>
  );
}

export async function printSeparators(n: number) {
  const path = await save({ defaultPath: "Separator sheets.pdf", filters: [{ name: "PDF", extensions: ["pdf"] }] });
  if (path && (await attempt(ipc.saveSeparators({ path, count: n }).then(() => true))))
    app().say("Separator sheets saved. Print them, then lay one between two letters.");
}

/** Dragging documents onto a drawer with the pointer. */
export function dragStart(e: React.PointerEvent, ids: () => number[]) {
  if (e.button !== 0) return;
  const { clientX: x0, clientY: y0 } = e;
  let on = false;
  const over = (x: number, y: number) => {
    const el = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-drawer]");
    return el ? Number(el.dataset.drawer) : null;
  };
  const move = (m: PointerEvent) => {
    if (!on && Math.hypot(m.clientX - x0, m.clientY - y0) < 7) return;
    on = true;
    const drag = app().drag;
    app().set({ drag: { ids: drag?.ids ?? ids(), x: m.clientX, y: m.clientY, over: over(m.clientX, m.clientY) } });
  };
  const end = (m?: PointerEvent) => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", end);
    window.removeEventListener("pointercancel", cancel);
    window.removeEventListener("keydown", esc, true);
    const d = app().drag;
    if (!d) return;
    app().set({ drag: null });
    // The click that ends a drag must not open the row.
    const swallow = (c: Event) => c.stopPropagation();
    window.addEventListener("click", swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);
    const id = m ? over(m.clientX, m.clientY) : null;
    const drawer = client.getQueryData<Drawer[]>(["docs", "drawers"])?.find((w) => w.id === id);
    if (!drawer) return;
    if (!drawer.open) app().set({ panel: { is: "unlock", id: drawer.id } });
    else void moveTo(d.ids, drawer.id, drawer.name);
  };
  const cancel = () => end();
  const esc = (k: KeyboardEvent) => {
    if (k.key === "Escape" && app().drag) {
      k.stopPropagation();
      end();
    }
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", end);
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("keydown", esc, true);
}

export { fileAll };
