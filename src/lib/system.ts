// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum
/** What differs between Windows, macOS and Linux in the interface. */
const agent = typeof navigator === "undefined" ? "Windows" : navigator.userAgent;
export const MAC = /Macintosh|Mac OS X/.test(agent);
export const WINDOWS = /Windows/.test(agent);

/** Scanning uses Windows Image Acquisition. Elsewhere it is not offered; a watched folder does the same job. */
export const CAN_SCAN = WINDOWS;

export const TRASH = WINDOWS ? "Recycle Bin" : "Trash";
export const SYSTEM = WINDOWS ? "Windows" : MAC ? "macOS" : "your system";

/** Ctrl, or Cmd on a Mac. */
export const cmd = (e: { ctrlKey: boolean; metaKey: boolean }) => e.ctrlKey || (MAC && e.metaKey);

/** Names of keys as they stand on this computer's keyboard. */
export const keyNames = (keys: string) => (MAC ? keys.replace(/\bCtrl(?= )/g, "Cmd").replace(/\bAlt(?= \d)/g, "Option") : keys);
