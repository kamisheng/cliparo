<div align="center">

<img src="../../assets/Cliparo-Icon.png" alt="Cliparo" width="128">

# Cliparo

**⌘⇧V (Windows 는 Ctrl⇧V) 를 누르고, 고르고, 놓고, 붙여넣기.**

가볍고 네이티브한 느낌의 macOS · Windows 클립보드 히스토리 매니저.<br>
Tauri 2, Rust, Svelte 5 로 만들었으며, 데이터는 절대 내 기기 밖으로 나가지 않습니다.

[![License: MIT](https://img.shields.io/badge/license-MIT-f4c430?style=flat-square)](../../LICENSE)
[![Platform: macOS 14+](https://img.shields.io/badge/platform-macOS%2014%2B-7fe3b8?style=flat-square&logo=apple&logoColor=black)](#시작하기)
[![Platform: Windows 11](https://img.shields.io/badge/platform-Windows%2011-24c8db?style=flat-square&logo=windows&logoColor=black)](#시작하기)

<sub>[English](../../README.md) · [简体中文](README_zh.md) · [繁體中文](README_zh-TW.md) · [日本語](README_ja.md) · **한국어** · [Español](README_es.md)</sub>

<a href="https://github.com/kamisheng/cliparo/releases"><img alt="macOS 버전 받기" src="https://img.shields.io/badge/Download%20for%20macOS-7fe3b8?style=for-the-badge&logo=apple&logoColor=black" height="40"></a>
<a href="../../docs/README.md"><img alt="문서 읽기" src="https://img.shields.io/badge/%EB%AC%B8%EC%84%9C-0e2a2d?style=for-the-badge" height="40"></a>

<br />

<img src="../assets/readme/hero.png" alt="Cliparo 패널: 텍스트, 코드, 이미지, PDF 로 구성된 다크 글래스 클립보드 그리드가 커서 옆에 열리며 현재 앱의 포커스를 빼앗지 않는다." width="1000" />

<sub>비활성화 패널의 UI 미리보기. 모든 항목은 원래 형식을 그대로 유지합니다.</sub>

</div>

## Cliparo 가 하는 일

링크, 코드 조각, 스크린샷, 파일을 복사했나요? 한 시간 뒤에 필요한 것은
그 직전 항목일 때가 많습니다. Cliparo 는 그 히스토리를 한 키 입력만으로
가져옵니다.

`⌘⇧V` (Windows 는 `Ctrl⇧V`) 를 누르고 있으면 커서 옆에 패널이 열립니다.
**현재 앱의 포커스는 뺏기지 않습니다.** 방향키, 숫자키, 또는 즉시 검색으로
항목을 고른 뒤 키를 놓으면, 원래 형식 그대로 지금 있던 자리에 붙여넣어집니다.

가로채는 것은 이 단축키 하나뿐입니다. 평범한 `⌘V` / `Ctrl V` 는 지연이 전혀
없고, 비밀번호 입력창은 그대로 동작하며, 어떤 내용도 업로드되지 않습니다.

## 동작 방식

<img src="../assets/readme/flow.png" alt="네 단계: ⌘⇧V 를 누르면 패널이 열리고, 방향키·숫자·검색으로 고른 뒤, ⌘ 를 놓으면 붙여넣기. 이 단축키만 가로채므로 일반 ⌘V 에는 영향이 없습니다." width="1000" />

1. **`⌘⇧V` (Windows 는 `Ctrl⇧V`) 를 누릅니다.** 전역 훅이 조합 키를 감지해
   삼키고, 커서 근처에 패널을 엽니다. 전면 앱은 포커스를 그대로 유지합니다.
2. **고릅니다.** 방향키로 그리드를 이동하고, `1–9` 로 슬롯으로 바로 이동하며,
   글자를 입력하면 SQLite FTS5 전문 검색으로 히스토리가 좁혀집니다.
3. **놓습니다.** Cliparo 는 텍스트, HTML, RTF, 이미지, 파일의 원래 형식을
   복원한 뒤 합성 키 입력으로 붙여넣습니다.
4. **기록은 기기에 저장됩니다.** 기록은 홈 폴더의 SQLite 데이터베이스에 저장되며,
   업데이트할 때 클립보드 내용이 전송되지 않습니다.

## 주요 기능

- **누르고 골라 놓고 붙여넣기** —— 패널은 **비활성화 창** 이므로 현재 앱이
  계속 포커스를 가집니다. 항목 클릭으로 바로 붙여넣기도 가능합니다.
- **간섭 없음** —— `⌘⇧V` / `Ctrl⇧V` 만 가로채며, 일반 `⌘V` / `Ctrl V` 와
  비밀번호 입력에는 영향이 없습니다.
- **다중 형식 히스토리** —— 텍스트, HTML, RTF, 이미지, 파일을 원래 형식
  그대로 저장하고 복원합니다.
- **로컬 전문 검색** —— SQLite FTS5 증분 검색, 입력하는 즉시 필터링됩니다.
- **핀 고정** —— 자주 쓰는 항목을 목록 맨 위에 고정합니다. 자동 정리 대상에서
  제외됩니다.
- **기본적인 프라이버시** —— `1Password`, `Keychain Access` 에서 복사한 내용은
  기본적으로 저장하지 않습니다.
- **앱 내 업데이트** —— v0.5.0부터 새 정식 버전이 나오면 테마 전환 버튼 옆에 업데이트 버튼이 나타납니다. 클릭하면 다운로드 후 서명과 버전을 확인하고 기록과 설정을 유지한 채 앱을 교체하고 다시 시작합니다. v0.4.0 이하 버전에서는 한 번만 수동으로 설치하세요.
- **자동 정리** —— 기본값으로 최근 500 건, 90 일을 유지합니다.

## 시작하기

**요구 사항:** macOS 14 이상 (Apple Silicon) 또는 Windows 11 (x64).

**설치 (macOS):** [Releases](https://github.com/kamisheng/cliparo/releases) 에서
최신 `.dmg` 를 받아 Cliparo 를 「응용 프로그램」 으로 옮기세요. 아직 Apple 공인을
받지 않아 처음 실행할 때 「시스템 설정 → 개인정보 보호 및 보안」 에서
「계속 열기」 를 눌러야 할 수 있습니다.

**첫 실행 (macOS):** 안내에 따라 **접근성** 과 **입력 모니터링** 권한을
허용하세요(모두 「시스템 설정 → 개인정보 보호 및 보안」 안쪽). 이 권한이 없으면
Cliparo 는 `⌘⇧V` 를 감지할 수 없지만, 일반 복사·붙여넣기에는 아무 영향이
없습니다.

**소스에서 빌드:** [Node.js](https://nodejs.org/) 20 이상과 Rust stable
([rustup](https://rustup.rs/) 설치) 이 필요합니다.

- macOS: Xcode Command Line Tools 도 필요합니다 (`xcode-select --install`).
- Windows: **Microsoft C++ Build Tools** 도 필요합니다 —— Visual Studio Installer
  에서 「C++를 사용한 데스크톱 개발」 워크로드를 선택하세요. WebView2 는
  Windows 11 에 기본 포함되어 있습니다.

```bash
git clone https://github.com/kamisheng/cliparo.git
cd cliparo
npm install
npm run tauri dev      # 개발 모드, 핫 리로드
npm run tauri build    # macOS: .app / .dmg · Windows: .msi / .exe
```

첫 빌드는 Rust 의존성을 컴파일하므로 시간이 걸리는 것이 정상입니다. Windows 빌드
결과물은 `src-tauri\target\release\bundle\` 에 생성됩니다.

서명 관련 내용은 [시작하기 가이드](../../docs/getting-started.md) 를 참고하세요.

## 프라이버시 설계

- 모든 데이터는 로컬에만 저장됩니다:
  - macOS: `~/Library/Application Support/com.kamisheng.cliparo/cliparo.db`
  - Windows: `%APPDATA%\com.kamisheng.cliparo\cliparo.db`
- 현재는 **암호화되지 않은 SQLite** 입니다. 히스토리를 완전히 지우려면
  Cliparo 를 종료한 뒤 해당 파일을 삭제하세요.
- 설치된 앱은 시작할 때와 15분마다 GitHub에서 업데이트를 확인합니다. 메뉴 막대나 시스템 트레이에서 자동 확인을 끌 수 있습니다. 업데이트 버튼을 클릭할 때만 다운로드합니다. 텔레메트리나 충돌 보고서를 보내지 않습니다.
- 비밀번호 입력창 등 보안 입력 환경에서는 패널을 띄우거나 입력을 주입하지
  않으며, 일반 붙여넣기에는 영향이 없습니다.

## 문서

| 문서 | 내용 |
|---|---|
| [시작하기](../../docs/getting-started.md) | 설치, 권한, 소스 빌드, macOS 서명 |
| [사용법](../../docs/usage.md) | 제스처, 전체 단축키, 검색, 핀 고정, 설정 |
| [아키텍처](../../docs/architecture.md) | 패널, 이벤트 탭, 저장소, 붙여넣기 엔진의 구조 |
| [FAQ 및 문제 해결](../../docs/faq.md) | 권한, 보안 입력, Gatekeeper, 데이터 위치 |

> 상세 문서는 현재 영어로만 제공됩니다. 번역 PR 은 언제든 환영합니다.

## 기여하기

이슈, 문서 개선, 풀 리퀘스트를 모두 환영합니다. 시작 전에
[CONTRIBUTING.md](../../CONTRIBUTING.md) 를 읽어 주세요. 보안 문제는 공개 이슈
대신 [SECURITY.md](../../SECURITY.md) 절차로 알려 주세요.

## 알려진 제한

- 파일 타일은 시스템 아이콘 대신 확장자를 표시합니다.
- Linux / Wayland 는 지원하지 않습니다. Wayland 보안 모델에서는 전역 키
  인터셉이 불가능합니다.
- Windows 의 권한 상승 창과 일부 보안 입력 환경에서는 합성 붙여넣기가
  동작하지 않습니다.
- 설정 UI 가 없어 `max_items`, `expire_days`, `excluded_apps` 는 데이터베이스
  `settings` 테이블에서 조정합니다.

## 라이선스

[MIT](../../LICENSE). 서드파티 의존성과 라이선스는
[THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md) 를 참고하세요.
