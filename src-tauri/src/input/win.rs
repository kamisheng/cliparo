//! Windows 全局键拦截：WH_KEYBOARD_LL。
//!
//! 尚未实现。
// TODO: SetWindowsHookEx 挂 WH_KEYBOARD_LL，拦截 Ctrl+Shift+V，用 dwExtraInfo 防自吞。

use tauri::AppHandle;

pub fn start(_app: AppHandle) {
    eprintln!("[cliparo] Windows 全局键钩子尚未实现");
}
