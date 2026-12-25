# Changelog

All notable changes to Cliparo are recorded here. Version numbers follow
`vMAJOR.MINOR.PATCH` (semantic versioning):

- **PATCH** — bug fixes and small patches.
- **MINOR** — new features (backward compatible).
- **MAJOR** — incompatible breaking changes.

Documentation-only updates do not bump the version. Minor and major releases
get a GitHub Release; patch releases are recorded here only. Pre-release
suffixes (`-alpha`, `-beta`, `-rc`) are optional and used for unstable builds.

## [v0.3.1] - 2026-12-25

### Fixed
- Windows: rolls up all fixes from v0.3.1-beta.1 through beta.5 — focus
  restoration before paste, panel not closing under hotkey auto-repeat,
  fallback when the selection was not reported before release, and search-box
  pollution from the repeated trigger combo; the beta.5 diagnostics were
  removed. Verified in a VM: long press, short press, arrow selection, hover
  selection, focus restoration and clipboard de-duplication all work.

## [v0.3.1-beta.5] - 2026-12-25

### Diagnostics
- Windows: add event logging to the keyboard hook and the release watchdog
  (full key-event trace plus watchdog start/exit/confirm) to track down the
  occasional lost key-release seen in the VM. No functional change.

## [v0.3.1-beta.4] - 2026-12-25

### Fixed
- Windows: while the hotkey is held, keyboard auto-repeat can bypass the global
  hook and land on the panel, where WebView treats the repeated `Ctrl+Shift+V`
  as paste and fills the search box with copied clipboard text over and over (so
  the query matches nothing and the reported selection drops to zero). The panel
  frontend now swallows the trigger combo, keeping the search box clean while the
  hotkey is held.

## [v0.3.1-beta.3] - 2026-12-25

### Fixed
- Windows: releasing the hotkey did nothing — when the panel's selection has not
  been reported to the backend yet, paste now falls back to the newest item
  (the panel's default selection); selection reporting is also logged to help
  tracing.

## [v0.3.1-beta.2] - 2026-12-25

### Fixed
- Windows: holding the hotkey for more than a second left the panel open without
  pasting — key auto-repeat while held makes the system bypass the LL hook, so
  the release keyup never reaches the callback. The panel now has a background
  watchdog that polls the system key state and confirms the paste once the combo
  is released; the hook thread also runs at higher priority to reduce the chance
  of being bypassed.

## [v0.3.1-beta.1] - 2026-12-23

### Fixed
- Windows: focus restore before pasting — the panel is now hidden synchronously
  and the previously active window is brought back to the foreground before
  the synthetic `Ctrl+V` is sent, so the paste no longer lands in the panel's
  own search box. Foreground restore now attaches to the foreground thread's
  input queue and retries, which gets around the Windows foreground lock.
- Windows: the clipboard watcher no longer attributes clipboard changes to
  Cliparo when its own panel is the foreground window.

### Build
- Release: pre-release versions carry a suffix that WiX MSI does not accept, so
  Windows builds only the NSIS installer for pre-releases, and the release is
  marked as prerelease.

## [v0.3.0] - 2026-12-18

### Added
- Windows: file icons — file entries show the Windows shell icon (system image
  list, 256 px source, scaled to the tile) instead of a plain extension label;
  files that no longer exist fall back to the icon registered for their
  extension.
- Windows: release installers — the release workflow now builds the Windows x64
  packages (`.msi` and NSIS `-setup.exe`) alongside the macOS `.dmg`, and the
  Windows bundle embeds the WebView2 bootstrapper.
- Single instance — starting Cliparo again while it is running shows the panel
  of the existing instance instead of registering a second global key hook.

## [v0.2.2] - 2026-12-15

### Added
- Rubber-band bounce on the text big preview — scrolling past the top/bottom
  edge, or when the content exactly fills the preview, pulls the text with an
  Apple rubber-band curve and springs back on release; continuous scrolling is
  supported.

## [v0.2.1] - 2026-12-10

### Added
- Windows: panel focus restore and foreground app detection — the panel remembers
  the foreground window when it opens and restores focus before pasting.

### Changed
- README: added build/run instructions for macOS and Windows; updated the Windows
  usage documentation.

## [v0.2.0] - 2026-12-09

### Added
- Windows global key hook (`WH_KEYBOARD_LL`) — Cliparo now works on Windows.
- Input module refactored into a cross-platform state machine.
- CI: added Windows checks.

## [v0.1.3] - 2026-12-09

### Fixed
- Release workflow: removed unconfigured signing variables so official releases
  can be published.

### Changed
- README updated to cover both macOS and Windows.

## [v0.1.2] - 2026-12-08

### Changed
- Code cleanup: unified rustfmt style, trimmed comments, reordered imports.
  No functional changes.

## [v0.1.1] - 2026-12-08

### Added
- Initial release (macOS): global key hook (`CGEventTap`), non-activating panel,
  search, Pin, multi-format paste (text / HTML / RTF / image / files).
- SQLite + FTS5 storage (WAL mode), excluded-apps list.
- CI / Release workflows, issue templates, multi-language READMEs, English docs.