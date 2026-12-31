//! 粘贴注入：把内容按原始格式写回剪贴板，再合成 Cmd+V 发给前台 App。

use clipboard_rs::common::RustImage;
use clipboard_rs::{Clipboard, ClipboardContent, ClipboardContext, RustImageData};
use tauri::AppHandle;

use crate::storage::Item;

#[cfg(target_os = "macos")]
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, EventField};
#[cfg(target_os = "macos")]
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

/// 合成事件的来源标记 "CLIP"，输入钩子据此放行。
pub const PASTE_MARKER: i64 = 0x434C_4950;

#[cfg(target_os = "macos")]
const KEY_V: u16 = 0x09;

pub fn paste_item(app: &AppHandle, item: &Item, payload: Option<&[u8]>) -> Result<(), String> {
    // 先收面板：解码和写剪贴板可能耗时，也要把 key window / 焦点还给前台 App。
    // Windows 上必须等面板真正隐藏、焦点真的还回去，否则合成的 Ctrl+V 会落回面板。
    #[cfg(target_os = "windows")]
    crate::panel::hide_and_wait(app);
    #[cfg(not(target_os = "windows"))]
    crate::panel::hide_panel(app);

    let ctx = ClipboardContext::new().map_err(|err| format!("剪贴板不可用: {err}"))?;
    write_clipboard(&ctx, item, payload).map_err(|err| format!("写入剪贴板失败: {err}"))?;

    std::thread::sleep(std::time::Duration::from_millis(120));

    #[cfg(target_os = "windows")]
    if foreground_is_elevated() {
        // 管理员窗口会静默吞掉普通权限进程的合成按键（UIPI），发了也没用；
        // 内容已经写进剪贴板，用户手动 Ctrl+V 仍可用。
        eprintln!("[cliparo] 前台窗口以管理员权限运行，跳过合成粘贴（内容已在剪贴板）");
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    synthesize_cmd_v()?;

    #[cfg(target_os = "windows")]
    synthesize_ctrl_v()?;

    Ok(())
}

fn write_clipboard(
    ctx: &ClipboardContext,
    item: &Item,
    payload: Option<&[u8]>,
) -> clipboard_rs::Result<()> {
    match item.kind.as_str() {
        "files" => {
            let files: Vec<String> = payload
                .and_then(|bytes| serde_json::from_slice(bytes).ok())
                .unwrap_or_else(|| {
                    item.text
                        .lines()
                        .map(str::to_string)
                        .filter(|line| !line.is_empty())
                        .collect()
                });
            // 只写仍然存在的文件：含失效路径时 clipboard-rs 会整体失败。
            let existing: Vec<String> = files
                .into_iter()
                .filter(|path| std::path::Path::new(path).exists())
                .collect();
            if existing.is_empty() {
                return ctx.set_text(item.text.clone());
            }
            ctx.set_files(existing)
        }
        "image" => {
            let bytes = payload.ok_or("图片载荷缺失")?;
            let image = RustImageData::from_bytes(bytes)?;
            ctx.set(vec![ClipboardContent::Image(image)])
        }
        "html" => {
            let html = payload
                .map(|bytes| String::from_utf8_lossy(bytes).to_string())
                .unwrap_or_default();
            let mut contents = vec![ClipboardContent::Text(item.text.clone())];
            if !html.is_empty() {
                contents.push(ClipboardContent::Html(html));
            }
            ctx.set(contents)
        }
        "rtf" => {
            let rtf = payload
                .map(|bytes| String::from_utf8_lossy(bytes).to_string())
                .unwrap_or_default();
            let mut contents = vec![ClipboardContent::Text(item.text.clone())];
            if !rtf.is_empty() {
                contents.push(ClipboardContent::Rtf(rtf));
            }
            ctx.set(contents)
        }
        _ => ctx.set_text(item.text.clone()),
    }
}

#[cfg(target_os = "macos")]
fn synthesize_cmd_v() -> Result<(), String> {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| "创建事件源失败".to_string())?;

    let down = CGEvent::new_keyboard_event(source.clone(), KEY_V, true)
        .map_err(|_| "创建按键事件失败".to_string())?;
    down.set_flags(CGEventFlags::CGEventFlagCommand);
    down.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, PASTE_MARKER);
    down.post(CGEventTapLocation::HID);

    let up = CGEvent::new_keyboard_event(source, KEY_V, false)
        .map_err(|_| "创建按键事件失败".to_string())?;
    up.set_flags(CGEventFlags::CGEventFlagCommand);
    up.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, PASTE_MARKER);
    up.post(CGEventTapLocation::HID);

    Ok(())
}

#[cfg(target_os = "windows")]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput,
    VK_CONTROL, VK_RCONTROL, VK_SHIFT, VK_V,
};

/// 面板接收 Esc 前解除系统的 Ctrl 组合。右 Ctrl 使用扩展键扫描码。
#[cfg(target_os = "windows")]
pub fn release_panel_ctrl() {
    if send_inputs(&[key_input(VK_CONTROL, true), key_input(VK_RCONTROL, true)]).is_err() {
        eprintln!("[cliparo] 面板打开时释放 Ctrl 失败");
    }
}

/// 松手时用户还按着 Ctrl+Shift，前台 App 的修饰键状态也停在那里，
/// 直接发 V 会变成 Ctrl+Shift+V（多数应用是“粘贴为纯文本”或无效）。
/// 先把 Shift/Ctrl 的 keyup 还给它，再补一对干净的 Ctrl+V。
/// 全程带 PASTE_MARKER，输入钩子放行、也不动钩子的修饰键跟踪。
#[cfg(target_os = "windows")]
fn synthesize_ctrl_v() -> Result<(), String> {
    let inputs = [
        key_input(VK_SHIFT, true),
        key_input(VK_CONTROL, true),
        key_input(VK_CONTROL, false),
        key_input(VK_V, false),
        key_input(VK_V, true),
        key_input(VK_CONTROL, true),
    ];
    send_inputs(&inputs).map_err(|_| "合成 Ctrl+V 失败（可能被系统 UIPI 拦截）".to_string())
}

/// 组合键以非粘贴方式结束（面板已被点掉后再松 Ctrl）时，
/// 钩子吞掉了物理修饰键的 keyup，前台 App 会误以为 Ctrl/Shift 还按着。
/// 把这两个 keyup 补还给它。
#[cfg(target_os = "windows")]
pub fn release_combo_modifiers() {
    let inputs = [key_input(VK_SHIFT, true), key_input(VK_CONTROL, true)];
    if send_inputs(&inputs).is_err() {
        eprintln!("[cliparo] 还原修饰键状态失败");
    }
}

/// 当前前台窗口所属进程是否以管理员权限提升运行。
#[cfg(target_os = "windows")]
fn foreground_is_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return false;
        }

        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut token: HANDLE = std::ptr::null_mut();
        let mut elevated = false;
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0 {
            let mut elevation = TOKEN_ELEVATION::default();
            let mut size = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                &mut elevation as *mut _ as *mut core::ffi::c_void,
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut size,
            );
            elevated = ok != 0 && elevation.TokenIsElevated != 0;
            CloseHandle(token);
        }
        CloseHandle(process);
        elevated
    }
}

#[cfg(target_os = "windows")]
fn key_input(vk: u16, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if vk == VK_RCONTROL {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: PASTE_MARKER as usize,
            },
        },
    }
}

#[cfg(target_os = "windows")]
fn send_inputs(inputs: &[INPUT]) -> Result<(), ()> {
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent != inputs.len() as u32 {
        return Err(());
    }
    Ok(())
}
