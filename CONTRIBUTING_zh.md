# 参与贡献

感谢你愿意参与 Cliparo。提交 PR 前请先阅读以下约定。

<sub>**简体中文** · [English](CONTRIBUTING.md)</sub>

## 范围

- 目标平台：macOS 与 Windows（均已可用）。
- **不接受 Linux / Wayland 支持**：全局键拦截在 Wayland 安全模型下不可行。
- 不拦截普通 `Cmd/Ctrl+V`、不改「按住弹出 / 松手粘贴」的交互，这是项目的硬约束。

## 开发环境

- macOS 14+（Apple Silicon）
- Node.js 20+
- Rust stable（`rustup` 安装）
- Xcode Command Line Tools

```bash
npm install
npm run tauri dev
```

首次运行需在「系统设置 → 隐私与安全性」中授权 **辅助功能** 和 **输入监控**。

## 提交前检查

```bash
npm run check                                  # Svelte / TypeScript
cd src-tauri && cargo fmt --check              # 格式
cd src-tauri && cargo clippy --all-targets     # lint
```

CI 会在 PR 上跑同样的检查（见 `.github/workflows/ci.yml`）。

## 签名说明（macOS）

辅助功能 / 输入监控授权与签名绑定，因此开发模式下 [dev-run.sh](src-tauri/scripts/dev-run.sh) 会用 `Cliparo Dev` 自签证书签名二进制。该证书只存在于维护者本机：

- 没有证书时 `tauri dev` 仍可运行，但每次重编译可能需要重新授权；
- 打包请使用 `APPLE_SIGNING_IDENTITY="-" npm run tauri build`（ad-hoc），或在 GitHub Actions 中通过 Secrets 注入正式签名。

## 不要提交

- 任何证书（`.p12`）、描述文件（`.mobileprovision`）、公证密码、API Token
- 本地数据库（`cliparo.db`）、构建产物（`target/`、`build/`）
- 未经授权的字体、图标、截图或他人代码

## PR 约定

1. 一个 PR 只做一件事，附带简短的变更说明与验证方式。
2. 涉及原生输入、粘贴注入、数据库结构的改动，请说明对现有行为的影响。
3. 提交信息建议使用 `feat:` / `fix:` / `docs:` / `chore:` 前缀。
4. 提交即表示你同意以 [MIT License](LICENSE) 授权你的贡献。
