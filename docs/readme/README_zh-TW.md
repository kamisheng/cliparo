<div align="center">

<img src="../../assets/Cliparo-Icon.png" alt="Cliparo" width="128">

# Cliparo

**按住 ⌘⇧V（Windows 上是 Ctrl⇧V），選擇，放開，貼上。**

輕巧、原生質感的 macOS 與 Windows 剪貼簿歷史管理工具。<br>
以 Tauri 2、Rust 與 Svelte 5 打造，資料永遠不會離開你的裝置。

[![License: MIT](https://img.shields.io/badge/license-MIT-f4c430?style=flat-square)](../../LICENSE)
[![Platform: macOS 14+](https://img.shields.io/badge/platform-macOS%2014%2B-7fe3b8?style=flat-square&logo=apple&logoColor=black)](#快速開始)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-24c8db?style=flat-square&logo=windows&logoColor=black)](#快速開始)

<sub>[English](../../README.md) · [简体中文](README_zh.md) · **繁體中文** · [日本語](README_ja.md) · [한국어](README_ko.md) · [Español](README_es.md)</sub>

<a href="https://github.com/kamisheng/cliparo/releases"><img alt="下載 macOS 版" src="https://img.shields.io/badge/%E4%B8%8B%E8%BC%89%20macOS%20%E7%89%88-7fe3b8?style=for-the-badge&logo=apple&logoColor=black" height="40"></a>
<a href="../../docs/README.md"><img alt="閱讀文件" src="https://img.shields.io/badge/%E9%96%B1%E8%AE%80%E6%96%87%E4%BB%B6-0e2a2d?style=for-the-badge" height="40"></a>

<br />

<img src="../assets/readme/hero.png" alt="Cliparo 面板：深色玻璃質感的剪貼簿格狀清單，包含文字、程式碼、圖片與 PDF，在游標旁出現且不搶走目前 App 的焦點。" width="1000" />

<sub>非啟用視窗的介面示意。每一筆記錄都保留原始格式。</sub>

</div>

## Cliparo 能做什麼

複製一個連結、一段程式碼、一張截圖、一個檔案 —— 一小時後你需要的是上一筆。
Cliparo 讓這段歷史只差一個快速鍵。

按住 `⌘⇧V`（Windows 上是 `Ctrl⇧V`），面板會在游標旁出現，**不會搶走目前
App 的焦點**。用方向鍵、數字鍵或即時搜尋選取一筆，放開按鍵，Cliparo 就會以
原始格式貼回你剛才的位置。

只攔截這一個組合鍵。一般 `⌘V` / `Ctrl V` 完全沒有延遲，密碼欄位照常運作，
任何內容都不會上傳。

## 運作方式

<img src="../assets/readme/flow.png" alt="四個步驟：按住 ⌘⇧V 開啟面板；用方向鍵、數字或搜尋選取；放開 ⌘ 貼上；只攔截該快速鍵，一般 ⌘V 不受影響。" width="1000" />

1. **按住 `⌘⇧V`**（Windows 上是 `Ctrl⇧V`）。全域鉤子辨識並吞下這個組合，
   在游標附近開啟面板，前景 App 全程不會失去焦點。
2. **選取。** 方向鍵在格狀清單中移動，`1–9` 直接跳到對應位置，輸入文字則以
   SQLite FTS5 全文搜尋過濾歷史。
3. **放開。** Cliparo 還原文字、HTML、RTF、圖片或檔案等原始格式，再以合成
   按鍵完成貼上。
4. **歷史保存在本機。** 剪貼簿歷史存放在個人目錄下的 SQLite 資料庫，更新時不會上傳剪貼簿內容。

## 功能

- **按住即選，放開即貼** —— 面板是**非啟用視窗**，目前 App 始終保有焦點；
  也可以直接點擊項目貼上。
- **零干擾** —— 只攔截 `⌘⇧V` / `Ctrl⇧V`，一般 `⌘V` / `Ctrl V` 不受影響；
  安全輸入情境自動讓開。
- **多格式歷史** —— 文字、HTML、RTF、圖片、檔案，依原格式儲存與還原。
- **本機全文搜尋** —— SQLite FTS5 增量檢索，輸入即過濾。
- **Pin 置頂** —— 常用內容固定在清單頂端，且不會被自動清理。
- **預設隱私保護** —— 預設排除從 `1Password` 和 `Keychain Access` 複製的內容。
- **應用程式內更新** —— 從 v0.5.0 起，發現新正式版時，日夜開關旁會顯示更新按鈕。點選後會下載並驗證簽章與版本，再取代程式並重新啟動，保留歷史和偏好設定。v0.4.0 及更早版本需先手動安裝一次。
- **自動清理** —— 預設保留最近 500 筆、90 天。

## 快速開始

**系統需求：** macOS 14+（Apple Silicon）或 Windows 11（x64）。

**安裝（macOS）：** 從 [Releases](https://github.com/kamisheng/cliparo/releases)
下載最新的 `.dmg`，將 Cliparo 拖進「應用程式」。目前尚未公證，第一次開啟可能需要
在「系統設定 → 隱私權與安全性」按「仍要打開」。

**首次執行（macOS）：** 依提示授予 **輔助使用** 與 **輸入監控** 兩項權限（都在
「系統設定 → 隱私權與安全性」）。少了這兩項，Cliparo 看不到 `⌘⇧V`；
一般的複製貼上不受任何影響。

**從原始碼建置：** 需要 [Node.js](https://nodejs.org/) 20+ 與 Rust stable（以
[rustup](https://rustup.rs/) 安裝）。

- macOS：還需要 Xcode Command Line Tools（`xcode-select --install`）。
- Windows：還需要 **Microsoft C++ 生成工具** —— 在 Visual Studio Installer 中勾選
  「使用 C++ 的桌面開發」工作負載；WebView2 執行階段 Windows 11 已內建。

```bash
git clone https://github.com/kamisheng/cliparo.git
cd cliparo
npm install
npm run tauri dev      # 開發模式，熱重載
npm run tauri build    # macOS: .app / .dmg · Windows: .msi / .exe
```

首次編譯 Rust 相依套件耗時較長屬正常。Windows 的建置產物位於
`src-tauri\target\release\bundle\`。

簽章說明與排錯請見[快速開始文件](../../docs/getting-started.md)。

## 隱私優先

- 所有資料只留在本機：
  - macOS：`~/Library/Application Support/com.kamisheng.cliparo/cliparo.db`
  - Windows：`%APPDATA%\com.kamisheng.cliparo\cliparo.db`
- 目前為**未加密的 SQLite**。要徹底清除歷史，結束 Cliparo 後刪除該檔案即可。
- 安裝版啟動後及每 15 分鐘向 GitHub 檢查更新，按下更新才會下載安裝檔。可在選單列或系統匣關閉自動檢查，改為手動檢查。無遙測、無當機回報。
- 密碼欄位等安全輸入情境不開啟面板、不注入，一般貼上不受影響。

## 文件

| 文件 | 內容 |
|---|---|
| [快速開始](../../docs/getting-started.md) | 安裝、權限、從原始碼建置、macOS 簽章 |
| [使用指南](../../docs/usage.md) | 手勢、完整快速鍵、搜尋、Pin、設定項 |
| [架構說明](../../docs/architecture.md) | 面板、事件 tap、儲存與貼上引擎如何協作 |
| [常見問題](../../docs/faq.md) | 權限、安全輸入、Gatekeeper、資料位置 |

> 詳細文件目前以英文撰寫，歡迎提交翻譯 PR。

## 參與貢獻

歡迎 Issue、文件改進與 Pull Request；動手前請先閱讀
[CONTRIBUTING.md](../../CONTRIBUTING.md)。安全性問題請依
[SECURITY.md](../../SECURITY.md) 私下回報。

## 已知限制

- 檔案條目暫顯示副檔名而非系統圖示。
- 不支援 Linux / Wayland：Wayland 安全模型下無法實作全域按鍵攔截。
- Windows 提權視窗、部分安全輸入情境無法接收合成貼上。
- 尚無圖形化設定介面，`max_items`、`expire_days`、`excluded_apps` 需透過
  資料庫 `settings` 表調整。

## 授權

[MIT](../../LICENSE)。第三方相依套件及授權見
[THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md)。
