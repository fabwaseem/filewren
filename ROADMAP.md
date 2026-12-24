# Roadmap

What is open, without dates or promises. Ideas are welcome as [issues](https://github.com/fabwaseem/filewren/issues/new/choose).

## Needs people to try it

- **Linux and macOS.** Filewren is built and started there by machine, but its tests have not run there and no person has used it yet.
- **Real scanners.** Scanning on Windows was tested with a stand-in only.
- **Real bank statements.** The layouts in the tests are invented. A report should describe the layout, never include the statement.
- **Screen readers.** Automated checks find no problems, but nobody has worked with one.

## To fix

- Confirm with complete end-to-end runs that no page picture fails after switching archives. The cause was changed in 0.1.0.

## To add

- Scanning from inside the app on Linux (SANE) and macOS (Image Capture). Until then a watched folder does the job.
- Languages beyond the eight on Linux and macOS.
- A build for Intel Macs.
- Signed downloads, so that Windows and macOS no longer warn.

## Not planned

- An account, a cloud service or telemetry.
- Sending letters. Filewren drafts them; a person sends them.
