# Threat model

What Filewren protects, what it does not, and how each claim was tested. This is the maker's own review. Nobody independent has audited it. To report a problem, see [SECURITY.md](../SECURITY.md).

## What is worth protecting

Letters, bank statements, medical papers and contracts: the originals, the text read from them, and what they say about someone's life.

## Who or what could harm them

| Threat | Defence | How it was tested |
|---|---|---|
| **A hostile file**: a damaged or booby-trapped PDF, picture or email that someone sent | PDFium is built without JavaScript or XFA, and actions in a PDF are never run. Pages are drawn at no more than 40 million pixels, pictures may use 1 GB at most, TIFF pages 200 million pixels, emails 200 MB. A reader that fails marks the document "could not be read" and goes on with the next. | `hostile_files_do_no_harm`: ten such files, among them a page tree that contains itself, a PDF that wants to start a program, a PNG claiming 200,000 x 200,000 pixels, an email with 3,000 nested parts |
| **Names that point elsewhere**, such as an attachment called `..\..\escaped.pdf` | Every file name is rebuilt from safe characters. Folder names come from drawers, never from papers. | Same test: nothing appears outside the archive |
| **Text in a paper that tries to become code** in the window | React writes it as text. The content policy allows scripts only from the program itself, no `eval`, no outside connections. | Tried in the release program: a script added to the page did not run, and a connection to an outside address was refused |
| **Words in a search that try to change the catalogue** | Searches are parsed into terms and passed as values. | Same test, with `'; DROP TABLE docs; --` |
| **The window asking for too much** | It may open and save through the system's own dialogs, move its window and listen to events. It has no access to files or programs. Everything else is one of Filewren's own commands, which check their input. | `capabilities/main.json` |
| **Someone else at this computer** | A drawer can be locked: its files become `.age` files, encrypted with a passphrase, and its words leave the catalogue. Unlocked text is kept in memory only, and pages are decrypted in memory. | `a drawer can be locked, and its words leave the search`, and tests in `core/seal.rs` |
| **Losing an original** to a crash, a full disk or a mistake | Copied, flushed, read back and compared by SHA-256 before it counts as added. | `originals_survive_everything`, `a_crash_halfway_loses_nothing` |

## What stays open to others

- **Unlocked drawers are ordinary files.** Whoever can use your account on the computer can read them. That is the point of plain folders. Lock what should not be read, and use disk encryption, such as BitLocker, FileVault or LUKS.
- **While a locked drawer is open**, a program running under your account could read Filewren's memory.
- **A forgotten passphrase cannot be recovered.** The program says so before it encrypts, and asks for a tick.
- **Locking replaces the readable files.** Traces of them may stay on the disk until the system writes over them, on SSDs in particular. Backups and cloud copies made earlier are not touched.
- **The lookout remembers** which findings you dealt with as one-way fingerprints, without names, so nothing about a locked paper is left in the catalogue.
- **PDFium and Tesseract are large programs written in C and C++** and run inside Filewren, not in a sandbox. A yet unknown fault in them is the largest remaining risk. They have to be kept up to date with every release.
- **The downloads are not signed.** Compare the checksum before you install, see [INSTALL.md](INSTALL.md).

## Network

None. No telemetry, no update check, no account. Filewren itself never connects; on a click it asks your browser to open one of a fixed list of addresses: the sources of retention hints, the maker's site and the source code. Letters that the lookout drafts are saved or copied; Filewren sends nothing.
