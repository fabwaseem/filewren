<p align="center"><img src="assets/logo.png" width="112" alt=""></p>

<h1 align="center">Filewren</h1>

<p align="center">A desktop archive for letters, receipts and PDFs that reads them on your own computer, files them in ordinary folders and tells you what is missing.</p>

<p align="center">
  <a href="https://github.com/fabwaseem/filewren/actions/workflows/ci.yml"><img src="https://github.com/fabwaseem/filewren/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/fabwaseem/filewren/releases/latest"><img src="https://img.shields.io/github/v/release/fabwaseem/filewren" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-AGPL--3.0--only-blue" alt="Licence: AGPL-3.0-only"></a>
</p>

![The inbox: a pile of letters on the left, one page in the middle, and the slip with its suggested date, sender and drawer on the right](docs/screenshots/inbox.webp)

## Why it exists

Paper still arrives: bills, contracts, guarantees, tax notices. A folder of scans called `Scan0047.pdf` answers no questions, and services that do often want the papers on their own servers.

Filewren keeps every original unchanged in folders you can open without it. It reads the text on your computer, suggests who sent a paper, what it is and where it belongs, and you confirm with one key. Then it compares the papers with each other, which is where a pile of scans becomes useful.

## What it does

**Clears a pile by keyboard.** Each paper comes with a suggested date, sender, type, amount and drawer, and says how sure it is. Point at a suggestion to see the words on the page it came from. Corrections become rules in plain words that you can read, switch off or delete.

![A suggested sender, with the reason and a box around the words on the page](docs/screenshots/why.webp)

**Notices what a person would have to remember.** The Lookout learns the rhythm of each sender. It reports a missing bill, a price rise with its yearly sum, the last day to give notice, and something paid twice. It drafts the letter; you send it.

![The Lookout says that the bank statement for October is missing, and shows the ones before and after](docs/screenshots/lookout.webp)

**Finds every word.** Full-text search over scans too, with filters such as `from:`, `over:100` or `is:reminder`, and searches you can save.

![A search for "water", with the word marked in every paper that has it](docs/screenshots/search.webp)

**Puts a bank statement beside its papers.** Each payment is matched to its bill, and payments without a paper stand out.

![Bank payments, each beside the paper that belongs to it](docs/screenshots/bank.webp)

Also: recognition in English, German, French, Spanish, Italian, Dutch, Portuguese and Polish; emails with attachments; watched folders; straightening and turning; splitting a stack of scans; searchable PDFs; reminders with a calendar file; bundles as one PDF or ZIP; drawers locked with a passphrase; hints on how long to keep papers, with sources; and a check of every original against its first fingerprint. The [user guide](docs/USER_GUIDE.md) covers all of it.

## Download

Everything is on the [releases page](https://github.com/fabwaseem/filewren/releases/latest). The files are not signed, so Windows and macOS will warn you. [INSTALL.md](docs/INSTALL.md) explains the warnings and how to check a download first.

| System | File |
|---|---|
| Windows 10 or 11, 64-bit | `…x64-setup.exe` |
| Linux, 64-bit Intel or AMD | `.AppImage`, `.deb` or `.rpm` |
| macOS | Not in 0.1.0: no Mac build machine was free |

A system whose build failed for a release is missing from its files. There is no build for Intel Macs yet.

## First steps

1. Start Filewren and choose **Try it with sample papers**. It opens 31 invented papers, so you can look around without touching your own.
2. When you want your own archive, choose **Start my own archive** at the top left and pick a folder.
3. Drop files into the window, or press Ctrl O (Cmd O on a Mac).
4. Go through the inbox. Enter files a paper, X sets it aside, Ctrl Z takes a step back. `?` lists every key.

## Platforms

| | Windows | Linux | macOS |
|---|---|---|---|
| Filing, reading, search, Lookout, bundles, locked drawers | Yes | Yes | Yes |
| Text recognition in 8 languages | Yes | Yes | Yes |
| Extra languages, read by Windows itself | Yes | No | No |
| Scanning from inside the app | Yes, WIA scanners | No, use a watched folder | No, use a watched folder |
| Tested | An automated test drives the real program on Windows 11 | Built and started by machine only, not tried by a person | Built and started by machine only, not tried by a person |

Where scanning is not possible, the menu does not offer it. Let the scanner save to a folder and have Filewren watch that folder.

**Known issues**

- Rarely, a request for a page picture failed right after switching from one archive to another. The cause was found and changed in 0.1.0, but no complete automated run has confirmed the fix yet.
- Scanning has only been tested with a stand-in, never with a real scanner. Reports are welcome.
- Bank statements were tested on invented layouts, never on a real bank's file. When the sums do not agree, Filewren says so.
- Handwriting is not read. Use an archive from one computer at a time.

## Privacy

No account, no telemetry, no update check. Filewren makes no network connections. A few links open in your browser when you click them. See [PRIVACY.md](docs/PRIVACY.md) and the [threat model](docs/THREAT_MODEL.md).

## Build it yourself

You need Rust 1.98 or newer, Node 24, pnpm, CMake and a C++ compiler.

```sh
pnpm install
pnpm binaries      # PDFium and the language files, checked against pinned hashes
pnpm tauri build
```

[DEVELOPMENT.md](docs/DEVELOPMENT.md) has the packages for each system and the tests, [ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how it fits together, and [DESIGN.md](docs/DESIGN.md) explains the look.

## Contributing

Bug reports, ideas and code are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md) and the [roadmap](ROADMAP.md). Please never attach real letters or statements. For help, see [SUPPORT.md](SUPPORT.md).

## Licence and author

Made by [Waseem Anjum](https://fabwaseem.com/). Copyright © 2026 Waseem Anjum.

Filewren is free software under the [GNU Affero General Public License, version 3 only](LICENSE), without any warranty. Software by others keeps its own licence, listed in [THIRD-PARTY.md](THIRD-PARTY.md).
