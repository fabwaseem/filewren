# User guide

On a Mac, press Cmd where this guide says Ctrl, and Option where it says Alt.

## The window

- **Left:** the inbox, your drawers, saved searches, and the way to Reminders, Bundles, Rules, the Lookout and Settings.
- **Middle:** the list, and the page of the paper you chose.
- **Right:** the slip, with everything known about that paper.

Ctrl K opens a list of everything Filewren can do. `?` shows all keys.

## Your archive

Choose **Start my own archive** at the top left, or Settings, Archive, and pick a folder. Each drawer is a folder, each year a folder inside it:

```text
Filewren/
  Household/2026/2026-12-14 Tarnbrook Water - Bill.pdf
  Inbox/  Discarded/  Kept originals/
  Filewren index.csv
```

You can switch between your own archive and the sample at any time. They never mix.

## Adding papers

**Add papers** offers:

- **Files** or **everything in a folder**: PDF, JPEG, PNG, TIFF, WebP, BMP, GIF, and emails (`.eml`, `.msg`) with their attachments. You can also drop them into the window.
- **From the scanner**, on Windows only.
- **Watch a folder**: whatever lands there is taken in. This is the way to scan on Linux and macOS.
- **Print separator sheets**: put one between letters, scan the whole stack at once, and Filewren splits it at the sheets.

A file already in the archive is recognised and not added twice. A protected PDF asks for its password.

## Clearing the inbox

Every paper arrives with a filled-in slip. A guess is marked *likely*, *unsure* or *a guess*; point at it to see why and where on the page it came from.

| Key | |
|---|---|
| Enter | File it |
| ↑ ↓ or K J | Previous, next paper |
| W S T N A D G | Date, sender, type, title, amount, drawer, tags |
| X | Set aside |
| R | Turn the page |
| Ctrl Z | Undo |

After you correct something, Filewren may offer a rule, such as "Papers from Tarnbrook Water go to Household". Rules are listed under Rules, where you can switch off, change and delete them.

A sender whose papers you filed several times without a correction can be **trusted**: its papers then file themselves until you correct one.

## Finding papers

Type into the search field (Ctrl F). Words are found in scans too. Filters narrow it down, and the field suggests them as you type:

`from:"Tarnbrook Water"`, `over:100`, `is:scan`, `is:reminder`

Save a search to keep it on the left.

## Working on pages

Turn, straighten, or hide blank pages. Split a stack, or join it again. Save a searchable PDF, a copy, or print. The stored original never changes.

Select several papers with Space or Ctrl A to move, tag, copy or list them together.

## The Lookout

The Lookout compares your papers and tells you about:

- a regular paper that is **missing or late**
- a **price rise**, with what it adds up to in a year
- the **last day to give notice** before a contract renews
- something **paid twice**, or charged differently from its bill
- **bank payments without a paper**

Beside each finding stand the papers it rests on. Mark it as dealt with, or let Filewren draft a letter: ask for a copy, give notice or query a payment, in English, German, French or Spanish. Filewren never sends anything.

Add a bank statement as a PDF, and its lines are read and checked against the closing balance. If that fails, Filewren says so.

## Reminders

Payment dates, expiry, renewal and guarantees are suggested from the paper. Reminders show inside Filewren, as a notification while it runs, and can be saved as a calendar file.

**Settings, Keep working in the background** starts Filewren when you sign in and leaves it running when you close the window. The icon in the system tray brings it back or quits it.

## Bundles

Collect papers for someone else, such as everything for a tax year, and save them as one PDF with a list of contents, or as a ZIP.

## Locked drawers

Choose Lock from a drawer's menu and set a passphrase. Its files are encrypted and its words disappear from search until you unlock it. **There is no way back without the passphrase.** Copies made earlier, such as backups, are not encrypted by this.

## How long to keep papers

Choose your country in Settings. The slip then shows how long papers of that type are usually kept, with a link to the source.

## Setting aside and deleting

X moves a paper to Set aside, and you can bring it back. Emptying that list asks first and moves the files to the Recycle Bin or Trash.

## Checking and exporting

Settings, Archive has:

- **Check the archive**: compares every original with its first fingerprint and finds files that were moved, changed or added by hand.
- **Export everything**: copies all papers with their details to a folder you choose.

Filewren is not a backup. Copy the archive folder to another drive from time to time.
