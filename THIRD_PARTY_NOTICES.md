# 第三方组件与许可

Cliparo 以 [MIT License](LICENSE) 发布。以下直接依赖均为宽松许可证；完整依赖树以 `src-tauri/Cargo.lock` 与 `package-lock.json` 为准。

## Rust 依赖

| 组件 | 版本 | 许可证 |
|---|---|---|
| tauri / tauri-build | 2.x | Apache-2.0 OR MIT |
| tauri-nspanel | 2.1.x | MIT OR Apache-2.0 |
| window-vibrancy | 0.8.x | Apache-2.0 OR MIT |
| clipboard-rs | 0.3.x | MIT |
| rusqlite（内置 SQLite） | 0.43.x | MIT（SQLite 本身为 Public Domain） |
| serde / serde_json | 1.x | MIT OR Apache-2.0 |
| sha2 | 0.11.x | MIT OR Apache-2.0 |
| core-foundation / core-graphics | 0.10.x / 0.25.x | MIT OR Apache-2.0 |
| objc2 / objc2-foundation | 0.6.x / 0.3.x | MIT |
| objc2-app-kit | 0.3.x | Zlib OR Apache-2.0 OR MIT |

## 前端依赖

| 组件 | 版本 | 许可证 |
|---|---|---|
| Svelte | 5.x | MIT |
| SvelteKit / @sveltejs/adapter-static | 2.x / 3.x | MIT |
| Vite | 8.x | MIT |
| TypeScript | 6.x | Apache-2.0 |
| @tauri-apps/api / @tauri-apps/cli | 2.x | Apache-2.0 OR MIT |

## 关于 MPL-2.0 传递依赖

Rust 依赖树中包含少量 MPL-2.0 组件（`cssparser`、`cssparser-macros`、`dtoa-short`、`option-ext`、`selectors`）。它们以未修改的依赖形式使用；MPL-2.0 的义务仅作用于这些文件本身，不影响本项目以 MIT 发布。

## 重新生成清单

```bash
# Rust
cargo install cargo-license
cd src-tauri && cargo license --avoid-build-deps --tsv

# Node
npx license-checker --summary
```
