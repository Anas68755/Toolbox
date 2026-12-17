# 🧰 Ultimate Toolbox Pro — Rust Edition

A **privacy-first desktop toolkit** rewritten from Python (CustomTkinter) into **Rust + Tauri v2**: 63 tools across 11 categories, 10 languages, one small native window. No cloud sync, no analytics, no background tracking — API tools call third-party services only when you use them.

> Original Python edition: `Toolbox-manager-app` (same author). This repo is the full Rust/Tauri rewrite.

---

## Highlights

- **63 tools in 11 categories** — General, System, Files, Text, Security, Media, Calc & Time, Productivity, Developer, APIs, Data
- **10 languages with RTL support** — English, العربية, 中文, हिन्दी, Español, Français, বাংলা, Português, Русский, اردو — translations carried over from the original app
- **Native speed, tiny footprint** — Rust backend (Tauri v2), web frontend, no Electron/Chromium bundle
- **True black/red theme** with light/dark appearance and 4 font sizes, matching the original design
- **Command palette** (`Ctrl+K`), favorites (★), and recent-tools history
- **Offline-first** — everything except the "APIs" category works fully offline

## The 63 tools at a glance

| Category | Tools |
|---|---|
| **General** (3) | Dashboard, Settings, About |
| **System** (6) | System Information, Process Manager, Network Info, DNS Lookup, HTTP Headers, Time Zones |
| **Files** (8) | File Organizer, Duplicate Finder, Bulk Rename, Split & Merge, Checksum (SHA-256/512/1/MD-5), ZIP Tools, Base64 File, CSV ⇄ JSON |
| **Text** (7) | Text Counter, Text Transform, Text Diff (LCS), Encode/Decode (Base64/URL/Hex/Binary/Morse), JSON Tools, Regex Tester, URL Analyzer |
| **Security** (4) | Vault (AES-256-GCM), Password Generator, Text Hash, UUID Generator |
| **Media** (4) | Color Converter, Color Palette, QR Code, Image Tools |
| **Calc & Time** (5) | Calculator (safe parser — no eval), Unit Converter, Date & Time, Timer, Pomodoro |
| **Productivity** (3) | Todo List, Notes, Backup |
| **Developer** (4) | PolyBuild, Port Scanner, HTTP Client, Local LLM |
| **APIs** (16) | Weather, Currency, Translate, GeoIP, GitHub, Crypto Prices, News, URL Shortener, Fun APIs, AI Assistant, Dictionary, Countries, Public Holidays, Wikipedia, Books, ISS Tracker |
| **Data** (3) | Fake Data, Random Picker, Lorem Ipsum |

## Architecture

```
Toolbox/
├── src/                    # TypeScript frontend (Vite)
│   ├── app.ts              # shell: sidebar, palette, favorites, settings
│   ├── registry.ts         # the 63-tool manifest
│   ├── i18n.ts             # language runtime + RTL switching
│   ├── i18n-data.ts        # translations imported from the original app
│   ├── store.ts            # settings persistence
│   ├── ui.ts               # DOM helpers shared by every tool
│   ├── styles.css          # black/red theme, light mode, RTL
│   └── tools/              # one file per category, 63 pages
└── src-tauri/              # Rust backend (Tauri v2)
    └── src/lib.rs          # 25 commands: system info, processes, files,
                            # zip, checksums, hashing, HTTP client, port scan…
```

**Frontend ↔ backend split:** pure-computation tools (text, regex, colors, calendar…) run entirely in the webview; anything touching the OS (processes, disks, folders, hashing big files, ZIP, TCP scans, HTTP) goes through `invoke()` into Rust commands in `src-tauri/src/lib.rs`. The HTTP client uses `reqwest` with rustls — no OpenSSL dependency. File/folder pickers use the official `tauri-plugin-dialog`.

### Security notes

- **Vault**: AES-256-GCM, key derived with PBKDF2-SHA256 (210k iterations) in WebCrypto; the encrypted blob lives in local storage and can be exported/imported while staying encrypted. If you forget the master password, the data is gone.
- **ZIP extraction** rejects path traversal (`../`, absolute paths, drive letters).
- **Port scanner** is a plain TCP connect scan — use it only on hosts you own or have permission to test.
- **Calculator** uses a hand-written recursive-descent parser — `eval` is never called.
- **API keys** (OpenWeather, NewsAPI, GitHub, OpenAI…) are stored locally only and are sent exclusively to their own services.

## Local LLM

The **Local LLM** tool speaks the OpenAI chat-completions protocol, so it works with:

- **llama.cpp offline** — run `llama-server -m model.gguf --port 8080`, keep the URL `http://localhost:8080/v1` (default), no API key needed
- **Any OpenAI-compatible cloud** — enter the base URL (e.g. `https://api.openai.com/v1`) and key in Settings

## Data & backup

Settings, favorites, todos, notes and the vault live in the webview's local storage. The **Backup** tool exports/imports everything as a single JSON file (`ultimate_toolbox_backup.json`).

## Build it yourself

See **[BUILD.md](BUILD.md)** for the complete build instructions (dev mode, release installers, Linux dependencies, troubleshooting).

Short version:

```bash
npm install
npm run tauri dev      # develop
npm run tauri build    # release installer + binary
```

> If `cargo tauri` gives *"tauri is not a cargo command"*, that means the Tauri CLI isn't installed as a cargo subcommand — use the npm scripts above (`npm run tauri …`), or install it once with `cargo install tauri-cli`.

## Platform support

| Platform | Status |
|---|---|
| Windows 10/11 | ✅ EXE + NSIS installer |
| Linux (X11/Wayland) | ✅ deb / AppImage / RPM |
| macOS (Intel/Apple Silicon) | ✅ .app / .dmg |
| Android / iOS | 🧪 Tauri 2 mobile-ready (UI is responsive) |

Battery info is read from sysfs on Linux; on Windows/macOS it shows as unavailable.

## License

MIT — see [LICENSE](LICENSE). Copyright (c) 2026 Anas68755.

The translation dictionaries and the tool manifest were carried over from the original Python edition of Ultimate Toolbox Pro.
