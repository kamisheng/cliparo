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
    // 先收面板：解码和写剪贴板可能耗时，也要把 key window 还给前台 App。
    crate::panel::hide_panel(app);

    let ctx = ClipboardContext::new().map_err(|err| format!("剪贴板不可用: {err}"))?;
    write_clipboard(&ctx, item, payload).map_err(|err| format!("写入剪贴板失败: {err}"))?;

    std::thread::sleep(std::time::Duration::from_millis(120));

    #[cfg(target_os = "macos")]
    synthesize_cmd_v()?;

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
