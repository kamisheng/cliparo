//! 剪贴板监听：轮询系统剪贴板，抓取多格式内容入库并通知前端。

use std::time::Duration;

use clipboard_rs::common::RustImage;
use clipboard_rs::{Clipboard, ClipboardContext};
use tauri::{AppHandle, Emitter, Manager};

use crate::storage::{NewItem, content_hash_item, make_preview};

const POLL_INTERVAL: Duration = Duration::from_millis(400);

struct Captured {
    kind: &'static str,
    text: Option<String>,
    preview: String,
    payload: Option<Vec<u8>>,
    formats_json: &'static str,
}

#[derive(Default)]
struct ClipboardMonitor {
    revision: Option<u64>,
    last_hash: String,
}

impl ClipboardMonitor {
    /// 读取失败时不推进版本，下一轮重试被其他进程占用的剪贴板。
    fn read_changed(
        &mut self,
        revision: Option<u64>,
        read: impl FnOnce() -> Option<Captured>,
    ) -> Option<Captured> {
        if revision.is_some() && revision == self.revision {
            return None;
        }
        let captured = read()?;
        self.revision = revision;
        let hash = content_hash_item(
            captured.kind,
            captured.payload.as_deref(),
            captured.text.as_deref(),
        );
        if hash == self.last_hash {
            return None;
        }
        self.last_hash = hash;
        Some(captured)
    }
}

#[cfg(target_os = "macos")]
fn clipboard_revision() -> Option<u64> {
    Some(objc2_app_kit::NSPasteboard::generalPasteboard().changeCount() as u64)
}

#[cfg(target_os = "windows")]
fn clipboard_revision() -> Option<u64> {
    let revision =
        unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() };
    (revision != 0).then_some(u64::from(revision))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn clipboard_revision() -> Option<u64> {
    None
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut monitor = ClipboardMonitor::default();
        let mut poll = || {
            if let Some(captured) = monitor.read_changed(clipboard_revision(), || {
                read_clipboard(&ClipboardContext::new().ok()?)
            }) {
                capture(&app, captured, &monitor.last_hash);
            }
        };
        loop {
            #[cfg(target_os = "macos")]
            objc2::rc::autoreleasepool(|_| poll());
            #[cfg(not(target_os = "macos"))]
            poll();

            std::thread::sleep(POLL_INTERVAL);
        }
    });
}

fn read_clipboard(ctx: &ClipboardContext) -> Option<Captured> {
    // 1) 文件优先
    if let Ok(files) = ctx.get_files() {
        if !files.is_empty() {
            let names: Vec<String> = files
                .iter()
                .map(|path| {
                    std::path::Path::new(path)
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.clone())
                })
                .collect();
            let text = files.join("\n");
            return Some(Captured {
                kind: "files",
                preview: make_preview(&format!("文件 {}", names.join("、"))),
                text: Some(text),
                payload: serde_json::to_vec(&files).ok(),
                formats_json: "[\"files\",\"text\"]",
            });
        }
    }

    // 2) 图片
    if let Ok(image) = ctx.get_image() {
        if !image.is_empty() {
            let (width, height) = image.get_size();
            if let Ok(png) = image.to_png() {
                return Some(Captured {
                    kind: "image",
                    preview: format!("图片 {width} × {height}"),
                    text: None,
                    payload: Some(png.get_bytes().to_vec()),
                    formats_json: "[\"image\"]",
                });
            }
        }
    }

    let plain = ctx.get_text().ok();

    // 3) HTML
    if let Ok(html) = ctx.get_html() {
        if !html.trim().is_empty() {
            let text = plain
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| strip_tags(&html));
            return Some(Captured {
                kind: "html",
                preview: make_preview(&text),
                text: Some(text),
                payload: Some(html.into_bytes()),
                formats_json: "[\"html\",\"text\"]",
            });
        }
    }

    // 4) RTF
    if let Ok(rtf) = ctx.get_rich_text() {
        if !rtf.trim().is_empty() {
            let text = plain
                .clone()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| strip_rtf(&rtf));
            return Some(Captured {
                kind: "rtf",
                preview: make_preview(&text),
                text: Some(text),
                payload: Some(rtf.into_bytes()),
                formats_json: "[\"rtf\",\"text\"]",
            });
        }
    }

    // 5) 纯文本
    let text = plain?;
    if text.trim().is_empty() {
        return None;
    }

    Some(Captured {
        kind: "text",
        preview: make_preview(&text),
        text: Some(text),
        payload: None,
        formats_json: "[\"text\"]",
    })
}

