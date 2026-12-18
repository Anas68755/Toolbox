# Ultimate Toolbox Pro (Rust + Tauri)

A privacy-first desktop toolkit: **63 tools in 11 categories**, **10 languages**
(with full RTL), a JSON **plugin system**, a **local LLM** chat/agent client and
a **PolyBuild** cross-language packer - all in one small native window.

This is the Rust rewrite of the original Python / CustomTkinter app
("Toolbox Manager App", same author). All tool logic lives in a pure-Rust
workspace crate (`core/`), the desktop shell is **Tauri 2** (`src-tauri/`),
and the UI is **Preact + TypeScript** (`src/`).

- No cloud sync, no analytics, no background processes.
- Everything works offline except the "APIs" category (and those only call
  third-party services when you actually use them).

## The 63 tools

| Category | Tools |
| --- | --- |
| General (3) | Dashboard, Settings, About |
| System (6) | System Information, Process Manager, Network Info, DNS Lookup, HTTP Headers, Time Zones |
| Files (8) | File Organizer, Duplicate Finder, Bulk Rename, Split & Merge, Checksum (MD5/SHA-1/SHA-256/SHA-512), ZIP Tools, Base64 File, CSV to JSON |
| Text (7) | Text Counter, Text Transform, Text Diff, Encode / Decode (Base64, URL, Hex, Binary, Morse, ROT13), JSON Tools, Regex Tester, URL Analyzer |
| Security (4) | Encrypted Vault (AES-256-GCM + PBKDF2), Password Generator, Text Hash, UUID Generator |
| Media (4) | Color Converter, Color Palette, QR Code, Image Tools |
| Calc & Time (5) | Calculator (safe parser - no eval), Unit Converter, Date & Time, Timer, Pomodoro |
| Productivity (3) | Todo List, Notes, Backup |
| Developer (4) | PolyBuild, Local LLM, Port Scanner, HTTP Client |
| APIs (16) | Weather, Currency, Translate, GeoIP, GitHub, Crypto Prices, News, URL Shortener, Fun APIs, AI Assistant, Dictionary, Countries, Public Holidays, Wikipedia, Books, ISS Tracker |
| Data (3) | Fake Data, Random Picker, Lorem Ipsum |

UI features: dark/light theme, 4 font sizes, command palette (Ctrl+K),
favorites and recent tools, and 10 languages - English, Arabic, Chinese,
Hindi, Spanish, French, Bengali, Portuguese, Russian, Urdu - with
right-to-left layout for Arabic and Urdu.

## Quick start

Prerequisites: **Rust 1.77+** (<https://rustup.rs>) and **Node.js 18+**
(<https://nodejs.org>). Linux additionally needs the Tauri webview packages
(see BUILD.md for the exact `apt`/`dnf`/`pacman` lines).

### Build and run

| Platform | One-command run | Dev mode (live reload) |
| --- | --- | --- |
| Windows | double-click `run-app.bat` | double-click `dev.bat` |
| Linux / macOS | `bash run-app.sh` | `npx tauri dev` |
| Any (terminal) | `npm install` then `npm run app` | `npm run dev` + `cargo run` |

`npm run app` builds the UI, compiles the release binary with the UI embedded
and opens the window - no dev server, no "localhost refused to connect".

### Package an installer

```bash
npx tauri build                        # current OS
npx tauri build --bundles msi,nsis     # Windows
npx tauri build --bundles deb,appimage # Linux
npx tauri build --bundles dmg          # macOS
```

Artifacts land in `src-tauri/target/release/bundle/`.

## Browser preview

`npm run build && npx vite preview` runs the same UI in a normal browser
against `src/mock.ts`, which simulates every command (marked "Browser
preview") - handy for trying the shell without installing Rust.

## Plugin system

Drop `*.json` manifests into a `plugins/` folder (next to the app, the
working directory, or the data dir). Each manifest is one tool with typed
blocks (`card`, `field`, `buttons`, `text`), `{Key}` placeholders that expand
from field values and machine facts, and `toast:` / `copy:` / `open:<tid>`
actions. Bad files are isolated with an error entry - they never crash the
app. `plugins/hello_world.json` and `plugins/system_benchmark.json` are
working examples.

## Local LLM

The Developer > Local LLM tool reads GGUF metadata without loading the model
(architecture, quant, context, MoE expert count), estimates RAM use, can
auto-start a `llama-server` (llama.cpp) with low-RAM flags, and provides
streaming chat plus a tool-calling agent loop.

## Repo layout

```
core/            pure-Rust tool logic (21 modules, 129 unit tests)
src-tauri/       Tauri 2 shell: commands, settings, capabilities, icons
src/             Preact UI: components/, tools/ (one file per section),
                 i18n/, bridge.ts (Rust/browser transport), mock.ts
plugins/         example JSON plugin manifests
.github/         CI: builds the frontend + Tauri app on every push
```

`Cargo.lock` and `package-lock.json` are tracked for reproducible builds.

## Development

```bash
npm install
npm run build                 # tsc + vite build (front end only)
cargo test -p toolbox-core    # 129 tests - every ported behavior
cargo check -p toolbox-tauri  # shell compiles against core
npx tauri dev                 # desktop app with live reload
```

## License

MIT - see LICENSE. The original Python edition ("Toolbox Manager App") is by
the same author; this repository is the Rust + Tauri rewrite.
