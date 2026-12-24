// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import clsx from "clsx";
import { useEffect, useState } from "react";
import { Wren } from "@/components/ui";
import { SearchBox } from "@/features/desk/SearchBox";
import type { Overview } from "@/lib/ipc";
import { MAC } from "@/lib/system";

export function TitleBar({ overview }: { overview: Overview | undefined }) {
  const win = getCurrentWindow();
  const [max, setMax] = useState(false);
  const [hover, setHover] = useState(false);
  useEffect(() => {
    const check = () => void win.isMaximized().then(setMax);
    check();
    window.addEventListener("resize", check);
    // The system's snap layouts sit over the maximise button, so hovering is reported from outside.
    const off = listen<boolean>("maximise-hover", (e) => setHover(e.payload));
    return () => {
      window.removeEventListener("resize", check);
      void off.then((f) => f());
    };
  }, [win]);
  return (
    <header data-tauri-drag-region className="relative z-20 flex h-10 flex-none items-center border-line border-b bg-birch">
      <div
        data-tauri-drag-region
        className={clsx(
          "flex w-[clamp(198px,18vw,236px)] flex-none items-center gap-2 font-extrabold text-lg *:pointer-events-none",
          // Room for the three buttons macOS draws itself.
          MAC ? "pl-[78px]" : "pl-3",
        )}
      >
        <Wren size={17} />
        <span>Filewren</span>
      </div>
      <div data-tauri-drag-region className="flex h-full min-w-0 flex-1 items-center gap-3 pr-3">
        {overview?.archive && <SearchBox />}
      </div>
      {!MAC && (
        <div className="flex h-full">
          <button
            type="button"
            aria-label="Minimise"
            className="grid h-full w-[46px] place-items-center hover:bg-(--hover)"
            onClick={() => void win.minimize()}
          >
            <svg width="10" height="10" aria-hidden="true">
              <path d="M0 5.500h10" stroke="currentColor" />
            </svg>
          </button>
          <button
            type="button"
            aria-label={max ? "Restore" : "Maximise"}
            className={clsx("grid h-full w-[46px] place-items-center hover:bg-(--hover)", hover && "bg-(--hover)")}
            onClick={() => void win.toggleMaximize()}
          >
            <svg width="10" height="10" fill="none" stroke="currentColor" aria-hidden="true">
              {max ? <path d="M.5 2.500h7v7h-7zM2.500 2.500v-2h7v7h-2" /> : <path d="M.5.5h9v9h-9z" />}
            </svg>
          </button>
          <button
            type="button"
            aria-label="Close"
            className="grid h-full w-[46px] place-items-center hover:bg-[#c42b1c] hover:text-white"
            onClick={() => void win.close()}
          >
            <svg width="10" height="10" stroke="currentColor" aria-hidden="true">
              <path d="M0 0l10 10M10 0 0 10" />
            </svg>
          </button>
        </div>
      )}
    </header>
  );
}
