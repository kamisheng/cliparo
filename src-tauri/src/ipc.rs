//! 前后端 IPC：历史查询、选中项上报、粘贴。

use std::sync::atomic::{AtomicUsize, Ordering};

use tauri::{AppHandle, Manager, State};

use crate::AppState;
use crate::storage::Card;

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
) -> Result<Vec<Card>, String> {
    state
        .db
        .list(query.as_deref().unwrap_or(""), limit.unwrap_or(10))
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn get_item_text(
    state: State<'_, AppState>,
    item_id: i64,
) -> Result<Option<String>, String> {
    state.db.text(item_id).map_err(|err| err.to_string())
}

#[derive(Clone, Copy, Default)]
pub struct Selection {
    pub item_id: i64,
    pub card: Option<PointerCard>,
}

/// 鼠标下的卡片，坐标为 WebView 内的 CSS 像素。滚轮可以选中另一张卡片。
#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointerCard {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub radius: f64,
    pub viewport_width: f64,
}

/// 选中项和命中区域一起更新，松键时读取同一份状态。
#[tauri::command]
pub fn set_selection(state: State<'_, AppState>, item_id: i64, card: Option<PointerCard>) {
    *state.selection.lock().unwrap() = Selection { item_id, card };
}

/// 图片条目的缩略图/大图（data URL）。size 为目标边长，前端按需要传。
/// async：解码/缩放图片较重，放后台线程执行。
#[tauri::command]
pub async fn get_item_image(app: AppHandle, item_id: i64, size: Option<u32>) -> Option<String> {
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
    use clipboard_rs::RustImageData;
    use clipboard_rs::common::RustImage;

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
        // 读取完成，进入解码/缩放阶段；这一步无法细分百分比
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

/// 粘贴要先收面板、等一下、再合成按键，不能阻塞主线程。
#[tauri::command]
pub async fn paste_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: i64,
) -> Result<(), String> {
    // 点击或 Enter 已经确认，读大文件期间再松键也不能重复粘贴。
    crate::input::mark_panel_closed();

    let (item, payload) = state
        .db
        .get_with_payload(item_id)
        .map_err(|err| err.to_string())?
        .ok_or_else(|| format!("条目 {item_id} 不存在"))?;

    *state.selection.lock().unwrap() = Selection {
        item_id,
        card: None,
    };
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
    use clipboard_rs::RustImageData;
    use clipboard_rs::common::RustImage;
    use objc2::AnyThread;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSBitmapImageRepPropertyKey, NSWorkspace,
    };
    use objc2_foundation::{NSMutableDictionary, NSString};

    let workspace = NSWorkspace::sharedWorkspace();
    let icon = workspace.iconForFile(&NSString::from_str(path));
    let tiff = icon.TIFFRepresentation()?;

    let rep = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &tiff)?;
    let props = NSMutableDictionary::<NSBitmapImageRepPropertyKey, AnyObject>::new();
    let png =
        unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }?;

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

/// Windows：按路径取外壳图标索引，再从系统图像列表取 256px 大图标，转 PNG。
/// Shell / GDI 调用都依赖线程上的 COM 初始化，统一放到独立线程里做完。
#[cfg(target_os = "windows")]
fn file_icon_data_url(path: &str, size: u32) -> Option<String> {
    let path = path.to_string();
    std::thread::spawn(move || windows_file_icon(&path, size))
        .join()
        .ok()
        .flatten()
}

#[cfg(target_os = "windows")]
fn windows_file_icon(path: &str, size: u32) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
    use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
    use windows::Win32::UI::Shell::{
        SHFILEINFOW, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetImageList,
        SHIL_EXTRALARGE, SHIL_JUMBO,
    };

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let exists = std::path::Path::new(path).exists();
    let is_dir = std::path::Path::new(path).is_dir();
    let mut attrs = if is_dir {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    let mut flags = SHGFI_SYSICONINDEX;
    if !exists {
        // 文件已被删除时按扩展名取图标，避免整条记录没有图标
        flags |= SHGFI_USEFILEATTRIBUTES;
        attrs = FILE_ATTRIBUTE_NORMAL;
    }

    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            windows::core::PCWSTR(wide.as_ptr()),
            attrs,
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if ok == 0 {
        return None;
    }

    let hicon = unsafe {
        SHGetImageList::<IImageList>(SHIL_JUMBO as i32)
            .or_else(|_| SHGetImageList::<IImageList>(SHIL_EXTRALARGE as i32))
            .ok()
            .and_then(|list| list.GetIcon(info.iIcon, ILD_TRANSPARENT.0).ok())
    }?;

    let png = hicon_to_png(hicon, size);
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(hicon);
    }
    let png = png?;
    Some(format!(
        "data:image/png;base64,{}",
        crate::storage::base64_encode(&png)
    ))
}

/// 把 HICON 画进 32 位 DIB 取出像素，再缩放到目标边长并编码为 PNG。
#[cfg(target_os = "windows")]
fn hicon_to_png(
    hicon: windows::Win32::UI::WindowsAndMessaging::HICON,
    size: u32,
) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GetDC, HGDIOBJ, ReleaseDC, SelectObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, GetIconInfo, ICONINFO};

    const EDGE: u32 = 256;

    let rgba = unsafe {
        let mut icon_info = ICONINFO::default();
        GetIconInfo(hicon, &mut icon_info).ok()?;

        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: EDGE as i32,
                // 负高度：自上而下存储，像素行顺序与 RGBA 一致
                biHeight: -(EDGE as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(mem), &mut header, DIB_RGB_COLORS, &mut bits, None, 0);
        if bitmap.is_err() || bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(icon_info.hbmColor.0));
            let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            return None;
        }
        let bitmap = bitmap.unwrap();
        let old = SelectObject(mem, HGDIOBJ(bitmap.0));

        let drawn = DrawIconEx(
            mem,
            0,
            0,
            hicon,
            EDGE as i32,
            EDGE as i32,
            0,
            None,
            DI_NORMAL,
        )
        .is_ok();
        SelectObject(mem, old);

        let mut rgba = Vec::new();
        if drawn {
            let bgra = std::slice::from_raw_parts(bits as *const u8, (EDGE * EDGE * 4) as usize);
            let mut has_alpha = false;
            let mut pixels = Vec::with_capacity(bgra.len());
            for px in bgra.chunks_exact(4) {
                if px[3] != 0 {
                    has_alpha = true;
                }
                pixels.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
            }
            // 部分旧式图标没有 alpha 通道，按不透明处理
            if !has_alpha {
                for px in pixels.chunks_exact_mut(4) {
                    px[3] = 255;
                }
            }
            rgba = pixels;
        }

        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteObject(HGDIOBJ(icon_info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);

        rgba
    };

    let image = image::RgbaImage::from_raw(EDGE, EDGE, rgba)?;
    let target = size.clamp(32, 256);
    let image = image::imageops::thumbnail(&image, target, target);
    let mut out = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn file_icon_data_url(_path: &str, _size: u32) -> Option<String> {
    None
}
