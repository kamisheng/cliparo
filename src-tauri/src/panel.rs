use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Position, Size, WebviewUrl};

pub mod glass;

#[cfg(target_os = "macos")]
use tauri_nspanel::{
    CollectionBehavior, ManagerExt, PanelBuilder, PanelLevel, StyleMask, tauri_panel,
};

#[cfg(target_os = "macos")]
tauri_panel! {
    panel!(CliparoPanel {
        config: {
            can_become_key_window: true,
            is_floating_panel: true
        }
    })
}

/// Windows 面板会正常激活以接收搜索输入，因此打开前要记住前台窗口，
/// 关闭/粘贴时把焦点还回去，否则合成的 Ctrl+V 会落到面板自己身上。
#[cfg(target_os = "windows")]
mod foreground {
    use std::sync::atomic::{AtomicIsize, Ordering};

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId, Sleep};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow,
        SW_RESTORE, SetForegroundWindow, ShowWindow,
    };

    static PREV: AtomicIsize = AtomicIsize::new(0);

    pub fn remember() {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return;
        }

        // 前台窗口属于本进程时说明面板还没真正隐藏，别把面板自己记成粘贴目标
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == std::process::id() {
            return;
        }

        PREV.store(hwnd as isize, Ordering::Relaxed);
    }

    /// 把前台窗口还给打开面板前的应用。
    ///
    /// 直接调 `SetForegroundWindow` 会被系统的前台锁拒绝（调用方不是前台进程），
    /// 面板一隐藏前台可能变成桌面，焦点就再也回不去了。
    /// 这里先挂到当前前台窗口的输入队列上再设置，失败就多试几轮。
    pub fn restore() {
        let raw = PREV.swap(0, Ordering::Relaxed);
        if raw == 0 {
            return;
        }
        let hwnd = raw as HWND;
        unsafe { force_foreground(hwnd) };
    }

    /// 把指定窗口拉到前台，并确认它真的成了前台窗口。
    unsafe fn force_foreground(hwnd: HWND) {
        if unsafe { IsWindow(hwnd) } == 0 {
            return;
        }

        if unsafe { IsIconic(hwnd) } != 0 {
            unsafe { ShowWindow(hwnd, SW_RESTORE) };
        }

        for _ in 0..6 {
            if unsafe { GetForegroundWindow() } == hwnd {
                return;
            }

            let cur_thread = unsafe { GetCurrentThreadId() };
            let fg = unsafe { GetForegroundWindow() };
            let mut fg_pid = 0u32;
            let fg_thread = if fg.is_null() {
                0
            } else {
                unsafe { GetWindowThreadProcessId(fg, &mut fg_pid) }
            };

            // 挂上前台线程的输入队列，Windows 才允许我们抢走前台
            let attached = fg_thread != 0 && fg_thread != cur_thread;
            if attached {
                unsafe { AttachThreadInput(cur_thread, fg_thread, 1) };
            }
            unsafe { BringWindowToTop(hwnd) };
            unsafe { SetForegroundWindow(hwnd) };
            if attached {
                unsafe { AttachThreadInput(cur_thread, fg_thread, 0) };
            }

            unsafe { Sleep(30) };
        }

        if unsafe { GetForegroundWindow() } != hwnd {
            eprintln!("[cliparo] 焦点没能还给前台窗口");
        }
    }
}

pub const PANEL_LABEL: &str = "panel";
// 内容舞台的逻辑尺寸：正好容纳 5×2 个 104px 方块（5*104 + 4*10 = 560）加左右内边距；
// 上下各留出空间，给「贴边展开」的 200px 正方形预览用。
// 窗口本身会铺满整个显示器，这块舞台再按鼠标位置摆放在窗口内。
pub const PANEL_WIDTH: u32 = 592;
pub const PANEL_HEIGHT: u32 = 642;

/// 面板相对光标的偏移量（物理像素）
const CURSOR_OFFSET: f64 = 12.0;

/// 悬浮搜索栏和两排记录在舞台内的位置（逻辑像素，与 CSS 保持一致）
const CONTENT_LEFT: f64 = 16.0;
const CONTENT_TOP: f64 = 152.0;
/// 宽 560（5×104 + 4×10），高 278（48 + 12 + 218）
const CONTENT_W: f64 = 560.0;
const CONTENT_H: f64 = 278.0;

/// 面板是否已经真正显示；前端迟迟没响应时用兜底逻辑直接显示。
static REVEALED: AtomicBool = AtomicBool::new(false);
/// 是否还有一次「等待前端渲染后显示」的请求未完成；关闭时置 false。
static PENDING: AtomicBool = AtomicBool::new(false);

