# Security Policy

Cliparo stores clipboard content locally (which may contain sensitive information) and requests macOS Accessibility / Input Monitoring permissions. Please do **not** open public issues for security-related problems.

<sub>**English** · [简体中文](SECURITY_zh.md)</sub>

## Reporting a vulnerability

Please use GitHub's private vulnerability reporting:

<https://github.com/kamisheng/cliparo/security/advisories/new>

Please include:

- Affected version / commit
- Reproduction steps and expected behavior
- Impact (e.g. data leak, privilege escalation, arbitrary code execution)
- Optional: suggested fix

This is a personally maintained project; reports will be acknowledged and answered within a reasonable time. Please do not disclose details publicly until a fix is released.

## Supported versions

| Version | Supported |
|---|---|
| 0.2.x | ✅ |

## Known security boundaries (not vulnerabilities)

- The database is an **unencrypted SQLite** file at `~/Library/Application Support/com.kamisheng.cliparo/cliparo.db` (macOS). Any local user who can read that file can read the clipboard history.
- Relies on macOS Accessibility / Input Monitoring permissions; keys are not intercepted without authorization.
- Password fields, Secure Input, Windows elevated windows, and similar scenarios degrade silently by design.
- Installed builds check GitHub Releases at startup and every 15 minutes unless automatic checks are disabled in the tray menu. Checks and downloads send no clipboard data. There is no telemetry.
- Updates require a click. The app checks the package URL, verifies the signature against its embedded public key and requires the signed version to match the announced version. This check is separate from macOS notarization and Windows code signing.
