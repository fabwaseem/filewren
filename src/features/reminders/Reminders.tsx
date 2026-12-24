// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import clsx from "clsx";
import { useState } from "react";
import { refresh, useReminders } from "@/app/queries";
import { app, attempt } from "@/app/store";
import { Button, Empty, MenuButton } from "@/components/ui";
import { reminderName } from "@/features/desk/filing";
import { count, day, daysUntil, inDays, isoOf, money, monthName } from "@/lib/format";
import { ipc, type Reminder } from "@/lib/ipc";
import { save } from "@/lib/pick";

const later = (iso: string, days: number) => {
  const base = daysUntil(iso) < 0 ? new Date() : new Date(`${iso}T12:00:00`);
  return isoOf(new Date(base.getTime() + days * 864e5));
};

export function Reminders() {
  const [done, setDone] = useState(false);
  const { data } = useReminders(done);
  const list = data ?? [];
  const group = (r: Reminder) =>
    done ? monthName(r.date) : daysUntil(r.date) < 0 ? "Past" : daysUntil(r.date) <= 7 ? "The next seven days" : monthName(r.date);
  const groups = [...new Set(list.map(group))];
  const calendar = async (ids: number[]) => {
    const path = await save({ defaultPath: "Filewren reminders.ics", filters: [{ name: "Calendar", extensions: ["ics"] }] });
    const n = path ? await attempt(ipc.saveCalendar({ ids, path })) : undefined;
    if (n) app().say(`${count(n, "date")} saved. Open the file to add them to your calendar.`);
  };
  const act = (p: Promise<void>) => void attempt(p).then(refresh);
  return (
    <section aria-label="Reminders" className="flex min-h-0 flex-1 flex-col">
      <header className="flex h-12 flex-none items-center gap-2 border-line border-b px-6">
        <h1 className="!text-lg flex-1">Reminders</h1>
        <Button look="bare" aria-pressed={done} onClick={() => setDone(!done)}>
          {done ? "Show what is open" : "Show what is done"}
        </Button>
        {!done && list.length > 0 && (
          <Button icon="save" onClick={() => void calendar([])}>
            Save for my calendar…
          </Button>
        )}
      </header>
      {data && !list.length ? (
        <Empty title={done ? "Nothing done yet" : "Nothing to remember"} icon="bell">
          <p>
            {done
              ? "Dates you tick off are kept here."
              : "When a paper names a due date, a renewal or the end of a warranty, Filewren puts it on the slip. You can add dates there yourself, too."}
          </p>
        </Empty>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto px-6 pt-2 pb-8">
          <div className="max-w-4xl">
            {groups.map((name) => (
              <section key={name}>
                <h2 className="mt-5 mb-1 !text-sm">{name}</h2>
                <ul>
                  {list
                    .filter((r) => group(r) === name)
                    .map((r) => {
                      const past = !done && daysUntil(r.date) < 0;
                      return (
                        <li key={`${r.doc}-${r.id}`} className="flex min-h-14 items-center gap-4 border-line border-t py-2">
                          <span
                            className={clsx(
                              "stamp grid h-8 w-[132px] flex-none place-items-center !text-[15px]",
                              past && "!bg-stamp !text-lift",
                              done && "opacity-60",
                            )}
                          >
                            {day(r.date)}
                          </span>
                          <button type="button" className="group min-w-0 flex-1 text-left" onClick={() => openDoc(r)}>
                            <span className="block truncate font-bold group-hover:underline">
                              {reminderName(r.kind)}
                              {r.sender ? `, ${r.sender}` : ""}
                            </span>
                            <span className="soft block truncate text-xs">
                              {inDays(r.date)}
                              {r.docKind ? `. ${r.docKind}` : ""}
                              {r.amount !== null ? ` over ${money(r.amount, r.currency)}` : ""}
                              {r.note ? `. ${r.note}` : ""}
                            </span>
                          </button>
                          {done ? (
                            <Button onClick={() => act(ipc.reminderDone({ id: r.id, doc: r.doc, done: false }))}>Open again</Button>
                          ) : (
                            <>
                              <MenuButton
                                align="end"
                                choices={[
                                  {
                                    label: "Tomorrow",
                                    run: () => act(ipc.reminderMove({ id: r.id, doc: r.doc, date: isoOf(new Date(Date.now() + 864e5)) })),
                                  },
                                  {
                                    label: "A week later",
                                    run: () => act(ipc.reminderMove({ id: r.id, doc: r.doc, date: later(r.date, 7) })),
                                  },
                                  {
                                    label: "A month later",
                                    run: () => act(ipc.reminderMove({ id: r.id, doc: r.doc, date: later(r.date, 30) })),
                                  },
                                  {
                                    label: "A year later",
                                    note: "For things that come every year",
                                    run: () => act(ipc.reminderMove({ id: r.id, doc: r.doc, date: later(r.date, 365) })),
                                  },
                                  null,
                                  { label: "Save for my calendar…", icon: "save", run: () => void calendar([r.id]) },
                                ]}
                              >
                                <Button look="bare">Later</Button>
                              </MenuButton>
                              <Button icon="check" onClick={() => act(ipc.reminderDone({ id: r.id, doc: r.doc, done: true }))}>
                                Done
                              </Button>
                            </>
                          )}
                        </li>
                      );
                    })}
                </ul>
              </section>
            ))}
            {!done && (
              <p className="soft mt-6 text-pretty text-xs">
                Filewren reminds you with a notification while it runs. Let it keep working in the background under Settings, or save the
                dates for your calendar.
              </p>
            )}
          </div>
        </div>
      )}
    </section>
  );
}

export function openDoc(r: { doc: number }) {
  void attempt(ipc.rows({ ids: [r.doc], text: "" })).then((v) => {
    const row = v?.[0];
    if (!row) return;
    app().go(
      row.state === "inbox"
        ? { at: "inbox" }
        : row.state === "discarded"
          ? { at: "aside" }
          : row.drawer
            ? { at: "drawer", id: row.drawer }
            : { at: "all" },
    );
    app().set({ current: r.doc });
  });
}