/// 创建隐藏面板。macOS 用非激活的 NSPanel，Windows 先用普通无边框窗口占位。
pub fn create_panel(app: &AppHandle) -> tauri::Result<()> {
    #[cfg(target_os = "macos")]
    {
        PanelBuilder::<_, CliparoPanel>::new(app, PANEL_LABEL)
            .url(WebviewUrl::App("panel".into()))
            .title("Cliparo")
            .size(Size::Physical(tauri::PhysicalSize::new(
                PANEL_WIDTH,
                PANEL_HEIGHT,
            )))
            .resizable(false)
            .transparent(true)
            // 系统阴影会覆盖整屏，局部阴影由前端绘制
            .has_shadow(false)
            // 层级压过普通窗口 / Dock / 菜单栏，保证打开期间一直在最上层；
            // 但仍低于系统输入法候选窗（PopUpMenu 级），否则中文输入候选会被盖住
            .level(PanelLevel::Status)
            .collection_behavior(CollectionBehavior::new().can_join_all_spaces())
            .style_mask(StyleMask::empty().nonactivating_panel())
            .becomes_key_only_if_needed(true)
            .hides_on_deactivate(false)
            .with_window(|window| {
                window
                    .transparent(true)
                    .decorations(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .visible(false)
                    .on_page_load(|_window, payload| {
                        eprintln!(
                            "[cliparo] 面板页面加载 {:?} {}",
                            payload.event(),
                            payload.url()
                        );
                    })
            })
            .build()?;

        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        // Windows 面板要接收搜索输入，必须正常激活
        tauri::WebviewWindowBuilder::new(app, PANEL_LABEL, WebviewUrl::App("panel".into()))
            .title("Cliparo")
            .inner_size(PANEL_WIDTH as f64, PANEL_HEIGHT as f64)
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible(false)
            .build()?;
        Ok(())
    }
}

/// 面板窗口的物理边界 + 内容舞台在窗口内的逻辑偏移。
struct PanelFrame {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    stage_x: f64,
    stage_y: f64,
    work_area: [f64; 4],
}

/// 请求显示面板：先把（仍隐藏的）窗口铺满光标所在显示器，再通知前端刷新内容。
/// 窗口铺满整屏后，打开期间所有点击都会落在面板窗口上，后面的 App 收不到，
/// 从而实现「不取消就无法操作其他内容」的全屏模态。
/// 前端渲染完成并调用 `reveal` 后才真正显示窗口，避免“先亮出旧内容再刷新”的两次闪烁。
pub fn request_show(app: &AppHandle) {
    // 面板还没显示，此刻的前台窗口就是用户正在用的 App，先记下来
    #[cfg(target_os = "windows")]
    if !PENDING.load(Ordering::SeqCst) {
        foreground::remember();
    }

    PENDING.store(true, Ordering::SeqCst);
    REVEALED.store(false, Ordering::SeqCst);

    // 读鼠标/显示器、改窗口尺寸都必须走主线程（NSScreen/NSWindow 不能跨线程）
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // 期间被关闭（Esc/松手）就不要再铺屏和通知前端
        if !PENDING.load(Ordering::SeqCst) {
            return;
        }

        let frame = compute_frame(&handle);
        let (stage_x, stage_y) = frame
            .as_ref()
            .map(|frame| (frame.stage_x, frame.stage_y))
            .unwrap_or((0.0, 0.0));

        if let Some(frame) = &frame
            && let Err(err) = apply_frame(&handle, frame)
        {
            eprintln!("[cliparo] 面板铺满屏幕失败: {err}");
        }

        let _ = handle.emit(
            "clip://show-panel",
            serde_json::json!({
                "trigger": if crate::input::trigger_held() { "hotkey" } else { "manual" },
                "stageX": stage_x,
                "stageY": stage_y,
                "workArea": frame.map(|frame| frame.work_area),
            }),
        );
    });

    // 兜底：前端 400ms 内没完成渲染时直接显示，保证热键不失效
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        if PENDING.load(Ordering::SeqCst) && !REVEALED.swap(true, Ordering::SeqCst) {
            reveal_now(&handle);
        }
    });
}

/// 前端内容渲染完成后调用：真正显示面板并取得 key window。
/// 若期间面板已被关闭，这里直接忽略，避免“关了又被弹出来”。
pub fn reveal(app: &AppHandle) {
    if !PENDING.load(Ordering::SeqCst) {
        return;
    }
    REVEALED.store(true, Ordering::SeqCst);
    reveal_now(app);
}

fn reveal_now(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // 在主线程再确认一次：若关闭请求已经排在前面，就不要再显示
        if !PENDING.load(Ordering::SeqCst) {
            return;
        }

        #[cfg(target_os = "macos")]
        {
            match handle.get_webview_panel(PANEL_LABEL) {
                Ok(panel) => {
                    panel.show_and_make_key();
                    eprintln!("[cliparo] 面板已 show：is_visible={}", panel.is_visible());
                }
                Err(err) => eprintln!("[cliparo] 取不到面板: {err:?}"),
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            if let Some(window) = handle.get_webview_window(PANEL_LABEL) {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
    });
}

pub fn hide_panel(app: &AppHandle) {
    crate::input::mark_panel_closed();
    // 取消尚未完成的“渲染后显示”请求，避免关闭后被迟到的 reveal 又弹出来
    PENDING.store(false, Ordering::SeqCst);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            if let Ok(panel) = handle.get_webview_panel(PANEL_LABEL) {
                panel.hide();
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            if let Some(window) = handle.get_webview_window(PANEL_LABEL) {
                let _ = window.hide();
            }
            #[cfg(target_os = "windows")]
            foreground::restore();
        }
    });
}

