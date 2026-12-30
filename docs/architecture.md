# Architecture

How Cliparo is put together, and why it is built this way.

## Stack

| Layer | Choice |
|---|---|
| Shell | [Tauri 2](https://tauri.app) (macOS private API enabled) |
| Backend | Rust 2024 edition |
| Frontend | SvelteKit + Svelte 5 + TypeScript, built to static assets |
| Clipboard | [`clipboard-rs`](https://crates.io/crates/clipboard-rs) — text, HTML, RTF, images, files |
| Storage | `rusqlite` + SQLite with FTS5, WAL journal mode |
| Global input | macOS `CGEventTap` via `core-graphics` |
| Panel | `tauri-nspanel` (`NSPanel`) + `window-vibrancy` |
| Paste injection | `CGEvent` with a source-user-data marker |

## Process and window model

Cliparo is a single process with one hidden panel window:

```
┌────────────────────────────── macOS ──────────────────────────────┐
│  Cliparo.app (Accessory activation policy — no Dock icon)         │
│                                                                   │
│  ┌─ Rust ───────────────┐   events   ┌─ WebView (Svelte 5) ─────┐  │
│  │ CGEventTap thread    │ ─────────▶ │ routes/panel/+page.svelte│  │
│  │ clipboard watcher    │ ◀───────── │ grid, search, preview    │  │
│  │ SQLite + paste engine│  commands  └──────────────────────────┘  │
│  └──────────────────────┘                                         │
│          │ NSPanel: non-activating, vibrancy, positioned at cursor│
└──────────┼────────────────────────────────────────────────────────┘
           ▼
   synthetic ⌘V into the frontmost app
```

Because the activation policy is `Accessory` and the panel is built as a
non-activating `NSPanel`, opening it never changes the frontmost application.
The user keeps typing context in the app underneath.

## Module map

| Path | Responsibility |
|---|---|
| `src-tauri/src/input/` | Global key hook. `mac.rs` installs the `CGEventTap`, recognizes only `⌘⇧V`, swallows the combo, tracks modifier state and emits `ShowPanel` / `ConfirmPaste` / `HidePanel` on a channel. `win.rs` is a stub for `WH_KEYBOARD_LL`. |
| `src-tauri/src/clipboard.rs` | Checks the pasteboard change count or clipboard sequence number before reading formats. Captured items are hashed, filtered and stored. |
| `src-tauri/src/storage.rs` | SQLite schema and migrations, compact card summaries, FTS5 prefixes, literal matching, pinning, bounded thumbnails and cleanup. |
| `src-tauri/src/updater.rs` | Checks GitHub Releases for stable updates, validates the selected package and delegates signature verification and installation to Tauri. The panel receives progress and can request the offered version. |
| `src-tauri/src/paste.rs` | Restores an item's original formats to the pasteboard, then synthesizes `⌘V` with `PASTE_MARKER` in `kCGEventSourceUserData`. |
| `src-tauri/src/panel.rs` | Creates the `NSPanel`, applies vibrancy, positions it near the cursor with edge flipping on every monitor, converts to physical pixels. |
| `src-tauri/src/ipc.rs` | Commands for `get_items`, `get_item_text`, `get_item_image`, `get_file_icon`, `get_file_image`, `set_selection`, `paste_item`, `pin_item` and `delete_item`. |
| `src-tauri/src/lib.rs` | App setup, tray icon, IPC registration, wiring the input channel to the panel. |
| `src/routes/panel/+page.svelte` | The panel UI: grid, search box, hover preview, pin control, keyboard handling. |

## Event flow: one paste

1. `CGEventTap` (HID, head-insert) sees `V` keydown with `⌘` and `⇧` flags.
2. The callback only flips atomics and sends `InputEvent::ShowPanel` — no I/O,
   no locking that can block. macOS disables taps whose callback runs long, so
   the callback must stay trivial.
3. The worker thread shows the `NSPanel` near the cursor and focuses the search
   field inside the webview.
4. The frontend loads items through `get_items`, renders the grid, and reports
   the selected item id with `set_selection` whenever selection moves.
5. Releasing `V` (or `⌘`) sends `InputEvent::ConfirmPaste`. Even if another
   code path already closed the panel, the pending confirm is cleared so a
   paste never fires twice.
6. `paste.rs` writes the item's original formats to the pasteboard, moves focus
   back to the previous app, and posts `⌘V` whose events carry `PASTE_MARKER`.
7. The event tap sees the marker and passes the synthetic keystroke through
   untouched — otherwise Cliparo would swallow its own paste.

While the panel is open, other key events have `⌘`/`⇧` stripped before being
forwarded, so typing in the search box produces normal lowercase letters and
digits instead of shortcuts.

## Data model

```sql
items(
  id INTEGER PRIMARY KEY,
  kind TEXT,                -- text | html | rtf | image | files
  content_hash TEXT UNIQUE, -- dedupe key
  text TEXT,                -- searchable plain text
  payload BLOB,             -- original bytes (image / file payloads)
  formats_json TEXT,        -- available formats and metadata
  preview TEXT,
  source_app TEXT,
  source_bundle TEXT,
  created_at INTEGER,
  last_used_at INTEGER,
  use_count INTEGER,
  pinned INTEGER
)

items_fts USING fts5(text, content='items', content_rowid='id',
                     tokenize='unicode61')  -- kept in sync by triggers

settings(key TEXT PRIMARY KEY, value TEXT)
```

Defaults: `max_items = 500`, `expire_days = 90`,
`excluded_apps = ["1Password", "Keychain Access"]`. Cleanup deletes unpinned
items beyond the cap or older than the expiry window; pinned items are exempt.

## Design decisions worth knowing

- **Only one shortcut is intercepted.** Ordinary `⌘V` is never delayed, because
  a hold-to-wait design would add latency to every paste on the system.
- **Non-activating panel.** The hard requirement is receiving arrow keys without
  stealing focus. This drove the choice of `NSPanel` with
  `NonactivatingPanel` / `becomesKeyOnlyIfNeeded` behavior. On Windows the panel
  is a normal activating window (so search and IME work); it remembers the
  foreground window when it opens and hands focus back before pasting.
- **Marker-based anti-loop.** Synthetic paste events carry a unique marker in
  `kCGEventSourceUserData`; the tap lets them through by identity, not timing.
- **Callback discipline.** The tap callback only enqueues. Database queries,
  IPC and UI work happen on worker threads.
- **Selection ownership.** The backend keeps the selected item id reported by
  the frontend, so `ConfirmPaste` does not depend on the panel window still
  being alive (click-to-paste and `Enter` close it early).
- **Fixed signature for development.** Accessibility/Input Monitoring approvals
  are tied to the code signature, so the dev script re-signs every build with
  the same local certificate.

## Platform status

| Platform | Status |
|---|---|
| macOS 14+ (Apple Silicon) | Working: tap, panel, storage, multi-format paste |
| Windows | Working: `WH_KEYBOARD_LL` hook, panel with focus hand-back, `SendInput` paste |
| Linux / Wayland | Out of scope — global interception is not viable under Wayland |
