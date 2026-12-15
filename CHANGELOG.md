# Changelog

All notable changes to Cliparo are recorded here. Version numbers follow
`vMAJOR.MINOR.PATCH` (semantic versioning):

- **PATCH** — bug fixes and small patches.
- **MINOR** — new features (backward compatible).
- **MAJOR** — incompatible breaking changes.

Documentation-only updates do not bump the version. Minor and major releases
get a GitHub Release; patch releases are recorded here only. Pre-release
suffixes (`-alpha`, `-beta`, `-rc`) are optional and used for unstable builds.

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