//! 全局键盘钩子：吞掉 Cmd/Ctrl+Shift+V 的按下 / 松开。
//!
//! 平台实现：
//! - macOS：CGEventTap（`mac.rs`）
//! - Windows：WH_KEYBOARD_LL（`win.rs`）
//!
//! 两端共用同一套状态机与 worker：钩子回调只判断并入队，查库 / 操作窗口都在 worker 里做。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
#[cfg(target_os = "windows")]
use std::sync::mpsc::Sender;

use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "macos")]
mod mac;

#[cfg(any(target_os = "windows", test))]
mod release;

#[cfg(target_os = "windows")]
mod win;

#[cfg(target_os = "macos")]
pub use mac::start;

#[cfg(target_os = "windows")]
pub use win::start;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn start(_app: AppHandle) {}

enum InputEvent {
    ShowPanel,
    HidePanel,
    ReleaseAt(f64, f64),
    #[cfg(target_os = "windows")]
    RestoreModifiers,
    #[cfg(target_os = "macos")]
    Log(String),
}

/// 组合键是否处于“已触发、等待松手确认”的状态（回调里无锁读写）
static COMBO_ACTIVE: AtomicBool = AtomicBool::new(false);
/// 触发键 V 是否仍被按住（区分“触发键抬起”和后续搜索输入）
static V_DOWN: AtomicBool = AtomicBool::new(false);
/// 面板当前是否处于打开状态（V 抬起关闭后，松修饰键不再重复粘贴）
static PANEL_OPEN: AtomicBool = AtomicBool::new(false);
/// 操作面板或关闭窗口时，使正在处理的松手事件失效。
static PANEL_GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn panel_trigger() -> Option<u64> {
    (PANEL_OPEN.load(Ordering::Relaxed) && V_DOWN.load(Ordering::Relaxed))
        .then(|| PANEL_GENERATION.load(Ordering::Relaxed))
}

/// WebView2 聚焦时可能独自收到松键。只接收本次热键面板的事件。
#[cfg(target_os = "windows")]
#[tauri::command]
pub fn release_panel_key(generation: u64, control: bool) {
    if panel_trigger() == Some(generation) {
        win::release_panel_key(control);
    }
}

/// 面板经其他路径关闭时调用，避免松 V 时重复确认粘贴。
pub fn mark_panel_closed() {
    PANEL_OPEN.store(false, Ordering::Relaxed);
    PANEL_GENERATION.fetch_add(1, Ordering::Relaxed);
}

fn worker_loop(
    app: AppHandle,
    rx: Receiver<InputEvent>,
    #[cfg(target_os = "windows")] tx: Sender<InputEvent>,
) {
    while let Ok(event) = rx.recv() {
        let generation = PANEL_GENERATION.load(Ordering::Relaxed);
        let id = match event {
            InputEvent::ShowPanel => {
                eprintln!("[cliparo] 事件: show-panel");
                PANEL_GENERATION.fetch_add(1, Ordering::Relaxed);
                // 钩子被系统超时旁路时收不到松手的 keyup，靠轮询系统按键状态兜底
                #[cfg(target_os = "windows")]
                win::start_release_watchdog(tx.clone());
                // 只定位 + 通知前端刷新，前端渲染完成后回调 reveal_panel 才真正显示
                *app.state::<crate::AppState>().selection.lock().unwrap() = Default::default();
                crate::panel::request_show(&app);
                continue;
            }
            InputEvent::HidePanel => {
                eprintln!("[cliparo] 事件: hide-panel");
                cancel_release(&app, "esc");
                continue;
            }
            #[cfg(target_os = "macos")]
            InputEvent::Log(message) => {
                eprintln!("[cliparo] {message}");
                let _ = app.emit("clip://log", serde_json::json!({ "message": message }));
                continue;
            }
            InputEvent::ReleaseAt(x, y) => {
                let Some(id) = release_target(&app, x, y) else {
                    cancel_release(&app, "outside-card");
                    continue;
                };
                id
            }
            #[cfg(target_os = "windows")]
            InputEvent::RestoreModifiers => {
                crate::paste::release_combo_modifiers();
                continue;
            }
        };

        if generation != PANEL_GENERATION.load(Ordering::Relaxed) {
            continue;
        }
        run_paste(&app, id);
    }
}

/// 用松键瞬间的坐标复核鼠标所在卡片，避免前端的离开事件晚到而误粘贴。
fn release_target(app: &AppHandle, x: f64, y: f64) -> Option<i64> {
    let selection = *app.state::<crate::AppState>().selection.lock().ok()?;
    selection.card?;
    let window = app.get_webview_window(crate::panel::PANEL_LABEL)?;
    let origin = window.inner_position().ok()?;
    let width = window.inner_size().ok()?.width;
    // CGEvent 给出屏幕逻辑坐标，Windows 钩子读到的已经是物理像素。
    #[cfg(target_os = "macos")]
    let (x, y) = {
        let scale = window.scale_factor().ok()?;
        (x * scale, y * scale)
    };
    target_at(selection, x, y, origin, width)
}

