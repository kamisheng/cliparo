<div align="center">

<img src="assets/Cliparo-Icon.png" alt="Cliparo logo" width="128">

# Cliparo

**Hold ⌘⇧V (Ctrl⇧V on Windows). Pick. Release. Paste.**

A lightweight, native-feeling clipboard history manager for macOS and Windows.<br>
Built with Tauri 2, Rust and Svelte 5. Your clipboard never leaves your machine.

[![License: MIT](https://img.shields.io/badge/license-MIT-f4c430?style=flat-square)](LICENSE)
[![Platform: macOS 14+](https://img.shields.io/badge/platform-macOS%2014%2B-7fe3b8?style=flat-square&logo=apple&logoColor=black)](#get-started)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-24c8db?style=flat-square&logo=windows&logoColor=black)](#get-started)
[![Built with Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square&logo=tauri&logoColor=black)](https://tauri.app)
[![Svelte 5](https://img.shields.io/badge/Svelte-5-ff3e00?style=flat-square&logo=svelte&logoColor=white)](https://svelte.dev)

<sub>**English** · [简体中文](docs/readme/README_zh.md) · [繁體中文](docs/readme/README_zh-TW.md) · [日本語](docs/readme/README_ja.md) · [한국어](docs/readme/README_ko.md) · [Español](docs/readme/README_es.md)</sub>

<a href="https://github.com/kamisheng/cliparo/releases"><img alt="Download for macOS" src="https://img.shields.io/badge/Download%20for%20macOS-7fe3b8?style=for-the-badge&logo=apple&logoColor=black" height="40"></a>
<a href="docs/README.md"><img alt="Read the docs" src="https://img.shields.io/badge/Read%20the%20docs-0e2a2d?style=for-the-badge" height="40"></a>

<br />

<img src="docs/assets/readme/hero.png" alt="The Cliparo panel: a dark glass grid of clipboard items — text, code, an image, a PDF — opened next to the cursor while the current app keeps focus." width="1000" />

<sub>UI preview of the non-activating panel. Every item keeps its original format.</sub>

</div>

## What Cliparo does

Copy something — a link, a snippet, a screenshot, a file. An hour later you need
the one before it. Cliparo keeps that history one keystroke away.

Hold `⌘⇧V` (`Ctrl⇧V` on Windows) to open the panel near the pointer. Scroll
on a card to change the selection and see its preview. Release `V` over a card
to paste the highlighted item in its original format. Move off the cards before
releasing to cancel.

Only this one shortcut is intercepted. Normal `⌘V` / `Ctrl V` is never delayed,
password fields keep working exactly as before, and nothing is ever uploaded.

## How it works

<img src="docs/assets/readme/flow.png" alt="Open the panel, select a clip, and paste. Regular paste shortcuts still work." width="1000" />

1. **You hold `⌘⇧V`** (or `Ctrl⇧V`). A global hook sees the combo, swallows it,
   and opens the panel near your cursor. On macOS the frontmost app never loses
   focus; on Windows the panel takes focus for typing and returns it before the
   paste.
2. **You pick.** Hover or scroll over a card, move with the arrow keys, or use
   `1–9` and `0` to select one of the ten slots when the search field is empty.
3. **You paste.** Release `V` or `⌘` / `Ctrl` over a card, click a card, or press
   `Enter` to confirm a keyboard selection. `Esc` cancels.
4. **History stays local.** Your clips live in a SQLite database in your home
   folder. Cliparo never sends clipboard contents to GitHub.

## Features

- **Glass cards** stretch toward the pointer and spring back as you move between
  items. The sun and moon switch changes the background and text together.
  Cliparo remembers your choice.
- **Zero interference** — only `⌘⇧V` / `Ctrl⇧V` is intercepted. Normal `⌘V` /
  `Ctrl V` is untouched, and Secure Input contexts (password fields) degrade
  silently.
- **Multi-format history** — text, HTML, RTF, images and files are stored with
  their original formats and restored on paste.
- **Local full-text search** — SQLite FTS5 incremental search, results as you type.
- **Pin favorites** — keep frequently used items at the top of the list.
- **Private by default** — content copied from `1Password` and `Keychain Access`
  (macOS) is excluded by default. Cliparo has no telemetry.
- **Signed updates** — starting with v0.5.0, a button beside the theme switch
  appears when a newer stable release is available. Click it to download,
  verify, install and restart. Your history and preferences stay in place.
  If you use v0.4.0 or earlier, install the latest version manually once.
- **Automatic cleanup** — keeps the most recent 500 items for 90 days by
  default (pinned items are never cleaned).

## Get started

**Requirements:** macOS 14+ on Apple Silicon, or Windows 11 x64.

**Install on Windows** by downloading either the x64 `-setup.exe` or the `.msi`
from [the latest release](https://github.com/kamisheng/cliparo/releases/latest).
Run one installer and follow the prompts.

**Install (macOS):** grab the latest `.dmg` from
[Releases](https://github.com/kamisheng/cliparo/releases) and drag Cliparo into
Applications. The app is not notarized yet, so the first launch may require
*System Settings → Privacy & Security → Open Anyway*.

**First run (macOS):** grant two permissions when prompted — *Accessibility* and
*Input Monitoring* (both under *System Settings → Privacy & Security*). Without
them Cliparo cannot see `⌘⇧V`; normal copying and pasting are unaffected.

**Build from source:** you need [Node.js](https://nodejs.org/) 20+ and Rust
stable (via [rustup](https://rustup.rs/)).

- macOS: Xcode Command Line Tools (`xcode-select --install`).
- Windows: **Microsoft C++ Build Tools** — select the "Desktop development with
  C++" workload in the Visual Studio Installer. WebView2 is preinstalled on
  Windows 11.

```bash
git clone https://github.com/kamisheng/cliparo.git
cd cliparo
npm install
npm run tauri dev      # development, with hot reload
npm run tauri build    # macOS: .app / .dmg · Windows: .msi / .exe
```

The first build compiles the Rust dependencies and takes a while. Windows
bundles land in `src-tauri\target\release\bundle\`.

Details, signing notes and troubleshooting live in the
[getting-started guide](docs/getting-started.md).

## Privacy by design

- All data stays on your machine:
  - macOS: `~/Library/Application Support/com.kamisheng.cliparo/cliparo.db`
  - Windows: `%APPDATA%\com.kamisheng.cliparo\cliparo.db`
- The database is **unencrypted SQLite** at this stage. To wipe your history
  completely, quit Cliparo and delete that file.
- Installed builds check GitHub at startup and every 15 minutes. Turn off
  automatic checks in the tray menu to check manually. Packages download
  only when you click Update. No telemetry or crash reporting.
- Sensitive contexts (password fields, Secure Input) degrade silently: no panel,
  no interception, normal paste unaffected.

## Documentation

| Guide | What's inside |
|---|---|
| [Getting started](docs/getting-started.md) | Install, permissions, building from source, macOS signing |
| [Using Cliparo](docs/usage.md) | The gesture, every shortcut, search, pinning, settings |
| [Architecture](docs/architecture.md) | How the panel, event tap, storage and paste engine fit together |
| [FAQ & troubleshooting](docs/faq.md) | Permissions, Secure Input, Gatekeeper, data location |

## Community

- **[Issues](https://github.com/kamisheng/cliparo/issues)** — report a bug or
  request a feature.
- **[Discussions](https://github.com/kamisheng/cliparo/discussions)** — share
  feedback and usage tips.

## Contributing

Bug reports, documentation improvements and pull requests are all welcome —
please read [CONTRIBUTING.md](CONTRIBUTING.md) first. Security issues follow
[SECURITY.md](SECURITY.md) and should be reported privately.

## Known limitations

- Windows support is functional: the `WH_KEYBOARD_LL` hook, the panel, file
  icons and the `SendInput` paste injection are implemented. Elevated
  (administrator) windows cannot receive the synthetic paste.
- Linux / Wayland is out of scope: global key interception is not feasible
  under the Wayland security model.
- Elevated Windows windows and some Secure Input contexts cannot receive the
  synthetic paste.
- There is no settings UI yet; `max_items`, `expire_days` and `excluded_apps`
  are adjusted through the database `settings` table.

## License

[MIT](LICENSE). Third-party dependencies and their licenses are listed in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
