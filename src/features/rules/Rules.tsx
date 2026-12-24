// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { useState } from "react";
import { client, refresh, useDrawers, useKnown, useRules } from "@/app/queries";
import { attempt } from "@/app/store";
import { Button, Empty, IconButton, Select, Sheet, Suggest, Toggle } from "@/components/ui";
import { count } from "@/lib/format";
import { ipc, type Overview, type Rule } from "@/lib/ipc";

const EMPTY = { id: null as number | null, field: "text", phrase: "", target: "drawer", value: "" };

export function Rules({ overview }: { overview: Overview }) {
  const { data } = useRules();
  const [edit, setEdit] = useState<typeof EMPTY | null>(null);
  const [find, setFind] = useState("");
  const learn = overview.archive?.settings.learn !== "0";
  const list = (data ?? []).filter((r) => r.sentence.toLowerCase().includes(find.toLowerCase()));
  const act = (p: Promise<unknown>) => void attempt(p).then(refresh);
  return (
    <section aria-label="Rules" className="flex min-h-0 flex-1 flex-col">
      <header className="flex h-12 flex-none items-center gap-2 border-line border-b px-6">
        <h1 className="!text-lg flex-1">Rules</h1>
        {(data?.length ?? 0) > 8 && (
          <input
            aria-label="Find a rule"
            className="field w-44"
            placeholder="Find a rule"
            value={find}
            onChange={(e) => setFind(e.target.value)}
          />
        )}
        <Button icon="add" onClick={() => setEdit(EMPTY)}>
          New rule
        </Button>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-6 pt-4 pb-10">
        <div className="max-w-4xl">
          <div className="flex items-start gap-4 pb-4">
            <p className="soft max-w-[62ch] flex-1 text-pretty">
              When you correct a slip, Filewren writes down what it learned as a sentence here. Nothing is learned that you cannot read,
              change or remove.
            </p>
            <div className="flex items-center gap-2">
              <span>Learn from corrections</span>
              <Toggle
                on={learn}
                label="Learn from corrections"
                set={(v) =>
                  act(
                    ipc.setSetting({ key: "learn", value: v ? "1" : "0" }).then(() => client.invalidateQueries({ queryKey: ["overview"] })),
                  )
                }
              />
            </div>
          </div>
          {data && !data.length ? (
            <Empty title="No rules yet" icon="rules">
              <p>File a few papers. As soon as you change a suggestion, the first rule appears.</p>
            </Empty>
          ) : (
            <ul>
              {list.map((r) => (
                <li key={r.id} className="group flex min-h-13 items-center gap-4 border-line border-t py-2">
                  <Toggle on={r.enabled} label={r.sentence} set={(on) => act(ipc.switchRule({ id: r.id, on }))} />
                  <div className={r.enabled ? "min-w-0 flex-1" : "min-w-0 flex-1 opacity-60"}>
                    <div className="font-semibold [overflow-wrap:anywhere]">{r.sentence}</div>
                    <div className="soft text-xs">{track(r)}</div>
                  </div>
                  <span className="flex opacity-0 focus-within:opacity-100 group-hover:opacity-100">
                    <IconButton icon="edit" label="Change" disabled={r.target === "auto"} onClick={() => setEdit({ ...r })} />
                    <IconButton icon="close" label="Remove" onClick={() => act(ipc.deleteRule({ id: r.id }))} />
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
      {edit && <Edit rule={edit} done={() => setEdit(null)} kinds={overview.kinds} />}
    </section>
  );
}

const track = (r: Rule) =>
  r.origin === "yours"
    ? `Written by you.${r.misses ? ` You changed its suggestion ${count(r.misses, "time")}.` : ""}`
    : `Learned. Right ${count(r.hits, "time")}${r.misses ? `, wrong ${count(r.misses, "time")}` : ""}.`;

function Edit({ rule, done, kinds }: { rule: typeof EMPTY; done: () => void; kinds: string[] }) {
  const [r, setR] = useState(rule);
  const drawers = useDrawers().data ?? [];
  const senders = (useKnown("sender").data ?? []).map((x) => x[0]);
  const tags = (useKnown("tag").data ?? []).map((x) => x[0]);
  const ready = r.phrase.trim().length > 2 && (r.target === "auto" || r.value.trim());
  const save = async () => {
    // Filing by itself has its own check: how many senders the edition allows.
    const id = await attempt(r.target === "auto" ? ipc.trust({ sender: r.phrase, yes: true }).then(() => 0) : ipc.saveRule(r));
    if (id === undefined) return;
    refresh();
    done();
  };
  return (
    <Sheet
      open
      onClose={done}
      title={r.id ? "Change the rule" : "New rule"}
      onSubmit={() => ready && void save()}
      footer={
        <>
          <Button onClick={done}>Cancel</Button>
          <Button look="ink" type="submit" disabled={!ready}>
            Save rule
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 pt-2">
        <div className="flex items-center gap-2">
          <Select
            label="When"
            value={r.field}
            set={(field) => setR({ ...r, field, target: r.target === "sender" || r.target === "auto" ? "drawer" : r.target })}
            options={[
              ["text", "If a paper mentions"],
              ["sender", "If a paper is from"],
            ]}
          />
          {r.field === "sender" ? (
            <Suggest
              label="Sender"
              className="field min-w-0 flex-1"
              value={r.phrase}
              set={(phrase) => setR({ ...r, phrase })}
              items={senders}
              placeholder="Name of the sender"
            />
          ) : (
            <input
              aria-label="Words"
              className="field min-w-0 flex-1"
              value={r.phrase}
              placeholder="Customer number, web address…"
              onChange={(e) => setR({ ...r, phrase: e.target.value })}
            />
          )}
        </div>
        <div className="flex items-center gap-2">
          <Select
            label="Then"
            value={r.target}
            set={(target) => setR({ ...r, target, value: "" })}
            options={[
              ...(r.field === "text" ? [["sender", "it comes from"] as [string, string]] : []),
              ["kind", "its type is"],
              ["drawer", "it goes in"],
              ["tag", "it gets the tag"],
              ...(r.field === "sender" ? [["auto", "it files itself"] as [string, string]] : []),
            ]}
          />
          {r.target === "auto" ? (
            <span className="soft text-xs">when everything on it was read clearly</span>
          ) : r.target === "drawer" ? (
            <Select
              label="Drawer"
              className="min-w-0 flex-1"
              value={r.value}
              set={(value) => setR({ ...r, value })}
              options={[["", "Choose a drawer"], ...drawers.filter((d) => !d.locked).map((d): [string, string] => [String(d.id), d.name])]}
            />
          ) : (
            <Suggest
              label="Value"
              className="field min-w-0 flex-1"
              value={r.value}
              set={(value) => setR({ ...r, value })}
              items={r.target === "sender" ? senders : r.target === "kind" ? kinds : tags}
            />
          )}
        </div>
        <p className="soft text-xs">Papers in the inbox are looked at again. Papers you have filed are not touched.</p>
      </div>
    </Sheet>
  );
}
