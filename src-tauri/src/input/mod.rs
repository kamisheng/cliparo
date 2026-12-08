//! 全局键盘钩子：吞掉 Cmd/Ctrl+Shift+V 的按下 / 松开。
//!
//! 平台实现：
//! - macOS：CGEventTap（`mac.rs`）
//! - Windows：WH_KEYBOARD_LL（`win.rs`，M0 暂为占位）

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
pub use mac::start;

/// 面板被其他路径（点击/前端 Esc/点击粘贴）关闭时同步状态，避免松开 V 重复粘贴。
#[cfg(target_os = "macos")]
pub use mac::mark_panel_closed;

#[cfg(not(target_os = "macos"))]
pub fn mark_panel_closed() {}

/// 用户主动点击条目粘贴时，取消「等缩略图加载完再自动粘贴」的待执行动作，避免双粘贴。
#[cfg(target_os = "macos")]
pub use mac::cancel_pending_confirm;

#[cfg(not(target_os = "macos"))]
pub fn cancel_pending_confirm() {}

#[cfg(not(target_os = "macos"))]
mod win;

#[cfg(not(target_os = "macos"))]
pub use win::start;