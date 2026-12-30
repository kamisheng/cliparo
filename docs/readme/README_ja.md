<div align="center">

<img src="../../assets/Cliparo-Icon.png" alt="Cliparo" width="128">

# Cliparo

**⌘⇧V（Windows は Ctrl⇧V）を押して、選んで、離して、貼り付け。**

軽量でネイティブな操作感の macOS / Windows クリップボード履歴マネージャー。<br>
Tauri 2・Rust・Svelte 5 で構築。データは決してあなたのデバイスの外に出ません。

[![License: MIT](https://img.shields.io/badge/license-MIT-f4c430?style=flat-square)](../../LICENSE)
[![Platform: macOS 14+](https://img.shields.io/badge/platform-macOS%2014%2B-7fe3b8?style=flat-square&logo=apple&logoColor=black)](#はじめに)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-24c8db?style=flat-square&logo=windows&logoColor=black)](#はじめに)

<sub>[English](../../README.md) · [简体中文](README_zh.md) · [繁體中文](README_zh-TW.md) · **日本語** · [한국어](README_ko.md) · [Español](README_es.md)</sub>

<a href="https://github.com/kamisheng/cliparo/releases"><img alt="macOS 版をダウンロード" src="https://img.shields.io/badge/macOS%20%E7%89%88%E3%82%92%E3%83%80%E3%82%A6%E3%83%B3%E3%83%AD%E3%83%BC%E3%83%89-7fe3b8?style=for-the-badge&logo=apple&logoColor=black" height="40"></a>
<a href="../../docs/README.md"><img alt="ドキュメントを読む" src="https://img.shields.io/badge/%E3%83%89%E3%82%AD%E3%83%A5%E3%83%A1%E3%83%B3%E3%83%88-0e2a2d?style=for-the-badge" height="40"></a>

<br />

<img src="../assets/readme/hero.png" alt="Cliparo パネル：テキスト・コード・画像・PDF を含むダークガラス風のクリップボードグリッドが、カーソルの横に開き、前面アプリのフォーカスを奪わない。" width="1000" />

<sub>非アクティブ化パネルの UI プレビュー。すべての項目は元のフォーマットを保持します。</sub>

</div>

## Cliparo ができること

リンク、コード断片、スクリーンショット、ファイル —— コピーしたものの、
あとで必要になるのはその一つ前だった、という経験はありませんか。Cliparo は
その履歴をワンキーで呼び出せるようにします。

`⌘⇧V`（Windows は `Ctrl⇧V`）を押し続けると、カーソルの横にパネルが開きます。
**前面アプリのフォーカスは奪いません**。矢印キー、数字キー、またはその場で
検索して項目を選び、キーを離せば、元のフォーマットのまま今いた場所へ
貼り付けます。

インターセプトするのはこのショートカットだけ。通常の `⌘V` / `Ctrl V` は
一切遅延せず、パスワード欄もこれまで通り動作し、内容がアップロードされる
こともありません。

## 仕組み

<img src="../assets/readme/flow.png" alt="4 つのステップ：⌘⇧V を押し続けてパネルを開く。矢印・数字・検索で選ぶ。⌘ を離して貼り付け。このショートカットだけをインターセプトし、通常の ⌘V には影響しない。" width="1000" />

1. **`⌘⇧V`（Windows は `Ctrl⇧V`）を押し続けます。** グローバルフックが
   この組み合わせを検知して取り込み、カーソル付近にパネルを開きます。
   前面アプリはフォーカスを保ったままです。
2. **選びます。** 矢印キーでグリッドを移動、`1–9` でスロットへ直接ジャンプ、
   入力した文字は SQLite FTS5 の全文検索で履歴を絞り込みます。
3. **離します。** Cliparo はテキスト・HTML・RTF・画像・ファイルの元の
   フォーマットを復元し、合成キー入力で貼り付けます。
4. **履歴は端末内に保存。** 履歴はホームフォルダ内の SQLite データベースに
   保存されます。更新時にクリップボードの内容を送信することはありません。

## 機能

- **押して選び、離して貼る** —— パネルは**非アクティブ化ウィンドウ**なので、
  操作中のアプリは常にフォーカスを保持。クリックでの貼り付けにも対応。
- **ノイズゼロ** —— 取り込むのは `⌘⇧V` / `Ctrl⇧V` だけ。通常の `⌘V` /
  `Ctrl V` は無影響、セキュア入力のコンテキストでは自動的に退きます。
- **マルチフォーマット履歴** —— テキスト・HTML・RTF・画像・ファイルを
  元のフォーマットで保存・復元。
- **ローカル全文検索** —— SQLite FTS5 によるインクリメンタル検索。
- **ピン留め** —— よく使う項目をリストの先頭に固定。自動クリーンアップの
  対象外になります。
- **デフォルトでプライベート** —— `1Password`・`Keychain Access` からの
  コピーは既定で保存対象から除外されます。
- **アプリ内更新** —— v0.5.0 以降は新しい正式版があるとテーマ切り替えの横に更新ボタンが表示されます。クリックするとダウンロード後に署名とバージョンを検証し、履歴と設定を保持したまま更新して再起動します。v0.4.0 以前からは一度だけ手動でインストールしてください。
- **自動クリーンアップ** —— デフォルトで直近 500 件・90 日間を保持。

## はじめに

**要件：** macOS 14 以降（Apple Silicon）、または Windows 11（x64）。

**インストール（macOS）：** [Releases](https://github.com/kamisheng/cliparo/releases)
から最新の `.dmg` をダウンロードし、Cliparo を「アプリケーション」へ
ドラッグしてください。現在は公証されていないため、初回起動時に
「システム設定 → プライバシーとセキュリティ」で「このまま開く」が必要な
場合があります。

**初回起動時（macOS）：** プロンプトに従って **アクセシビリティ** と
**入力監視** の 2 つの権限を付与してください（どちらも「システム設定 →
プライバシーとセキュリティ」内）。この権限がないと Cliparo は `⌘⇧V` を
認識できませんが、通常のコピー＆ペーストには一切影響しません。

**ソースからビルド：** [Node.js](https://nodejs.org/) 20 以上と Rust stable
（[rustup](https://rustup.rs/) 経由）が必要です。

- macOS：Xcode Command Line Tools も必要です（`xcode-select --install`）。
- Windows：**Microsoft C++ Build Tools** も必要です —— Visual Studio Installer で
  「C++ によるデスクトップ開発」ワークロードを選択してください。WebView2 は
  Windows 11 に同梱されています。

```bash
git clone https://github.com/kamisheng/cliparo.git
cd cliparo
npm install
npm run tauri dev      # 開発モード（ホットリロード）
npm run tauri build    # macOS: .app / .dmg · Windows: .msi / .exe
```

初回ビルドは Rust の依存関係をコンパイルするため時間がかかります。Windows の
ビルド成果物は `src-tauri\target\release\bundle\` に出力されます。

署名の詳細とトラブルシューティングは
[スタートガイド](../../docs/getting-started.md) を参照してください。

## プライバシー設計

- すべてのデータはローカルのみ：
  - macOS：`~/Library/Application Support/com.kamisheng.cliparo/cliparo.db`
  - Windows：`%APPDATA%\com.kamisheng.cliparo\cliparo.db`
- 現時点では**暗号化されていない SQLite** です。履歴を完全に消すには
  Cliparo を終了してこのファイルを削除してください。
- インストール版は起動時と 15 分ごとに GitHub で更新を確認します。自動確認はメニューバーまたはシステムトレイで無効にできます。ダウンロードは更新ボタンを押したときのみ行われます。テレメトリーやクラッシュレポートの送信はありません。
- パスワード欄などのセキュア入力ではパネルを開かず、合成入力もしません。
  通常のペーストには影響しません。

## ドキュメント

| ガイド | 内容 |
|---|---|
| [スタートガイド](../../docs/getting-started.md) | インストール、権限、ソースからのビルド、macOS 署名 |
| [使い方](../../docs/usage.md) | ジェスチャー、全ショートカット、検索、ピン留め、設定 |
| [アーキテクチャ](../../docs/architecture.md) | パネル・イベントタップ・ストレージ・貼り付けエンジンの連携 |
| [FAQ とトラブルシューティング](../../docs/faq.md) | 権限、セキュア入力、Gatekeeper、データの場所 |

> 詳細ドキュメントは現在英語のみです。翻訳の PR を歓迎します。

## コントリビュート

Issue・ドキュメント改善・Pull Request を歓迎します。まず
[CONTRIBUTING.md](../../CONTRIBUTING.md) をご覧ください。セキュリティ上の
問題は [SECURITY.md](../../SECURITY.md) に従い、非公開で報告してください。

## 既知の制限

- ファイルタイルはシステムアイコンの代わりに拡張子を表示します。
- Linux / Wayland は対象外：Wayland のセキュリティモデルではグローバルな
  キーインターセプトは実現できません。
- Windows の昇格ウィンドウや一部のセキュア入力では合成ペーストを受け付け
  ません。
- 設定 UI は未実装のため、`max_items`・`expire_days`・`excluded_apps` は
  データベースの `settings` テーブルで変更します。

## ライセンス

[MIT](../../LICENSE)。サードパーティの依存関係とライセンスは
[THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md) を参照してください。
