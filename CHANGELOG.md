# Changelog

All notable changes to Cliparo are recorded here. Version numbers follow
`vMAJOR.MINOR.PATCH` (semantic versioning):

- **PATCH** — bug fixes and small patches.
- **MINOR** — new features (backward compatible).
- **MAJOR** — incompatible breaking changes.

Documentation-only updates do not bump the version. Minor and major releases
get a GitHub Release; patch releases are recorded here only. Pre-release
suffixes (`-alpha`, `-beta`, `-rc`) are optional and used for unstable builds.

## [v0.6.0] - Unreleased

- Release the shortcut to paste while thumbnails are loading. Cliparo prepares up to two previews at once and prioritizes the selected card.
- Right-click a card to remove that entry from history. Opening the menu cancels release-to-paste for the current gesture.
- On Windows, holding V after clicking a card no longer types extra letters. Releasing V or Ctrl confirms the selection. Releasing Shift alone keeps the panel open so Esc can cancel without opening Task Manager or the Start menu.

## [v0.5.0] - 2026-12-30

### Added
- Installed copies check GitHub for stable releases at startup and every 15 minutes. The tray menu lets you check now or turn off automatic checks.
- When a newer release is available, click the update button beside the theme switch. Cliparo downloads the package, verifies its signature and version, then replaces the app and restarts. History and preferences stay in place. Windows keeps your installer type (EXE or MSI).
- If you're on v0.4.0 or earlier, install this release manually once. The button appears when a subsequent stable release is available.

### Changed
- Cliparo skips unchanged clipboard data and fetches long text when you preview it. The image thumbnail cache is limited to 16 MiB.
- Search matches Chinese phrases, symbols and paths, highlights matches in context and lets you clear the query in one click.

### Fixed
- Pressing Enter while a search is running waits for its results. Cancelled searches and input method composition no longer trigger a paste of the previous selection.

## [v0.4.0] - 2026-12-30

### Changed
- The search bar and up to ten clips float over the desktop. Cliparo uses
  Liquid Glass on macOS 26 and later, vibrancy on older Macs, and Windows
  Composition on Windows 11.
- Use the sun and moon switch beside the search field to change the background
  and text of the entire panel. Cliparo follows your system theme until you
  choose one, then remembers your choice.
- Scroll over a card to move the highlight and preview. Release `V` over a
  card to paste the highlighted clip. Move into a gap or off the grid before
  releasing to cancel. Keyboard users can confirm with `Enter`.
- On Windows and macOS 26 or later, the edge of the original card stretches
  toward the pointer, briefly joins the next card, then springs back. Thin
  highlights follow the rounded corners. The panel respects reduced motion
  and high contrast.

### Fixed
- Releasing `V` and Shift while holding Command or Ctrl no longer causes
  the next ordinary paste to reopen the panel.
- Windows now handles the wheel and number row while `Ctrl+Shift+V` is held.
  The release check accounts for screen scaling and transparent corners.
- Reopening the panel under a stationary pointer keeps the first clip selected.
- Previews fit above or below the controls on small displays. Windows file
  cards show the filename and keep the full path in the preview.

## [v0.3.2] - 2026-12-25

### Fixed
- Windows: the watchdog now detects a release even if V was already up at the first poll. A new panel session supersedes the previous watch.
- Windows: stale hook state after the release watchdog fired — when the system
  bypassed the hook and key-ups never reached the callback, `COMBO_ACTIVE` and
  the modifier tracking stayed set, so a later ordinary `Ctrl+V` was mistaken
  for a fresh trigger and reopened the panel. The watchdog now clears that
  state once it confirms the combo is released, and keeps waiting until the
  combo has finished or the release is confirmed.
- Windows: no more silent no-op injection into elevated windows — synthetic
  `Ctrl+V` is swallowed by UIPI there, so Cliparo now checks the foreground
  process elevation first, skips the injection and logs it, while the content
  is still written to the clipboard for a manual paste.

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
