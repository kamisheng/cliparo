//! Windows 全局键拦截：WH_KEYBOARD_LL。
//!
//! 回调里只判断 + 入队，查库 / 操作窗口都在共享的 worker 里做。
//! 已知限制：LL 钩子只能吞不能改写，做不到 macOS 端「剥掉修饰放行字母」，
//! 按住 Ctrl+Shift 在面板里打字会带着修饰键。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LSHIFT, VK_RCONTROL, VK_RSHIFT,
    VK_SHIFT, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, KBDLLHOOKSTRUCT, MSG, SetWindowsHookExW,
    TranslateMessage, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::InputEvent;

const BIT_LCTRL: u32 = 1;
const BIT_RCTRL: u32 = 2;
const BIT_LSHIFT: u32 = 4;
const BIT_RSHIFT: u32 = 8;

/// 当前按下的修饰键位（LL 钩子事件自跟踪；不用 GetAsyncKeyState，
/// 否则会把 SendInput 注入的状态算进来）。
static MODS: AtomicU32 = AtomicU32::new(0);

/// 回调拿不到上下文，Sender 挂在静态上。
static TX: Mutex<Option<Sender<InputEvent>>> = Mutex::new(None);

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let (tx, rx) = channel::<InputEvent>();

        let worker_app = app.clone();
        let worker_tx = tx.clone();
        std::thread::spawn(move || super::worker_loop(worker_app, rx, worker_tx));

        *TX.lock().unwrap() = Some(tx);

        unsafe {
            // LL 钩子回调要求响应及时；提高线程优先级，降低被系统超时旁路的概率
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);

            // LL 钩子不需要 DLL 句柄；回调跑在本线程的消息循环里
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_proc), std::ptr::null_mut(), 0);
            if hook.is_null() {
                let msg = "WH_KEYBOARD_LL 安装失败，Ctrl+Shift+V 无法拦截";
                eprintln!("[cliparo] {msg}");
                let _ = app.emit("clip://log", serde_json::json!({ "message": msg }));
                return;
            }
            eprintln!("[cliparo] WH_KEYBOARD_LL 已安装，开始拦截 Ctrl+Shift+V");

            // 必须持续泵消息，否则回调收不到事件，全系统键盘会卡死
            let mut msg = std::mem::zeroed::<MSG>();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        eprintln!("[cliparo] 消息循环退出，键盘钩子已失效");
    });
}

unsafe extern "system" fn ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }

    let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };

    // 自己合成的粘贴事件直接放行，避免死循环；放行前不更新修饰键状态
    if info.dwExtraInfo as i64 == crate::paste::PASTE_MARKER {
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }

    let down = wparam == WM_KEYDOWN as usize || wparam == WM_SYSKEYDOWN as usize;
    let up = wparam == WM_KEYUP as usize || wparam == WM_SYSKEYUP as usize;
    let vk = info.vkCode as u16;

    if let Some(bit) = modifier_bit(vk) {
        if down {
            MODS.fetch_or(bit, Ordering::Relaxed);
        } else if up {
            MODS.fetch_and(!bit, Ordering::Relaxed);
        }
    }

    let ctrl_down = MODS.load(Ordering::Relaxed) & (BIT_LCTRL | BIT_RCTRL) != 0;
    let shift_down = MODS.load(Ordering::Relaxed) & (BIT_LSHIFT | BIT_RSHIFT) != 0;

    let tx = TX.lock().ok().and_then(|guard| guard.clone());

    // 诊断：热键相关的按键事件全量记录，便于定位松手丢失
    if matches!(
        vk,
        VK_V | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_ESCAPE
    ) {
        if let Some(tx) = &tx {
            let _ = tx.send(InputEvent::Log(format!(
                "hook: vk={vk:#x} down={down} up={up} mods={:#x} combo={} vdown={} open={}",
                MODS.load(Ordering::Relaxed),
                super::COMBO_ACTIVE.load(Ordering::Relaxed),
                super::V_DOWN.load(Ordering::Relaxed),
                super::PANEL_OPEN.load(Ordering::Relaxed),
            )));
        }
    }

    // 未触发时只认 Ctrl+Shift+V 的 keydown，其余放行
    if !super::COMBO_ACTIVE.load(Ordering::Relaxed) {
        if down && vk == VK_V && ctrl_down && shift_down {
            super::COMBO_ACTIVE.store(true, Ordering::Relaxed);
            super::V_DOWN.store(true, Ordering::Relaxed);
            super::PANEL_OPEN.store(true, Ordering::Relaxed);
            if let Some(tx) = tx {
                let _ = tx.send(InputEvent::ShowPanel);
            }
            return 1; // 吞掉
        }
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }

    // 已触发：按住 V 开面板，松开 V / Ctrl 关闭并粘贴；期间 V/Ctrl/Shift/Esc 全吞
    match vk {
        VK_V => {
            if down {
                // 长按的 repeat 忽略；重新按下则再次打开
                if !super::V_DOWN.swap(true, Ordering::Relaxed) {
                    super::PANEL_OPEN.store(true, Ordering::Relaxed);
                    if let Some(tx) = tx {
                        let _ = tx.send(InputEvent::ShowPanel);
                    }
                }
            } else if up && super::V_DOWN.swap(false, Ordering::Relaxed) {
                // 面板可能已被点击关掉，此时不再重复粘贴
                if super::PANEL_OPEN.swap(false, Ordering::Relaxed) {
                    if let Some(tx) = tx {
                        let _ = tx.send(InputEvent::ConfirmPaste);
                    }
                }
            }
            1
        }
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => {
            if up && !ctrl_down {
                // 兜底：面板还没关就松 Ctrl，也确认粘贴；已经关过则不重复粘贴。
                // 面板已关（点了条目但没粘贴成功等）时补还修饰键，
                // 否则前台 App 会一直以为 Ctrl 还按着。
                super::COMBO_ACTIVE.store(false, Ordering::Relaxed);
                super::V_DOWN.store(false, Ordering::Relaxed);
                if super::PANEL_OPEN.swap(false, Ordering::Relaxed) {
                    if let Some(tx) = tx {
                        let _ = tx.send(InputEvent::ConfirmPaste);
                    }
                } else {
                    crate::paste::release_combo_modifiers();
                }
            }
            1
        }
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => 1,
        VK_ESCAPE if down => {
            super::COMBO_ACTIVE.store(false, Ordering::Relaxed);
            super::V_DOWN.store(false, Ordering::Relaxed);
            super::PANEL_OPEN.store(false, Ordering::Relaxed);
            if let Some(tx) = tx {
                let _ = tx.send(InputEvent::HidePanel);
            }
            1
        }
        _ => unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) },
    }
}

