# Privacy

**Filewren makes no network connections.** It has no account, no telemetry, no crash reports and no update check. Text is recognised on your computer.

## What can still open a connection

- **Links you click** open in your browser: the sources of the hints on how long to keep papers, the maker's website and the source code. Filewren opens addresses from a fixed list only.
- **The Windows installer** downloads WebView2 from Microsoft if your computer does not have it.
- **The system's web view** draws the window: WebView2 on Windows, WebKit on macOS and Linux. Filewren loads only its own pages in it, and its content policy blocks outside addresses. What the component does on its own account is up to its maker.
- **Your archive folder.** If you keep it in a folder that a cloud service copies, that service gets your papers.

## What is stored, and where

| What | Where |
|---|---|
| Originals, unchanged | the archive folder you chose |
| Text, dates, senders, amounts, rules, reminders | `catalogue.db` in Filewren's data folder |
| Settings | `settings.json` in the same folder |
| Errors, without names or contents of papers | `filewren.log` in the same folder |

[INSTALL.md](INSTALL.md) lists the data folder for each system.

A locked drawer is encrypted with your passphrase in the open [age](https://age-encryption.org) format. Its words leave the catalogue. Nobody can recover a forgotten passphrase.

Notifications never show a name or an amount.

## Reporting a problem

Do not attach real papers, the catalogue or screenshots that show them. The sample archive is made for that: all its people, companies and numbers are invented.
