# Using Cliparo

Everything you can do with the panel, the gesture, and the settings.

## The gesture

1. **Hold `⌘⇧V`** (`Ctrl+Shift+V` on Windows). The panel opens instantly next
   to your cursor (it flips sideways when you are near a screen edge). On macOS
   the app you are working in keeps focus — the panel never activates. On
   Windows the panel takes focus while it is open and hands it back right
   before the paste.
2. **Select a clip** by hovering over a card or scrolling on it. The preview
   follows the highlighted clip, even when the pointer stays still.
3. **Release `V`** (or `⌘` / `Ctrl`) with the pointer over a card to paste
   the highlighted clip. You can also click a card or press `Enter` after
   selecting with the keyboard.
4. **Cancel** with `Esc` or release in a gap or outside the cards.

Use the sun and moon switch next to search to change the panel colors.
Cliparo follows the system appearance until you choose a mode.

## Keyboard reference

On macOS, Cliparo strips the shortcut modifiers so you can type to search.
On Windows, use the top-row digits, arrows, or mouse while holding the
shortcut. To search with ordinary text input, open the panel from the tray.

| Key | Action |
|---|---|
| `←` `→` | Move selection one item left / right |
| `↑` `↓` | Move selection one row up / down (5 columns per row) |
| `1`–`9`, `0` | Jump to slots 1–10 while the search box is empty |
| `Enter` | Paste the selected item |
| `Esc` | Close the panel without pasting |
| any letters | Type to search history (macOS only while the combo is held) |

While a large image or file is being loaded for pasting, the panel locks and
only `Esc` is accepted (it cancels the pending paste).

## Search

- Type a word prefix, a Chinese phrase, punctuation or a path. The grid shows
  up to ten results and highlights matches. It refreshes after an 80 ms pause.
  Pressing `Enter` immediately waits for the new results before pasting.
- Searching filters the grid; clearing the query restores the full history.
- Pinned items always appear first.

## Item types and formats

Cliparo stores every clipboard change with its original formats and restores
them on paste:

| Type | Stored | Restored on paste |
|---|---|---|
| Text | Plain text | Plain text |
| HTML | HTML + plain-text fallback | Rich formatting |
| RTF | RTF + plain-text fallback | Rich formatting |
| Image | PNG bitmap + thumbnail | Image on the clipboard |
| Files | File paths + icons | File references |

Duplicate content is deduplicated: copying the same thing again moves the
existing entry to the top and bumps its use count.

## Pinning

Hover an item and click the pin button to toggle **pinned**. Pinned items:

- Always sort to the top of the list (and of search results).
- Are never removed by automatic cleanup.

## Updates

Installed copies check GitHub for stable releases at startup and every 15
minutes. The tray menu offers a manual check and an automatic check toggle.
When the update button appears next to the theme switch, click it to download
and install. Cliparo checks the package signature and version before replacing
the application. History and preferences stay in place. If a download fails,
click the retry button. You can close the panel while the download runs.

## Settings

The `settings` table stores preferences in the local database.
On macOS the path is `~/Library/Application Support/com.kamisheng.cliparo/cliparo.db`.

| Key | Default | Meaning |
|---|---|---|
| `max_items` | `500` | Maximum number of unpinned items kept (hard cap 100 000) |
| `expire_days` | `90` | Delete unpinned items older than this many days (`0` disables) |
| `excluded_apps` | `["1Password", "Keychain Access"]` | JSON array of app names whose copied content is never stored |
| `auto_update_checks` | `true` | Check stable releases periodically. Use the tray menu to change this. |

Example — raise the history limit to 2 000 items:

```sql
INSERT INTO settings (key, value) VALUES ('max_items', '2000')
  ON CONFLICT(key) DO UPDATE SET value = excluded.value;
```

Quit Cliparo before editing the database, e.g. with
`sqlite3 "$HOME/Library/Application Support/com.kamisheng.cliparo/cliparo.db"`.

## Privacy behavior

- Content copied from apps in `excluded_apps` never touches the database.
- When a password field or any Secure Input context is active, Cliparo stays
  completely silent: no panel, no interception, normal paste unaffected.
- Update requests send no clipboard contents. Cliparo has no telemetry.
