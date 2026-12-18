# Building Ultimate Toolbox (Rust port)

## Quick start (Windows)

The zip contains **source code** — there is no exe until you build once.
You need Rust ([rustup.rs](https://rustup.rs)) and Node.js ([nodejs.org](https://nodejs.org))
installed, then either:

- **Double-click `run-app.bat`** — installs front-end deps, builds the UI,
  compiles the release app with the UI embedded, and opens the window. The
  first run takes a few minutes; later runs are fast. **This is the only
  launcher that works without a dev server** — running the debug exe from
  `target\debug\` alone will always show "localhost refused to connect".
- Or in a terminal, from the project folder:
  ```bat
  npm install
  npm run app
  ```
- For development with live reload: double-click `dev.bat` (starts the vite
  server on port 1420 plus the debug app).

A double-clickable packaged app comes from `npx tauri build` — the
installer/binary it produces embeds the UI too. (`cargo tauri` is NOT a
built-in cargo command; the CLI used here is the npm package
`@tauri-apps/cli`, which `npm install` already brings in.)

## Prerequisites

| What | Why |
| --- | --- |
| Rust 1.77+ (rustup) | core crate + Tauri backend |
| Node 18+ / npm | preact front end (vite build) |
| Tauri 2 CLI (`@tauri-apps/cli` — installed by `npm install`) | packaging via `npx tauri` |
| Linux: `libgtk-3-dev libwebkit2gtk-4.1-dev` | Tauri webview deps |
| Windows: WebView2 (preinstalled on Win 10/11) | Tauri webview |
| macOS: Xcode CLT | Tauri bundler |

## Develop

```bash
npm install
npm run build          # tsc + vite build (front end only, no Tauri needed)
cargo test -p toolbox-core   # 129 tests: every ported behavior
npx tauri dev          # desktop app with live reload (or double-click dev.bat)
```

The browser preview (`npm run build && npx vite preview`) runs the same UI
against `src/mock.ts` — every command is simulated, marked "Browser preview".

## Package

```bash
npm run app                            # no CLI needed: UI + release exe, opens the app
npx tauri build                        # installer/bundle for the current OS
npx tauri build --bundles msi,nsis     # Windows
npx tauri build --bundles deb,appimage # Linux
npx tauri build --bundles dmg          # macOS
```

`npm run app` produces a standalone exe with the UI embedded at
`src-tauri/target/release/toolbox-tauri.exe`. Bundles land in
`src-tauri/target/release/bundle/`. If you prefer a cargo-native CLI,
`cargo install tauri-cli` provides the same commands as `cargo tauri …`.

## Plugin folders (runtime)

The app scans, in order (first match wins per file name):

1. `<install dir>/plugins/`
2. `<current dir>/plugins/`
3. `<data dir>/plugins/`

Each `*.json` is one tool (skip rules: `_`-prefixed, dot-prefixed, duplicate
file names, duplicate tids). Schema: `tid` (`[a-z0-9_]`), `title`, `section`
(default "Plugins"), `icon` (default 🧩), `keywords`, `version`, `content` —
blocks `card`, `field`, `buttons` (`toast:`, `copy:`, `open:<tid>` actions),
`text`. `{Key}` placeholders in text/buttons expand from field values and
machine facts (`OS`, `Arch`, `CPUs`, `RAM`, `CPU`, `Host`, `User`, `Family`).
Bad files are isolated with an error entry; they never crash the app.
`plugins/hello_world.json` and `plugins/system_benchmark.json` are working
examples (the originals' `hello_world.py` / `system_benchmark.py`, rewritten
as manifests — Python plugins cannot execute inside the Rust port).

## Troubleshooting: "localhost refused to connect" (ERR_CONNECTION_REFUSED)

This error is **not an internet problem** — the app's WebView is trying to
load the UI from a local dev server that is not running. When the window
shows Edge's/WebKit's "can't reach this page" with `localhost refused to
connect`, one of these is the cause:

1. **The app was launched directly as a debug build** (`cargo run` without
   `tauri`, or double-clicking `target/debug/*.exe`). A debug binary loads
   the UI from `http://localhost:1420` and needs the dev server:
   ```bash
   npm run dev        # terminal 1 — serves the UI on port 1420
   cargo run          # terminal 2 — or: npx tauri dev (does both)
   ```
2. **No UI has ever been built** (`dist/` missing) and a release build was
   attempted. Run `npm install` once, then build. The one-command path is:
   ```bash
   npm run app        # builds dist/ + runs the release binary (embedded UI)
   ```
3. **`npx tauri dev` was used without `npm install`** — the CLI aborts
   when vite cannot start. Run `npm install` first.

For a double-clickable app, package it: `npx tauri build` — or just use
`npm run app`; both embed the UI and need no server at all.

## Notes

- `app-icon.png` is the source icon; regenerate the platform icon set with
  `npx tauri icon app-icon.png` before first packaging.
- The CI-relevant checks mirror what this repo verifies:
  `cargo test -p toolbox-core && cargo check -p toolbox-tauri && npm run build`.
