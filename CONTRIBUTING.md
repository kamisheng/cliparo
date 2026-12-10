# Contributing

Thank you for contributing to Cliparo. Please read the following guidelines before opening a PR.

<sub>**English** · [简体中文](CONTRIBUTING_zh.md)</sub>

## Scope

- Target platforms: macOS and Windows (both available).
- **No Linux / Wayland support**: global key interception is not feasible under Wayland's security model.
- No intercepting plain `Cmd/Ctrl+V`, no changing the "hold to pop up / release to paste" interaction — these are hard constraints of the project.

## Development environment

- macOS 14+ (Apple Silicon)
- Node.js 20+
- Rust stable (installed via `rustup`)
- Xcode Command Line Tools

```bash
npm install
npm run tauri dev
```

The first run requires granting **Accessibility** and **Input Monitoring** in System Settings → Privacy & Security.

## Pre-commit checks

```bash
npm run check                                  # Svelte / TypeScript
cd src-tauri && cargo fmt --check              # formatting
cd src-tauri && cargo clippy --all-targets     # lint
```

CI runs the same checks on PRs (see `.github/workflows/ci.yml`).

## Code signing (macOS)

Accessibility / Input Monitoring authorization is bound to the code signature, so in development mode [dev-run.sh](src-tauri/scripts/dev-run.sh) signs the binary with the `Cliparo Dev` self-signed certificate. That certificate only exists on the maintainer's machine:

- Without the certificate, `tauri dev` still runs, but re-authorizing may be needed after every rebuild;
- For packaging, use `APPLE_SIGNING_IDENTITY="-" npm run tauri build` (ad-hoc), or inject the real signing identity via Secrets in GitHub Actions.

## Never commit

- Any certificate (`.p12`), provisioning profile (`.mobileprovision`), notarization password, or API token
- Local database (`cliparo.db`), build artifacts (`target/`, `build/`)
- Unlicensed fonts, icons, screenshots, or other people's code

## PR guidelines

1. One PR does one thing, with a brief description of the change and how to verify it.
2. For changes involving native input, paste injection, or the database schema, describe the impact on existing behavior.
3. Commit messages should use a `feat:` / `fix:` / `docs:` / `chore:` prefix.
4. Submitting a PR means you agree to license your contribution under the [MIT License](LICENSE).
