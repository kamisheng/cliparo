# 安全策略

Cliparo 会在本地保存剪贴板内容（可能包含敏感信息），并申请 macOS 的辅助功能 / 输入监控权限。安全相关问题请**不要**开公开 Issue。

<sub>**简体中文** · [English](SECURITY.md)</sub>

## 报告漏洞

请通过 GitHub 的私密漏洞报告功能提交：

<https://github.com/kamisheng/cliparo/security/advisories/new>

请尽量包含：

- 受影响的版本 / commit
- 复现步骤与预期行为
- 影响范围（例如：数据泄露、权限提升、任意代码执行）
- 可选：修复建议

这是个人维护的项目，会尽力在合理时间内确认并回复，请勿公开细节直到修复发布。

## 支持范围

| 版本 | 支持 |
|---|---|
| 0.2.x | ✅ |

## 已知的安全边界（非漏洞）

- 数据库为**未加密的 SQLite**，位于 `~/Library/Application Support/com.kamisheng.cliparo/cliparo.db`（macOS）。能读取该文件的本地用户即可读取剪贴板历史。
- 依赖 macOS 辅助功能 / 输入监控权限；未授权时不会拦截按键。
- 密码框、Secure Input、Windows 提权窗口等场景按设计静默降级。
- 应用不发起网络请求，也不包含遥测。
