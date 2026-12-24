// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect } from "react";
import { Icon } from "@/components/ui";
import { Bundles } from "@/features/bundles/Bundles";
import { Bureau } from "@/features/bureau/Bureau";
import { Desk } from "@/features/desk/Desk";
import { Lookout } from "@/features/lookout/Lookout";
import { Panels } from "@/features/Panels";
import { Reminders } from "@/features/reminders/Reminders";
import { Rules } from "@/features/rules/Rules";
import { Settings } from "@/features/settings/Settings";
import { Welcome } from "@/features/welcome/Welcome";
import type { Overview } from "@/lib/ipc";
import { cmd } from "@/lib/system";
import { addPaths, pickFiles, undo } from "./actions";
import { listenAll, useOverview } from "./queries";
import { useApp } from "./store";
import { TitleBar } from "./TitleBar";

const COLOURS = { light: "#d9cdb4", dark: "#241f19" };

function useTheme(choice: "" | "light" | "dark" | undefined) {
  useEffect(() => {
    if (choice === undefined) return;
    const system = matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const t = choice || (system.matches ? "dark" : "light");
      document.documentElement.dataset.theme = t;
      void getCurrentWindow().setBackgroundColor(COLOURS[t]);
    };
    apply();
    system.addEventListener("change", apply);
    return () => system.removeEventListener("change", apply);
  }, [choice]);
}

const typing = (e: EventTarget | null) => e instanceof HTMLElement && !!e.closest("input, textarea, select, [contenteditable]");

function useKeys(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const down = (e: KeyboardEvent) => {
      const s = useApp.getState();
      if (s.panel) return;
      const k = e.key.toLowerCase();
      const ctrl = cmd(e);
      const run = (f: () => void) => {
        e.preventDefault();
        f();
      };
      if (ctrl && k === "k") return run(() => s.set({ panel: { is: "palette" } }));
      if (ctrl && k === "f") return run(() => document.querySelector<HTMLInputElement>("#search")?.select());
      if (ctrl && k === "o") return run(() => void pickFiles());
      if (ctrl && k === ",") return run(() => s.go({ at: "settings" }));
      if (ctrl && k === "p") return run(() => document.dispatchEvent(new CustomEvent("print-doc")));
      if (ctrl && k === "z" && !typing(e.target)) return run(() => void undo());
      // By its place on the keyboard: Option and 1 type another character on a Mac.
      const digit = Number(e.code.match(/^Digit([1-6])$/)?.[1]);
      if (e.altKey && !ctrl && digit) {
        const at = (["inbox", "all", "reminders", "bundles", "rules", "lookout"] as const)[digit - 1];
        if (at) return run(() => s.go({ at }));
      }
      if (typing(e.target) || ctrl || e.metaKey || e.altKey) return;
      if (e.key === "?") return run(() => s.set({ panel: { is: "keys" } }));
      if (e.key === "/") return run(() => document.querySelector<HTMLInputElement>("#search")?.select());
    };
    window.addEventListener("keydown", down);
    return () => window.removeEventListener("keydown", down);
  }, [on]);
}

/** Files dragged in from the file manager. */
function useDrop(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const off = getCurrentWebview().onDragDropEvent((e) => {
      const { set } = useApp.getState();
      if (e.payload.type === "enter") set({ dropping: e.payload.paths.length > 0 });
      else if (e.payload.type === "leave") set({ dropping: false });
      else if (e.payload.type === "drop") {
        set({ dropping: false });
        void addPaths(e.payload.paths);
      }
    });
    return () => void off.then((f) => f());
  }, [on]);
}

export function App() {
  const { data, error } = useOverview();
  const switching = useApp((s) => s.switching);
  const ready = !!data?.archive && !switching;
  useTheme(data?.prefs.theme);
  useKeys(ready);
  useDrop(ready);
  useEffect(listenAll, []);
  useEffect(() => {
    // Not from requestAnimationFrame: a hidden window never gets a frame.
    // Started with the computer, it waits in the notification area until somebody wants it.
    if ((data && !data.hidden) || error) void getCurrentWindow().show();
  }, [data, error]);
  useEffect(() => {
    if (import.meta.env.PROD) {
      const stop = (e: Event) => e.preventDefault();
      window.addEventListener("contextmenu", stop);
      return () => window.removeEventListener("contextmenu", stop);
    }
  }, []);

  return (
    <div className="flex h-full flex-col">
      <TitleBar overview={data} />
      {error ? (
        <p className="m-auto max-w-md p-8">
          Filewren could not start its archive engine. Restart Filewren. If this stays, reinstall it; your papers are not affected.
        </p>
      ) : !data ? null : switching ? (
        <p role="status" className="soft m-auto">
          Opening the archive…
        </p>
      ) : data.archive ? (
        <Main overview={data} />
      ) : (
        <Welcome overview={data} />
      )}
    </div>
  );
}

function Main({ overview }: { overview: Overview }) {
  const view = useApp((s) => s.view);
  const dropping = useApp((s) => s.dropping);
  return (
    <main className="relative flex min-h-0 flex-1">
      <Bureau overview={overview} />
      <div className="flex min-w-0 flex-1 flex-col bg-shelf">
        {view.at === "reminders" ? (
          <Reminders />
        ) : view.at === "bundles" ? (
          <Bundles />
        ) : view.at === "lookout" ? (
          <Lookout />
        ) : view.at === "rules" ? (
          <Rules overview={overview} />
        ) : view.at === "settings" ? (
          <Settings overview={overview} />
        ) : (
          <Desk overview={overview} />
        )}
      </div>
      {dropping && (
        <div className="pointer-events-none absolute inset-0 z-30 grid place-items-center bg-manila/90">
          <div className="flex flex-col items-center gap-3 border-2 border-ink border-dashed px-16 py-12">
            <Icon name="tray" size={44} />
            <h1>Drop them in the tray</h1>
            <p>Filewren copies and checks each file. Yours stay where they are.</p>
          </div>
        </div>
      )}
      <Panels />
    </main>
  );
}
