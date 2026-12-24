# Architecture

Filewren is a [Tauri 2](https://tauri.app) app: a Rust program with a React interface in the system's web view. The interface has no access to files or programs. It calls named commands, which check their input.

```text
src/                    interface: React, TypeScript, Tailwind
  app/                  window, state, queries, actions
  components/ui/        shared controls
  features/             one folder per screen
  lib/ipc.ts            every command and its types, written by hand
  lib/system.ts         what differs between Windows, macOS and Linux
src-tauri/src/
  commands/             the commands the interface may call
  app.rs                preferences, the open archive, background work
  core/                 no files, no window: text, dates, amounts, letters, statements
  engine/               files and the catalogue: archive, reading, search, Lookout
  platform/             scanner, extra languages and snap layouts, each behind cfg(windows)
  pages.rs              page pictures for the interface
src-tauri/tests/        the promises that matter, on real files
e2e/                    drives the real program on Windows
tools/                  downloads, checks, invented papers, notices
```

## Adding a paper

1. The file is copied into the archive and flushed to disk. Its SHA-256 is taken while reading and again from the finished copy. Only if both agree is the paper recorded.
2. The copy is made read-only. A new file never replaces an existing one, on any system.
3. A reader thread takes the text from the PDF, or draws the page with PDFium, straightens it and gives it to Tesseract.
4. `core` guesses date, sender, type and amount, and keeps the place on the page each came from. Rules come next.
5. The paper waits in the inbox until a person files it.

## The catalogue

SQLite, one database per archive, in Filewren's data folder. The archive folder is the truth: file names carry the date, sender and type, and `Filewren index.csv` holds the rest in readable form.

Words from an unlocked drawer live in a second database in memory. Views join the two, so search sees both and nothing from a locked drawer reaches the disk. Queries over these views need care: a correlated subquery scans whole tables. A test guards the query plans.

## Page pictures

The interface loads pages from `page://localhost/<paper>/<page>/<width>/<revision>` (`http://page.localhost/…` on Windows). They are drawn on demand and kept in memory only. PDFium runs on one thread, because it is not safe on several; pages on screen go before pages waiting to be read.

## Libraries that are not crates

- **PDFium** is loaded from a file beside the program. `tools/fetch.mjs` downloads it from [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) and checks a pinned SHA-256.
- **Tesseract** and Leptonica are compiled from source by the `tesseract-rs` crate. The language files come from `tessdata_fast` through the same script.

## Different systems

| | Windows | Linux and macOS |
|---|---|---|
| Moving a file without replacing another | `MoveFileExW` | hard link, then remove; a checked rename where links do not exist |
| Scanner | WIA 2.0 | not offered |
| Extra languages | Windows.Media.Ocr | not offered |
| Window buttons | drawn, with snap layouts | drawn on Linux, the system's own on macOS |
| Deleting | Recycle Bin | Trash |
