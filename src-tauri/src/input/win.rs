//! Windows 全局键拦截：WH_KEYBOARD_LL。
//!
//! M0 只验证 macOS，这里先占位，保证 Windows 目标能编译。
//! TODO(M0-win): SetWindowsHookExWH_KEYBOARD_LL + 吞 Ctrl+Shift+V，注意 dwExtraInfo 防自吞。

use tauri::AppHandle;

pub fn start(_app: AppHandle) {
    eprintln!("[cliparo] Windows 全局键钩子尚未实现（M0 仅验证 macOS）");
}