fn capture(app: &AppHandle, captured: Captured, hash: &str) {
    let state = app.state::<crate::AppState>();
    let settings = state.db.settings();
    let (source_app, source_bundle) = frontmost_app();

    if is_excluded(
        &settings.excluded_apps,
        source_app.as_deref(),
        source_bundle.as_deref(),
    ) {
        eprintln!("[cliparo] 跳过排除 App 的剪贴板内容: {:?}", source_app);
        return;
    }

    let result = state.db.insert(NewItem {
        hash,
        kind: captured.kind,
        text: captured.text.as_deref(),
        preview: &captured.preview,
        payload: captured.payload.as_deref(),
        formats_json: captured.formats_json,
        source_app: source_app.as_deref(),
        source_bundle: source_bundle.as_deref(),
    });

    match result {
        Ok(_) => {
            let _ = state.db.cleanup(settings.max_items, settings.expire_days);
            let _ = app.emit("clip://items-updated", ());
        }
        Err(err) => eprintln!("[cliparo] 入库失败: {err}"),
    }
}

fn is_excluded(excluded: &[String], app: Option<&str>, bundle: Option<&str>) -> bool {
    if excluded.is_empty() {
        return false;
    }
    let app = app.map(str::to_lowercase);
    let bundle = bundle.map(str::to_lowercase);

    excluded.iter().any(|entry| {
        let entry = entry.to_lowercase();
        app.as_deref() == Some(entry.as_str()) || bundle.as_deref() == Some(entry.as_str())
    })
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(&out)
}

fn decode_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// 粗略去掉 RTF 控制字，仅用于预览和检索。
fn strip_rtf(rtf: &str) -> String {
    let mut out = String::with_capacity(rtf.len() / 2);
    let mut chars = rtf.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                let mut word = String::new();
                while let Some(&next) = chars.peek() {
                    if next.is_ascii_alphabetic() {
                        word.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if word.is_empty() {
                    // 转义字符原样输出
                    if let Some(escaped) = chars.next() {
                        if !escaped.is_ascii_whitespace() {
                            out.push(escaped);
                        }
                    }
                } else if word == "par" || word == "line" {
                    out.push(' ');
                }
                while let Some(&next) = chars.peek() {
                    if next.is_ascii_digit() || next == '-' {
                        chars.next();
                    } else {
                        break;
                    }
                }
                if chars.peek() == Some(&' ') {
                    chars.next();
                }
            }
            '{' | '}' => {}
            _ => out.push(ch),
        }
    }

    out
}

#[cfg(target_os = "macos")]
fn frontmost_app() -> (Option<String>, Option<String>) {
    use objc2_app_kit::NSWorkspace;

    let workspace = NSWorkspace::sharedWorkspace();
    if let Some(app) = workspace.frontmostApplication() {
        let name = app.localizedName().map(|value| value.to_string());
        let bundle = app.bundleIdentifier().map(|value| value.to_string());
        return (name, bundle);
    }

    (None, None)
}

/// Windows：取前台窗口所属进程的可执行文件名。
/// 应用名去掉 `.exe`，这样默认排除项（如 `1Password`）也能匹配。
#[cfg(target_os = "windows")]
fn frontmost_app() -> (Option<String>, Option<String>) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return (None, None);
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return (None, None);
        }
        // 自己的面板在前台时不记录来源，避免来源归属错误、误触排除名单
        if pid == std::process::id() {
            return (None, None);
        }

        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return (None, None);
        }

        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return (None, None);
        }

        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let Some(file) = std::path::Path::new(&path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
        else {
            return (None, None);
        };

        let stem = file
            .strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".EXE"))
            .unwrap_or(&file)
            .to_string();

        (Some(stem), Some(file))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn frontmost_app() -> (Option<String>, Option<String>) {
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(text: &str) -> Option<Captured> {
        Some(Captured {
            kind: "text",
            text: Some(text.into()),
            preview: make_preview(text),
            payload: None,
            formats_json: "[]",
        })
    }

    #[test]
    fn unchanged_clipboard_skips_all_format_decoding() {
        let mut monitor = ClipboardMonitor::default();
        assert!(monitor.read_changed(Some(0), || sample("A")).is_some());
        for _ in 0..150 {
            assert!(
                monitor
                    .read_changed(Some(0), || panic!("unchanged"))
                    .is_none()
            );
        }
        assert!(monitor.read_changed(Some(1), || sample("A")).is_none());
        assert!(
            monitor
                .read_changed(Some(1), || panic!("same content"))
                .is_none()
        );
        assert!(monitor.read_changed(Some(2), || sample("B")).is_some());
    }

    #[test]
    fn transient_failure_is_retried_and_unavailable_revision_falls_back_to_hash() {
        let mut monitor = ClipboardMonitor::default();
        assert!(monitor.read_changed(Some(1), || None).is_none());
        assert!(monitor.read_changed(Some(1), || sample("A")).is_some());
        assert!(monitor.read_changed(None, || sample("A")).is_none());
        assert!(monitor.read_changed(None, || sample("B")).is_some());
        assert!(monitor.read_changed(Some(1), || sample("C")).is_some());
    }
}