/// Windows：同步收面板并归还焦点，返回前确认 hide 已在主线程执行完。
///
/// `hide_panel` 是排进主线程的异步操作，粘贴流程若不等它完成，
/// 面板窗口还挂在前台时就把焦点“还”出去会被前台锁拒绝，
/// 结果合成按键落回面板自己的搜索框。粘贴前必须用这个同步版本。
#[cfg(target_os = "windows")]
pub fn hide_and_wait(app: &AppHandle) {
    use std::sync::mpsc;

    crate::input::mark_panel_closed();
    PENDING.store(false, Ordering::SeqCst);

    let (tx, rx) = mpsc::channel::<()>();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(window) = handle.get_webview_window(PANEL_LABEL) {
            if let Err(err) = window.hide() {
                eprintln!("[cliparo] 面板隐藏失败: {err}");
            }
        }
        foreground::restore();
        let _ = tx.send(());
    });

    if rx.recv_timeout(Duration::from_millis(800)).is_err() {
        eprintln!("[cliparo] 等待面板隐藏超时，继续粘贴");
    }
}

/// 计算「窗口铺满显示器」的物理边界，以及内容舞台在窗口内的逻辑偏移。
/// 舞台（592×642）仍按鼠标位置摆放，窗口则铺满整屏用于拦截其他 App 的点击。
fn compute_frame(app: &AppHandle) -> Option<PanelFrame> {
    let cursor = app.cursor_position().ok()?;

    // monitor_from_point 在 macOS 上偶尔返回 None，改用显示器列表自己判断
    let screen = screen_at(app, cursor.x, cursor.y)?;
    let left = screen.position().x as f64;
    let top = screen.position().y as f64;
    let width = screen.size().width as f64;
    let height = screen.size().height as f64;
    let scale = screen.scale_factor();
    let work = screen.work_area();

    // 舞台尺寸是逻辑像素，坐标是物理像素，统一换算到物理像素再比较
    let stage_w = PANEL_WIDTH as f64 * scale;
    let stage_h = PANEL_HEIGHT as f64 * scale;
    let content_w = CONTENT_W * scale;
    let content_h = CONTENT_H * scale;
    let offset = CURSOR_OFFSET * scale;

    // 1) 可见内容先贴到鼠标右下角；右/下放不下就翻到鼠标左上侧
    let mut cx = cursor.x + offset;
    let mut cy = cursor.y + offset;
    if cx + content_w > left + width {
        cx = cursor.x - content_w - offset;
    }
    if cy + content_h > top + height {
        cy = cursor.y - content_h - offset;
    }
    // 内容本身夹回屏幕内
    cx = clamp(cx, left, (left + width - content_w).max(left));
    cy = clamp(cy, top, (top + height - content_h).max(top));

    // 2) 由内容位置反推舞台左上角，扣掉舞台内的透明留白，并夹回屏幕内
    let mut sx = cx - CONTENT_LEFT * scale;
    let mut sy = cy - CONTENT_TOP * scale;
    sx = clamp(sx, left, (left + width - stage_w).max(left));
    sy = clamp(sy, top, (top + height - stage_h).max(top));

    Some(PanelFrame {
        x: left,
        y: top,
        w: width,
        h: height,
        // 舞台偏移换算回逻辑像素，前端直接用 CSS left/top
        stage_x: (sx - left) / scale,
        stage_y: (sy - top) / scale,
        // 窗口仍铺满屏幕，内容避开菜单栏、Dock 和任务栏。
        work_area: [
            (work.position.x as f64 - left) / scale,
            (work.position.y as f64 - top) / scale,
            work.size.width as f64 / scale,
            work.size.height as f64 / scale,
        ],
    })
}

/// 把窗口铺满显示器（物理像素）。
fn apply_frame(app: &AppHandle, frame: &PanelFrame) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return Ok(());
    };

    window.set_size(Size::Physical(tauri::PhysicalSize::new(
        frame.w.round() as u32,
        frame.h.round() as u32,
    )))?;
    window.set_position(Position::Physical(PhysicalPosition::new(
        frame.x.round() as i32,
        frame.y.round() as i32,
    )))?;

    Ok(())
}

fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.max(min).min(max)
}

fn screen_at(app: &AppHandle, x: f64, y: f64) -> Option<tauri::Monitor> {
    let monitors = app.available_monitors().unwrap_or_default();
    let primary = app.primary_monitor().ok().flatten();

    monitors
        .iter()
        .find(|m| {
            let p = m.position();
            let s = m.size();
            let (mx, my) = (p.x as f64, p.y as f64);
            let (mw, mh) = (s.width as f64, s.height as f64);
            x >= mx && x < mx + mw && y >= my && y < my + mh
        })
        .or(primary.as_ref())
        .or_else(|| monitors.first())
        .cloned()
}
