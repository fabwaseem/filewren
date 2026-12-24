# Development

## What you need

- Rust 1.98 or newer, with `clippy`
- Node 24 and pnpm
- CMake and a C++ compiler, for Tesseract
- Python 3 with `pip install -r tools/requirements.txt`, for the invented test papers

**Windows:** Visual Studio Build Tools with the C++ workload.

**Debian or Ubuntu:**

```sh
sudo apt install build-essential cmake file patchelf libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev
```

**macOS:** `xcode-select --install`, and CMake.

## Start

```sh
pnpm install
pnpm binaries
pnpm tauri dev
```

`pnpm binaries` downloads PDFium and the language files for your system and stops if a hash differs. The first build compiles Tesseract into `.native`, which takes several minutes. Later builds reuse it.

Set `FILEWREN_DATA_DIR` to an empty folder while developing, so that you never touch your own archive. In debug builds, `FILEWREN_QUIET=1` reports what would be opened or announced instead of doing it, and `FILEWREN_PRETEND_SCANNER=<folder of pictures>` stands in for a scanner.

## Checks

```sh
pnpm typecheck
pnpm lint
pnpm test
pnpm headers
```

```sh
python tools/papers.py --tests     # once: makes the test papers in .fixtures
cd src-tauri
cargo clippy --all-targets -- -D warnings
cargo test
```

`tools/checks.ps1` runs all of them on Windows.

### The real program

These need Windows, because they talk to WebView2 through its debugging port:

| Command | What it does |
|---|---|
| `pnpm dev`, then `tools/start.ps1 -Build` | starts the program with its own data folder and test port 9347 |
| `tools/e2e.ps1` | drives every feature, starting from an empty folder |
| `node tools/tour.mjs <folder> 1440x900 light` | pictures of the main screens; `AXE=1` checks accessibility too |
| `tools/background.ps1` | hidden start, closing to the tray and quitting, in the release program |
| `tools/measure.ps1`, `tools/speed.mjs` | start, memory and speed; `tools/many.py` adds 10,000 invented papers first |

## Rules

- Test with invented papers only. Never commit a real one.
- An original is never changed, replaced or lost. A change near `intake.rs` or `archive.rs` needs a test that tries to break that.
- No network connections.
- Every hand-written source file starts with the two copyright lines. `pnpm headers` checks it, and `node tools/headers.mjs --fix` adds them.
- After changing a dependency, run `python tools/notices.py`. It rewrites `THIRD-PARTY.md` and stops at a licence that may not be combined with the AGPL.

## Building an installer

```sh
pnpm tauri build
```

The result is in `src-tauri/target/release/bundle`. Settings for each system are in `src-tauri/tauri.<system>.conf.json`. The macOS app is signed without a certificate; the hardened runtime is off, because it would then refuse to load PDFium.

`src-tauri/resources/sample` holds the sample archive. `python tools/papers.py` makes it again.
