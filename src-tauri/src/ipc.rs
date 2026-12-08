//! 前后端 IPC：历史查询、选中项上报、粘贴。

use std::sync::atomic::{AtomicUsize, Ordering};

use tauri::{AppHandle, Manager, State};

use crate::storage::Item;
use crate::AppState;

/// 正在读取/解码的文件数量。
/// >0 时输入层会忽略「松手确认」，让面板常驻着把进度条走完，而不是一松手就收起。
static FILE_LOADS: AtomicUsize = AtomicUsize::new(0);

/// 前端声明「还有多少个文件缩略图没加载完」。
/// 前端在真正发起加载**之前**就把数量报上来，这样即使用户抢在加载开始前就松手，
/// 后端也知道还有进度条要走，不会一松手就把面板收掉。
static PENDING_FILE_LOADS: AtomicUsize = AtomicUsize::new(0);

/// 前端上报待加载的缩略图数量（绝对值，不是增量）。
#[tauri::command]
pub fn set_pending_file_loads(count: u32) {
    PENDING_FILE_LOADS.store(count as usize, Ordering::Relaxed);
}

/// 面板开/关时清零前端声明的待加载数。
/// 前端页面刷新、崩溃、或加载过程中窗口被关掉时，这个计数可能永远停在 >0，
/// 会让后端一直以为「还在加载」，导致之后每次松手都不粘贴、面板卡死。
pub fn reset_pending_file_loads() {
    PENDING_FILE_LOADS.store(0, Ordering::Relaxed);
}

pub fn file_loads_count() -> usize {
    FILE_LOADS.load(Ordering::Relaxed)
}

pub fn pending_file_loads_count() -> usize {
    PENDING_FILE_LOADS.load(Ordering::Relaxed)
}

struct FileLoadGuard;

impl FileLoadGuard {
    fn enter() -> Self {
        FILE_LOADS.fetch_add(1, Ordering::Relaxed);
        Self
    }
}

impl Drop for FileLoadGuard {
    fn drop(&mut self) {
        FILE_LOADS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// 是否还有文件缩略图在加载 / 即将加载。
/// 供全局键钩子判断要不要保持面板常驻，把进度条走完再粘贴。
pub fn file_load_in_progress() -> bool {
    FILE_LOADS.load(Ordering::Relaxed) > 0 || PENDING_FILE_LOADS.load(Ordering::Relaxed) > 0
}

#[tauri::command]
pub async fn get_items(
    state: State<'_, AppState>,
    query: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<Item>, String> {
    state
        .db
        .list(query.as_deref().unwrap_or(""), limit.unwrap_or(200))
        .map_err(|err| err.to_string())
}

/// 前端选中变化时上报，后端在“松开 Cmd”时直接用这个 id，不依赖面板存活。
#[tauri::command]
pub fn set_selection(state: State<'_, AppState>, item_id: i64) {
    state.selected_id.store(item_id, Ordering::Relaxed);
}

/// 图片条目的缩略图/大图（data URL）。size 为目标边长，前端按需要传。
/// async：解码/缩放图片较重，放后台线程，别卡主线程。
#[tauri::command]
pub async fn get_item_image(
    app: AppHandle,
    item_id: i64,
    size: Option<u32>,
) -> Option<String> {
    let state = app.state::<AppState>();
    state.db.image_data_url(item_id, size.unwrap_or(176))
}

/// 文件条目的系统图标（data URL）。size 为目标边长。
/// 取图标要读磁盘/系统缓存，放后台线程执行。
#[tauri::command]
pub async fn get_file_icon(path: String, size: Option<u32>) -> Option<String> {
    file_icon_data_url(&path, size.unwrap_or(96))
}

/// 图片文件的缩略图（data URL）：分块读取并在过程中上报进度，再缩放返回。
/// 解码失败（如 HEIC/SVG）或文件过大时返回 None，前端回退到系统图标。
#[tauri::command]
pub async fn get_file_image(app: AppHandle, path: String, size: Option<u32>) -> Option<String> {
    use clipboard_rs::common::RustImage;
    use clipboard_rs::RustImageData;

    const MAX_BYTES: u64 = 64 * 1024 * 1024;
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let total = meta.len();
    // 从真正开始读文件到缩略图返回，全程标记「加载中」
    let _loading = FileLoadGuard::enter();

    let result = (|| {
        let bytes = read_file_with_progress(&app, &path, total)?;
        // 读取完成，进入解码/缩放阶段（这一步无法细分百分比）
        emit_file_progress(&app, &path, total, total, "decode");

        let image = RustImageData::from_bytes(&bytes).ok()?;
        let target = size.unwrap_or(512).clamp(64, 1024);
        let thumb = image.thumbnail(target, target).ok()?;
        let png = thumb.to_png().ok()?;

        Some(format!(
            "data:image/png;base64,{}",
            crate::storage::base64_encode(png.get_bytes())
        ))
    })();

    emit_file_progress(&app, &path, total, total, "done");
    result
}

/// 分块读取文件，每块上报一次进度，避免大文件看起来像卡住。
fn read_file_with_progress(app: &AppHandle, path: &str, total: u64) -> Option<Vec<u8>> {
    use std::io::Read;

    const CHUNK: usize = 256 * 1024;
    let mut file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(total.min(8 * 1024 * 1024) as usize);
    let mut buf = vec![0u8; CHUNK];

    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..n]);
        emit_file_progress(app, path, bytes.len() as u64, total, "read");
    }

