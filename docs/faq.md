# FAQ & troubleshooting

## The panel does not open

Check, in order:

1. **Is Cliparo running?** It lives in the menu bar, not the Dock. Look for
   the icon in the menu bar and make sure the app was not quit.
2. **Are both permissions granted?** *System Settings → Privacy & Security →
   Accessibility* and *→ Input Monitoring* must list **Cliparo**. Missing
   Input Monitoring is the most common cause: the app runs, but the global
   event tap is never created.
3. **Did you relaunch after granting?** macOS applies these permissions only to
   a fresh process. Quit Cliparo and open it again.
4. **Did you rebuild from source?** Each rebuild changes the binary's signature;
   macOS may drop the approval. Re-add the binary under both privacy lists, or
   use the `Cliparo Dev` certificate described in
   [Getting started](getting-started.md#macos-signing-while-developing).
5. **Is a password field focused?** In Secure Input contexts macOS can suspend
   the event tap; the panel will not open there. This is expected. Switch to a
   normal text field and try again.

If the panel opens but nothing pastes, see the next question.

## Releasing does not paste

- Keep the pointer over a card when releasing `V` or `⌘` / `Ctrl`. Releasing
  in the gap between cards or outside them cancels the paste. Press `Enter`
  to confirm a keyboard selection regardless of the pointer position.
- A large image or file may take a moment to restore; the panel shows a loading
  state and ignores keys except `Esc` until it finishes.
- Some apps (terminals with bracketed paste, remote desktops, apps running as a
  different user) may ignore synthetic keystrokes. Try pasting first into
  TextEdit to confirm the clipboard content itself is correct.

## Does Cliparo intercept normal `⌘V`?

No. Only the exact `⌘⇧V` combination is swallowed. Every other keystroke,
including plain `⌘V`, passes through untouched and with no added latency.

## Does it work in password fields?

Cliparo does not try to read or paste into Secure Input contexts. Password
managers and login fields keep behaving exactly as they did before; Cliparo
simply stays out of the way there.

## Is my clipboard uploaded anywhere?

No. Clipboard history stays in a local file. Cliparo has no telemetry.
Installed builds contact GitHub at startup and every 15 minutes for release
metadata. You can disable automatic checks in the tray menu. Update downloads
start only after you click the update button.

## Why don't I see an update button?

The button appears beside the theme switch only when a newer stable version
is available. Use the tray menu to check now. On v0.4.0 or earlier, install
the [latest release](https://github.com/kamisheng/cliparo/releases/latest)
manually once. Debug builds do not replace themselves.

## Where is my data, and is it encrypted?

```
~/Library/Application Support/com.kamisheng.cliparo/cliparo.db
```

It is an **unencrypted SQLite** database at this stage: any local process
running as your user can read it. To erase history, quit Cliparo and delete the
file (or the whole `com.kamisheng.cliparo` folder).

## How do I change the history limit or expiry?

There is no settings UI yet. Edit the `settings` table while Cliparo is quit —
see [Using Cliparo](usage.md#settings). Keys: `max_items` (default 500),
`expire_days` (default 90), `excluded_apps` (JSON array).

## Why is content from some apps missing?

`1Password` and `Keychain Access` are excluded by default: their copied content
is never stored. Add or remove app names in `excluded_apps` to change this.

## macOS says the app is damaged or cannot be opened

Release builds are not notarized yet. Open *System Settings → Privacy &
Security*, scroll to the security section, and click **Open Anyway** for
Cliparo. If the dialog only offers *Move to Trash*, run:

```bash
xattr -dr com.apple.quarantine /Applications/Cliparo.app
```

## The panel appears on another screen or in an odd spot

The panel opens next to the mouse cursor and flips to stay inside the screen
when near an edge. Multi-monitor coordinates are converted to physical pixels;
if placement looks wrong on your layout, please open an issue with your display
arrangement and macOS version.

## Does it work on Windows or Linux?

- **Windows 11 x64** supports the global shortcut, file icons, and automatic
  paste. For an elevated target, Cliparo restores the clip to the clipboard
  so you can paste it manually with `Ctrl+V`.
- **Linux / Wayland:** not supported and not planned — global key interception
  is not feasible under the Wayland security model.

## How do I uninstall Cliparo?

Quit it from the menu bar, drag `Cliparo.app` to the Trash, then delete
`~/Library/Application Support/com.kamisheng.cliparo/`. You can also remove
Cliparo from the Accessibility and Input Monitoring lists.

## Still stuck?

Open an [issue](https://github.com/kamisheng/cliparo/issues) with your macOS
version, chip, Cliparo version, and what you tried. Security problems should go
through [SECURITY.md](../SECURITY.md), not public issues.
