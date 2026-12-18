<div align="center">

<img src="../../assets/Cliparo-Icon.png" alt="Cliparo" width="128">

# Cliparo

**按住 ⌘⇧V（Windows 上是 Ctrl⇧V），选择，松手，粘贴。**

轻量、原生质感的 macOS 与 Windows 剪贴板历史管理器。<br>
基于 Tauri 2、Rust 与 Svelte 5 构建，数据永不离开你的设备。

[![License: MIT](https://img.shields.io/badge/license-MIT-f4c430?style=flat-square)](../../LICENSE)
[![Platform: macOS 14+](https://img.shields.io/badge/platform-macOS%2014%2B-7fe3b8?style=flat-square&logo=apple&logoColor=black)](#快速开始)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-24c8db?style=flat-square&logo=windows&logoColor=black)](#快速开始)

<sub>[English](../../README.md) · **简体中文** · [繁體中文](README_zh-TW.md) · [日本語](README_ja.md) · [한국어](README_ko.md) · [Español](README_es.md)</sub>

<a href="https://github.com/kamisheng/cliparo/releases"><img alt="下载 macOS 版" src="https://img.shields.io/badge/%E4%B8%8B%E8%BD%BD%20macOS%20%E7%89%88-7fe3b8?style=for-the-badge&logo=apple&logoColor=black" height="40"></a>
<a href="../../docs/README.md"><img alt="阅读文档" src="https://img.shields.io/badge/%E9%98%85%E8%AF%BB%E6%96%87%E6%A1%A3-0e2a2d?style=for-the-badge" height="40"></a>

<br />

<img src="../assets/readme/hero.png" alt="Cliparo 面板：深色玻璃质感的剪贴板网格，包含文本、代码、图片与 PDF，在光标旁弹出且不抢当前 App 焦点。" width="1000" />

<sub>非激活面板的界面示意。每条记录都保留其原始格式。</sub>

</div>

## Cliparo 能做什么

复制一个链接、一段代码、一张截图、一个文件 —— 一小时后你需要的是上一条。
Cliparo 让这段历史只隔一个快捷键。

按住 `⌘⇧V`（Windows 上是 `Ctrl⇧V`），面板会在光标旁弹出，**不会抢走当前
App 的焦点**。用方向键、数字键或即时搜索选中一项，松开按键，Cliparo 就会以
原始格式把它粘贴回你刚才的位置。

只拦截这一个组合键。普通 `⌘V` / `Ctrl V` 完全没有延迟，密码框照常工作，任何
内容都不会上传。

## 工作方式

<img src="../assets/readme/flow.png" alt="四个步骤：按住 ⌘⇧V 打开面板；用方向键、数字或搜索选择；松开 ⌘ 粘贴；只拦截该快捷键，普通 ⌘V 不受影响。" width="1000" />

1. **按住 `⌘⇧V`**（Windows 上是 `Ctrl⇧V`）。全局钩子识别并吞下这个组合，
   在光标附近打开面板，前台 App 全程不会失去焦点。
2. **选择。** 方向键在网格中移动，`1–9` 直达对应槽位，输入文字则通过
   SQLite FTS5 全文搜索过滤历史。
3. **松手。** Cliparo 还原文本、HTML、RTF、图片或文件等原始格式，用合成
   按键完成粘贴。
4. **一切留在本地。** 历史保存在你主目录下的 SQLite 数据库中，没有网络
   请求，也没有遥测。

## 特性

- **按住即选，松手即贴** —— 面板是**非激活窗口**，当前 App 始终保有焦点；
  也可以直接点击条目粘贴。
- **零干扰** —— 只拦截 `⌘⇧V` / `Ctrl⇧V`，普通 `⌘V` / `Ctrl V` 不受影响；
  安全输入场景自动让路。
- **多格式历史** —— 文本、HTML、RTF、图片、文件，按原格式存储与还原。
- **本地全文搜索** —— SQLite FTS5 增量检索，输入即过滤。
- **Pin 置顶** —— 常用内容固定在列表顶部，且不会被自动清理。
- **默认隐私保护** —— `1Password`、`Keychain Access` 复制的内容不会入库；
  无网络请求、无遥测、无自动更新检查。
- **自动清理** —— 默认保留最近 500 条、90 天。

## 快速开始

**系统要求：** macOS 14+（Apple Silicon）或 Windows 11（x64）。

**安装（macOS）：** 从 [Releases](https://github.com/kamisheng/cliparo/releases)
下载最新的 `.dmg`，把 Cliparo 拖入「应用程序」。目前尚未公证，首次打开可能需要
在「系统设置 → 隐私与安全性」中点「仍要打开」。

**首次运行（macOS）：** 按提示授予 **辅助功能** 与 **输入监控** 两项权限（都在
「系统设置 → 隐私与安全性」中）。没有这两项权限，Cliparo 看不到 `⌘⇧V`；
普通的复制粘贴不受任何影响。

**从源码构建：** 需要 [Node.js](https://nodejs.org/) 20+ 与 Rust stable（用
[rustup](https://rustup.rs/) 安装）。

- macOS：还需要 Xcode Command Line Tools（`xcode-select --install`）。
- Windows：还需要 **Microsoft C++ 生成工具** —— 在 Visual Studio Installer 中勾选
  「使用 C++ 的桌面开发」工作负载；WebView2 运行时 Windows 11 已自带。

```bash
git clone https://github.com/kamisheng/cliparo.git
cd cliparo
npm install
npm run tauri dev      # 开发模式，热重载
npm run tauri build    # macOS: .app / .dmg · Windows: .msi / .exe
```

首次编译 Rust 依赖耗时较长属正常。Windows 的构建产物位于
`src-tauri\target\release\bundle\`。

签名说明与排错见[快速开始文档](../../docs/getting-started.md)。

## 隐私优先

- 所有数据只在本机：
  - macOS：`~/Library/Application Support/com.kamisheng.cliparo/cliparo.db`
  - Windows：`%APPDATA%\com.kamisheng.cliparo\cliparo.db`
- 当前为**未加密的 SQLite**。要彻底清除历史，退出 Cliparo 后删除该文件即可。
- 无网络请求、无遥测、无崩溃上报。
- 密码框等安全输入场景下不弹面板、不注入，普通粘贴不受影响。

## 文档

| 文档 | 内容 |
|---|---|
| [快速开始](../../docs/getting-started.md) | 安装、权限、从源码构建、macOS 签名 |
| [使用指南](../../docs/usage.md) | 手势、完整快捷键、搜索、Pin、设置项 |
| [架构说明](../../docs/architecture.md) | 面板、事件 tap、存储与粘贴引擎如何协作 |
| [常见问题](../../docs/faq.md) | 权限、安全输入、Gatekeeper、数据位置 |

> 详细文档目前以英文撰写，欢迎提交翻译 PR。

## 参与贡献

欢迎 Issue、文档改进与 Pull Request；动手前请阅读
[CONTRIBUTING.md](../../CONTRIBUTING.md)。安全问题请按
[SECURITY.md](../../SECURITY.md) 私下报告。

## 已知限制

- Windows 文件条目显示系统图标；复制后又被删除的文件回退为按扩展名取图标。
- 不支持 Linux / Wayland：Wayland 安全模型下无法实现全局按键拦截。
- Windows 提权窗口、部分安全输入场景无法接收合成粘贴。
- 暂无图形化设置界面，`max_items`、`expire_days`、`excluded_apps` 需通过
  数据库 `settings` 表调整。

## 许可证

[MIT](../../LICENSE)。第三方依赖及许可证见
[THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md)。