fn target_at(
    selection: crate::ipc::Selection,
    x: f64,
    y: f64,
    origin: tauri::PhysicalPosition<i32>,
    width: u32,
) -> Option<i64> {
    let card = selection.card?;
    if width == 0 || selection.item_id <= 0 || card.viewport_width <= 0.0 {
        return None;
    }
    let css_scale = card.viewport_width / f64::from(width);
    let x = (x - f64::from(origin.x)) * css_scale;
    let y = (y - f64::from(origin.y)) * css_scale;
    card.contains(x, y).then_some(selection.item_id)
}

impl crate::ipc::PointerCard {
    fn contains(self, x: f64, y: f64) -> bool {
        let x = x - self.x;
        let y = y - self.y;
        if !(0.0..self.size).contains(&x) || !(0.0..self.size).contains(&y) {
            return false;
        }
        // 圆角外的透明区域也属于卡片间隙。
        let dx = (self.radius - x.min(self.size - x)).max(0.0);
        let dy = (self.radius - y.min(self.size - y)).max(0.0);
        dx * dx + dy * dy <= self.radius * self.radius
    }
}

fn cancel_release(app: &AppHandle, reason: &str) {
    crate::panel::hide_panel(app);
    let _ = app.emit("clip://hide-panel", serde_json::json!({ "reason": reason }));
}

fn run_paste(app: &AppHandle, id: i64) {
    // 松手后立刻收面板，别等读库/写剪贴板/图片解码
    crate::panel::hide_panel(app);
    let _ = app.emit("clip://confirm-paste", serde_json::json!({}));

    let state = app.state::<crate::AppState>();
    eprintln!("[cliparo] 执行粘贴: selected_id={id}");
    if id > 0 {
        match state.db.get_with_payload(id) {
            Ok(Some((item, payload))) => {
                let _ = state.db.mark_used(id);
                if let Err(err) = crate::paste::paste_item(app, &item, payload.as_deref()) {
                    eprintln!("[cliparo] 粘贴失败: {err}");
                    crate::panel::hide_panel(app);
                }
            }
            _ => crate::panel::hide_panel(app),
        }
    } else {
        crate::panel::hide_panel(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::{PointerCard, Selection};

    pub(super) static PANEL_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn closed_gesture_cannot_release_the_next_panel() {
        let _guard = PANEL_TEST.lock().unwrap();
        PANEL_OPEN.store(true, Ordering::Relaxed);
        V_DOWN.store(true, Ordering::Relaxed);
        let first = panel_trigger().unwrap();
        mark_panel_closed();
        assert_eq!(panel_trigger(), None);
        PANEL_OPEN.store(true, Ordering::Relaxed);
        assert_ne!(panel_trigger(), Some(first));
        V_DOWN.store(false, Ordering::Relaxed);
        assert_eq!(panel_trigger(), None);
        mark_panel_closed();
    }

    fn card() -> PointerCard {
        PointerCard {
            x: 10.5,
            y: 100.0,
            size: 104.0,
            radius: 25.0,
            viewport_width: 1280.0,
        }
    }

    #[test]
    fn release_uses_highlight_only_over_the_active_card() {
        // 副屏位于主屏左上方，WebView 做了缩放。
        let origin = tauri::PhysicalPosition::new(-1600, -200);
        let at = |selection, x, y| target_at(selection, x, y, origin, 1600);
        let mut selection = Selection {
            item_id: 7,
            card: Some(card()),
        };
        assert_eq!(at(selection, -1520.0, -10.0), Some(7));
        assert_eq!(at(selection, -1454.0, -10.0), None);
        assert_eq!(at(selection, -1520.0, -100.0), None);
        selection.card = None;
        assert_eq!(at(selection, -1520.0, -10.0), None);
        selection.card = Some(card());
        selection.item_id = 0;
        assert_eq!(at(selection, -1520.0, -10.0), None);
    }

    #[test]
    fn release_excludes_gaps_and_transparent_corners() {
        let card = card();
        assert!(card.contains(62.5, 152.0));
        assert!(card.contains(10.5, 152.0));
        assert!(card.contains(19.0, 109.0));
        for x in [11.0, 114.0] {
            for y in [101.0, 203.0] {
                assert!(!card.contains(x, y));
            }
        }
        assert!(!card.contains(114.5, 152.0));
        assert!(!card.contains(62.5, 99.0));
        assert!(!card.contains(62.5, 209.0));
    }

    #[test]
    fn release_accounts_for_dpi_and_rejects_missing_geometry() {
        let origin = tauri::PhysicalPosition::new(1920, 0);
        let selection = Selection {
            item_id: 9,
            card: Some(card()),
        };
        // 150% 缩放，滚轮选中的第九条与鼠标下的第一张卡片不同。
        assert_eq!(target_at(selection, 2014.0, 228.0, origin, 1920), Some(9));
        assert_eq!(target_at(selection, 2092.0, 228.0, origin, 1920), None);
        assert_eq!(target_at(selection, 1937.0, 151.0, origin, 1920), None);
        assert_eq!(target_at(selection, 2014.0, 228.0, origin, 0), None);
    }
}
