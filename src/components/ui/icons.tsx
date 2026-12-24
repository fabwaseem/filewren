// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
import type { SVGProps } from "react";

const paths = {
  tray: "M3 12.5V17h18v-4.5M3 12.5 6 5h12l3 7.5M3 12.5h5l1.5 2.5h5l1.5-2.5h5",
  add: "M12 5v14M5 12h14",
  search: "M10.5 4a6.5 6.5 0 1 1 0 13 6.5 6.5 0 0 1 0-13M15.3 15.3 20 20",
  lookout: "M4 20h16M7 20l1.500-7h7L17 20M9.500 13V8.500h5V13M12 8.500V5l5 1.500-5 1.500",
  bank: "M3 9.500 12 4l9 5.500zM5 20h14M6.500 9.500V17M12 9.500V17M17.500 9.500V17M4 17h16",
  bell: "M6 16V11a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5h4",
  bundle: "M4 7h16v13H4zM4 11h16M12 7v13M9 4c0 2 3 3 3 3s3-1 3-3",
  rules: "M5 6h9M5 12h14M5 18h6M18 4v4M16 6h4M15 16v4M13 18h4",
  aside: "M5 7h14M9 7V5h6v2M7 7l1 13h8l1-13M10.5 11v5.5M13.5 11v5.5",
  gear: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.2 2.2M16.2 16.2l2.2 2.2M18.4 5.6l-2.2 2.2M7.8 16.2l-2.2 2.2",
  lock: "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3M12 14.5v2",
  unlock: "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 6.8-1.2M12 14.5v2",
  turn: "M19 12a7 7 0 1 1-2.2-5.1M17 3v4.2h-4.2",
  minus: "M5 12h14",
  fit: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
  more: "M5.5 12h.01M12 12h.01M18.5 12h.01",
  close: "M6 6l12 12M18 6 6 18",
  check: "M5 12.5 10 17 19 7",
  open: "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6",
  folder: "M3 6h6l2 2h10v11H3z",
  file: "M6 3h8l4 4v14H6zM14 3v4h4",
  scan: "M4 15h16v4H4zM5 15 17 6M8 11.5h0",
  watch: "M3 6h6l2 2h10v4M3 6v13h7M17 14a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7M19.5 19.5 22 22",
  scissors: "M8 8 20 18M8 16 20 6M6 4a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5M6 15a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5",
  print: "M7 9V4h10v5M7 17H4V9h16v8h-3M7 14h10v6H7z",
  save: "M12 4v11M7.5 11 12 15.5 16.5 11M4 19h16",
  undo: "M8 5 4 9l4 4M4 9h10a5.5 5.5 0 0 1 0 11h-3",
  up: "M12 19V5M6.5 10.5 12 5l5.5 5.5",
  down: "M12 5v14M6.5 13.5 12 19l5.5-5.5",
  right: "M9 5l7 7-7 7",
  left: "M15 5l-7 7 7 7",
  tag: "M4 4h8l8 8-8 8-8-8zM8 8h.01",
  mail: "M3 6h18v13H3zM3 7l9 7 9-7",
  eye: "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12M12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5",
  hide: "M4 4l16 16M9.5 5.9A9 9 0 0 1 12 5.5c6 0 9.5 6.5 9.5 6.5a17 17 0 0 1-3 3.7M6 7.6A16 16 0 0 0 2.500 12S6 18.500 12 18.500a9 9 0 0 0 4-.9",
  pause: "M8 5v14M16 5v14",
  play: "M7 5l12 7-12 7z",
  edit: "M4 20l1-4L16 5l3 3L8 19zM14 7l3 3",
  star: "M12 4l2.400 5.200 5.600.6-4.200 3.800 1.200 5.600L12 16.400 7 19.200l1.200-5.600L4 9.800l5.600-.6z",
  help: "M9 9a3 3 0 1 1 4.500 2.600c-1 .6-1.500 1.200-1.500 2.400M12 17.500h.01",
  attention: "M12 4 2.500 20h19zM12 10v5M12 17.500h.01",
  copy: "M9 8h11v13H9zM5 16H4V3h11v2",
} as const;
export type IconName = keyof typeof paths;

export function Icon({ name, size = 17, ...p }: { name: IconName; size?: number } & SVGProps<SVGSVGElement>) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={name === "more" ? 3 : 1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      className="flex-none"
      {...p}
    >
      <path d={paths[name]} />
    </svg>
  );
}

export function Wren({ size = 20 }: { size?: number }) {
  return (
    <svg viewBox="112 284 246 136" width={size * 1.5} height={size} fill="currentColor" aria-hidden="true" className="flex-none">
      <path d="M328 292l24 6-22 62c-4 34-34 54-70 54-42 0-72-24-76-58-2-10-3-18-1-26l-29-9 31-10c8-20 26-32 48-32 24 0 38 12 50 26 12 12 24 12 34 0z" />
      <circle cx="216" cy="313" r="8" fill="var(--birch)" />
    </svg>
  );
}
