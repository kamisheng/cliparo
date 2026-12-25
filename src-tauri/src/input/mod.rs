//! 全局键盘钩子：吞掉 Cmd/Ctrl+Shift+V 的按下 / 松开。
//!
//! 平台实现：
//! - macOS：CGEventTap（`mac.rs`）
//! - Windows：WH_KEYBOARD_LL（`win.rs`）
//!
//! 两端共用同一套状态机与 worker：钩子回调只判断并入队，查库 / 操作窗口都在 worker 里做。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "macos")]
mod mac;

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
    ConfirmPaste,
    Log(String),
}

/// 组合键是否处于“已触发、等待松手确认”的状态（回调里无锁读写）
static COMBO_ACTIVE: AtomicBool = AtomicBool::new(false);
/// 触发键 V 是否仍被按住（区分“触发键抬起”和后续搜索输入）
static V_DOWN: AtomicBool = AtomicBool::new(false);
/// 面板当前是否处于打开状态（V 抬起关闭后，松修饰键不再重复粘贴）
static PANEL_OPEN: AtomicBool = AtomicBool::new(false);
/// 用户已松手、但因缩略图还在加载而暂缓的粘贴（加载完自动执行）
static PENDING_CONFIRM: AtomicBool = AtomicBool::new(false);
/// 是否已有线程在等加载结束（避免重复起等待线程）
static WAITING_LOAD: AtomicBool = AtomicBool::new(false);

/// 面板经其他路径关闭时调用，避免松 V 时重复确认粘贴。
/// 同时取消「等加载结束再粘贴」的待执行动作：面板都已关闭，就不该再自动粘贴。
pub fn mark_panel_closed() {
    PANEL_OPEN.store(false, Ordering::Relaxed);
    PENDING_CONFIRM.store(false, Ordering::Relaxed);
}

/// 用户主动点击条目粘贴时，取消「等缩略图加载完再自动粘贴」的待执行动作，避免双粘贴。
pub fn cancel_pending_confirm() {
    PENDING_CONFIRM.store(false, Ordering::Relaxed);
}

fn worker_loop(app: AppHandle, rx: Receiver<InputEvent>, tx: Sender<InputEvent>) {
    while let Ok(event) = rx.recv() {
        match event {
            InputEvent::ShowPanel => {
                eprintln!("[cliparo] 事件: show-panel");
                PENDING_CONFIRM.store(false, Ordering::Relaxed);
                // 新一轮面板：清掉上一轮可能残留的待加载计数（前端页面重载/中断时不会归零）
                crate::ipc::reset_pending_file_loads();
                // 钩子被系统超时旁路时收不到松手的 keyup，靠轮询系统按键状态兜底
                #[cfg(target_os = "windows")]
                win::start_release_watchdog(tx.clone());
                // 只定位 + 通知前端刷新，前端渲染完成后回调 reveal_panel 才真正显示
                crate::panel::request_show(&app);
            }
            InputEvent::HidePanel => {
                eprintln!("[cliparo] 事件: hide-panel");
                PENDING_CONFIRM.store(false, Ordering::Relaxed);
                crate::ipc::reset_pending_file_loads();
                crate::panel::hide_panel(&app);
                let _ = app.emit("clip://hide-panel", serde_json::json!({ "reason": "esc" }));
            }
            InputEvent::ConfirmPaste => {
                // 大文件缩略图还在读/解码时，先别收面板：让用户看着进度条走完，再自动粘贴。
                // 记住这次松手，等加载结束由等待线程补发一次 ConfirmPaste，
                // 否则这次粘贴就永久丢了（面板留着但什么都不发生）。
                if crate::ipc::file_load_in_progress() {
                    PENDING_CONFIRM.store(true, Ordering::Relaxed);
                    eprintln!("[cliparo] 文件仍在加载，面板保持常驻，等进度条走完再粘贴");
                    // 通知前端切到「居中加载遮罩」形态
                    let _ = app.emit("clip://awaiting-paste", serde_json::json!({}));
                    if !WAITING_LOAD.swap(true, Ordering::Relaxed) {
                        let wait_tx = tx.clone();
                        std::thread::spawn(move || {
                            // 轮询等待：加载全部结束（读+解码）后再把确认补回去。
                            // 加超时兜底：前端计数异常时最多等 20s 就强行粘贴，
                            // 避免面板卡死。
                            let started = std::time::Instant::now();
                            while crate::ipc::file_load_in_progress()
                                && started.elapsed() < Duration::from_secs(20)
                            {
                                std::thread::sleep(Duration::from_millis(60));
                            }
                            WAITING_LOAD.store(false, Ordering::Relaxed);
                            if PENDING_CONFIRM.load(Ordering::Relaxed) {
                                let _ = wait_tx.send(InputEvent::ConfirmPaste);
                            }
                        });
                    }
                    continue;
                }

                eprintln!(
                    "[cliparo] 事件: confirm-paste（已收到松手）loads={} pending={}",
                    crate::ipc::file_loads_count(),
                    crate::ipc::pending_file_loads_count()
                );
                PENDING_CONFIRM.store(false, Ordering::Relaxed);
                run_paste(&app);
            }
            InputEvent::Log(message) => {
                eprintln!("[cliparo] {message}");
                let _ = app.emit("clip://log", serde_json::json!({ "message": message }));
            }
        }
    }
}

/// 收起面板并把后端记录里的选中项粘贴出去。
fn run_paste(app: &AppHandle) {
    // 松手后立刻收面板，别等读库/写剪贴板/图片解码
    crate::panel::hide_panel(app);
    let _ = app.emit("clip://confirm-paste", serde_json::json!({}));

    let state = app.state::<crate::AppState>();
    let mut id = state.selected_id.load(Ordering::Relaxed);
    if id <= 0 {
        // 前端还没来得及上报选中（或上报丢了）：回落到面板默认选中的最新一条
        id = state
            .db
            .list("", 1)
            .ok()
            .and_then(|list| list.first().map(|item| item.id))
            .unwrap_or(0);
    }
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
