# Getting started

This guide walks through installing Cliparo on macOS or Windows, granting the
macOS permissions it needs, building it from source, and removing it completely.

## Requirements

| | |
|---|---|
| macOS | 14 (Sonoma) or later on Apple Silicon (arm64) |
| Windows | 11 x64 — supported; see known limitations in the README |
| Linux / Wayland | Not supported, by design |

Cliparo is a tray app: it does not appear in the Dock or taskbar. On macOS the
panel never takes focus; on Windows it takes focus while open and returns it
before pasting.

## Install from a release (macOS)

1. Download the latest `.dmg` from
   [Releases](https://github.com/kamisheng/cliparo/releases).
2. Open the disk image and drag **Cliparo** into **Applications**.
3. Launch it from Applications.

The current builds are **not notarized by Apple**. On first launch, macOS may
block the app; open *System Settings → Privacy & Security*, scroll down and
click **Open Anyway**, then confirm.

## Install on Windows

Download the x64 `-setup.exe` or `.msi` from the
[latest release](https://github.com/kamisheng/cliparo/releases/latest).
Run one installer, then launch Cliparo. Test `Ctrl+Shift+V` in a regular
window. Windows blocks automatic paste into elevated applications.

## Upgrading

For v0.4.0 and earlier, quit Cliparo and install the latest stable release
once. On Windows use the same installer type as before. Starting with v0.5.0,
click the update button beside the theme switch when a newer stable version
is available. Cliparo verifies the download before replacing the app and
restarting. Your history and preferences remain in place. On macOS, launch
from Applications and check permissions again if the shortcut stops working.

## First-run permissions (macOS)

Cliparo needs two permissions to see `⌘⇧V` globally. You will be prompted on
first launch; you can also grant them manually:

1. **Accessibility** — *System Settings → Privacy & Security → Accessibility*
2. **Input Monitoring** — *System Settings → Privacy & Security → Input Monitoring*

Click the `+` button in each list and add **Cliparo.app**, or enable the
Cliparo entry that macOS adds after the prompt. Then **quit and relaunch**
Cliparo — macOS only applies these permissions on a fresh process.

> Without these permissions Cliparo cannot intercept the shortcut. Normal
> copying and pasting, including `⌘V`, are completely unaffected.

## Build from source

Prerequisites:

- [Node.js](https://nodejs.org/) 20 or later
- Rust stable via [rustup](https://rustup.rs/)
- macOS only: Xcode Command Line Tools (`xcode-select --install`)

```bash
npm install
npm run tauri dev      # development build with hot reload
npm run tauri build    # macOS: .app / .dmg · Windows: .msi / .exe
```

The development binary lives at
`src-tauri/target/debug/cliparo`; the bundled app and installer are written to
`src-tauri/target/release/bundle/`.

### macOS signing while developing

macOS ties Accessibility and Input Monitoring approvals to the code signature.
An unsigned binary therefore loses its permissions every time it is rebuilt.
For maintainers, [dev-run.sh](../src-tauri/scripts/dev-run.sh) re-signs the
debug binary with a local `Cliparo Dev` certificate before launching.

Contributors without that certificate can still run the app:

```bash
npm run tauri dev
```

The build falls back to an unsigned binary, but you may have to re-approve the
permissions after each rebuild. For a distributable build, pass an identity
explicitly, for example ad-hoc signing:

```bash
APPLE_SIGNING_IDENTITY="-" npm run tauri build
```

## Data and uninstall

History is stored in:

```
~/Library/Application Support/com.kamisheng.cliparo/cliparo.db
```

The database is unencrypted SQLite at this stage. To remove Cliparo completely:

1. Quit Cliparo from the menu-bar icon.
2. Drag **Cliparo.app** from Applications to the Trash.
3. Delete the `com.kamisheng.cliparo` folder under
   `~/Library/Application Support/`.
4. Optionally remove Cliparo from the Accessibility and Input Monitoring lists.

## Next steps

- [Using Cliparo](usage.md) — the full gesture and keyboard reference
- [FAQ & troubleshooting](faq.md) — when the panel does not open