/// LL 钩子的 vkCode 是左右分立的，偶发只报通用码，按位映射。
fn modifier_bit(vk: u16) -> Option<u32> {
    match vk {
        VK_LCONTROL => Some(BIT_LCTRL),
        VK_RCONTROL => Some(BIT_RCTRL),
        // 通用码分不清左右，两个位一起置/清
        VK_CONTROL => Some(BIT_LCTRL | BIT_RCTRL),
        VK_LSHIFT => Some(BIT_LSHIFT),
        VK_RSHIFT => Some(BIT_RSHIFT),
        VK_SHIFT => Some(BIT_LSHIFT | BIT_RSHIFT),
        _ => None,
    }
}

fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16) & 0x8000 != 0 }
}

/// 组合键（V/Ctrl/Shift）是否已经全部松开。
/// 只看系统按键状态：钩子被系统旁路时收不到 keyup，这里也能判断出松手。
fn combo_released() -> bool {
    !key_down(VK_V)
        && !key_down(VK_CONTROL)
        && !key_down(VK_LCONTROL)
        && !key_down(VK_RCONTROL)
        && !key_down(VK_SHIFT)
        && !key_down(VK_LSHIFT)
        && !key_down(VK_RSHIFT)
}

/// 面板打开后盯住系统按键状态：LL 钩子偶尔会被系统超时旁路，
/// 松开时的 keyup 到不了回调，面板就停在打开状态、也不会粘贴。
/// 这里轮询到组合键完全松开后补发一次确认；正常路径由钩子先确认，
/// PANEL_OPEN 的 swap 保证两边只有一边生效。
pub fn start_release_watchdog(tx: Sender<InputEvent>) {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::Relaxed) {
        let _ = tx.send(InputEvent::Log("watchdog: still running, skip".into()));
        return;
    }
    let _ = tx.send(InputEvent::Log("watchdog: started".into()));

    std::thread::spawn(move || {
        // 先确认看到过按键按下，避免开面板的瞬间就被判成「已松开」
        let mut saw_down = false;
        for _ in 0..25 {
            std::thread::sleep(Duration::from_millis(40));
            if !super::PANEL_OPEN.load(Ordering::Relaxed) {
                RUNNING.store(false, Ordering::Relaxed);
                return;
            }
            if key_down(VK_V) {
                saw_down = true;
                break;
            }
        }

        if saw_down {
            let _ = tx.send(InputEvent::Log(
                "watchdog: saw v down, waiting release".into(),
            ));
            let deadline = Instant::now() + Duration::from_secs(120);
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(40));
                if !super::PANEL_OPEN.load(Ordering::Relaxed) {
                    let _ = tx.send(InputEvent::Log("watchdog: panel closed, exit".into()));
                    break;
                }
                if !combo_released() {
                    continue;
                }
                // 连续两次都松开才算数，避免搜索框里打字时的抖动
                std::thread::sleep(Duration::from_millis(80));
                if !combo_released() {
                    continue;
                }
                let _ = tx.send(InputEvent::Log("watchdog: released, confirm".into()));
                if super::PANEL_OPEN.swap(false, Ordering::Relaxed) {
                    let _ = tx.send(InputEvent::ConfirmPaste);
                }
                break;
            }
        } else {
            let _ = tx.send(InputEvent::Log("watchdog: never saw v down, exit".into()));
        }

        RUNNING.store(false, Ordering::Relaxed);
    });
}