    Some(bytes)
}

fn emit_file_progress(app: &AppHandle, path: &str, loaded: u64, total: u64, phase: &str) {
    use tauri::Emitter;
    let _ = app.emit(
        "clip://file-progress",
        serde_json::json!({
            "path": path,
            "loaded": loaded,
            "total": total,
            "phase": phase,
        }),
    );
}

/// 必须 async：粘贴要「先收面板、等一下、再合成按键」，不能阻塞主线程。
#[tauri::command]
pub async fn paste_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: i64,
) -> Result<(), String> {
    // 用户主动点了某个条目：撤销可能还在等待缩略图加载的「松手自动粘贴」，
    // 否则加载结束后会再粘一次，变成双粘贴。
    crate::input::cancel_pending_confirm();

    let (item, payload) = state
        .db
        .get_with_payload(item_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| format!("条目 {item_id} 不存在"))?;

    state.selected_id.store(item_id, Ordering::Relaxed);
    let _ = state.db.mark_used(item_id);

    crate::paste::paste_item(&app, &item, payload.as_deref())
}

#[tauri::command]
pub fn pin_item(state: State<'_, AppState>, item_id: i64, pinned: bool) -> Result<(), String> {
    state
        .db
        .set_pinned(item_id, pinned)
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub fn delete_item(state: State<'_, AppState>, item_id: i64) -> Result<(), String> {
    state.db.delete(item_id).map_err(|err| err.to_string())
}

/// macOS：用 NSWorkspace 取文件类型图标，转 PNG 后缩放到目标尺寸。
#[cfg(target_os = "macos")]
fn file_icon_data_url(path: &str, size: u32) -> Option<String> {
    use clipboard_rs::common::RustImage;
    use clipboard_rs::RustImageData;
    use objc2::runtime::AnyObject;
    use objc2::AnyThread;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSBitmapImageRepPropertyKey, NSWorkspace,
    };
    use objc2_foundation::{NSMutableDictionary, NSString};

    let workspace = NSWorkspace::sharedWorkspace();
    let icon = workspace.iconForFile(&NSString::from_str(path));
    let tiff = icon.TIFFRepresentation()?;

    let rep = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &tiff)?;
    let props = NSMutableDictionary::<NSBitmapImageRepPropertyKey, AnyObject>::new();
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props)
    }?;

    let target = size.clamp(32, 256);
    let raw = png.to_vec();
    // 系统图标原始尺寸可能是 512，缩到面板需要的边长，减少 IPC 数据量。
    let raw = RustImageData::from_bytes(&raw)
        .ok()
        .and_then(|image| image.thumbnail(target, target).ok())
        .and_then(|thumb| thumb.to_png().ok())
        .map(|out| out.get_bytes().to_vec())
        .unwrap_or(raw);

    Some(format!(
        "data:image/png;base64,{}",
        crate::storage::base64_encode(&raw)
    ))
}

#[cfg(not(target_os = "macos"))]
fn file_icon_data_url(_path: &str, _size: u32) -> Option<String> {
    None
}
