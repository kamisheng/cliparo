//! Windows 全局键拦截：WH_KEYBOARD_LL。
//!
//! 回调里只判断 + 入队，查库 / 操作窗口都在共享的 worker 里做。

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LSHIFT, VK_RCONTROL, VK_RSHIFT,
    VK_SHIFT, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, GetPhysicalCursorPos, KBDLLHOOKSTRUCT, MSG,
    SetWindowsHookExW, TranslateMessage, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

use super::InputEvent;
use super::release::take_confirmation;

const BIT_LCTRL: u32 = 1;
const BIT_RCTRL: u32 = 2;
const BIT_LSHIFT: u32 = 4;
const BIT_RSHIFT: u32 = 8;

/// 当前按下的修饰键位（LL 钩子事件自跟踪；不用 GetAsyncKeyState，
/// 否则会把 SendInput 注入的状态算进来）。
static MODS: AtomicU32 = AtomicU32::new(0);
// 被钩子吞掉的 V 连发不会反映在 GetAsyncKeyState 中。
static V_REPEATS: AtomicU32 = AtomicU32::new(0);

/// 回调拿不到上下文，Sender 挂在静态上。
static TX: OnceLock<Sender<InputEvent>> = OnceLock::new();

pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let (tx, rx) = channel::<InputEvent>();

        let worker_app = app.clone();
        let worker_tx = tx.clone();
        std::thread::spawn(move || super::worker_loop(worker_app, rx, worker_tx));

        if TX.set(tx).is_err() {
            return;
        }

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
    if (down || up)
        && let Some(tx) = TX.get()
        && handle_key(info.vkCode as u16, down, tx, release_at_cursor)
    {
        return 1;
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

// 键盘钩子不附带鼠标坐标，只在松键时采样。窗口查询和圆角命中留给 worker。
fn release_at_cursor() -> InputEvent {
    let mut point = POINT::default();
    if unsafe { GetPhysicalCursorPos(&mut point) } == 0 {
        return InputEvent::HidePanel;
    }
    InputEvent::ReleaseAt(f64::from(point.x), f64::from(point.y))
}

pub(super) fn release_panel_key(control: bool) {
    if let Some(tx) = TX.get() {
        let vk = if control { VK_CONTROL } else { VK_V };
        handle_key(vk, false, tx, release_at_cursor);
    }
}

fn handle_key(vk: u16, down: bool, tx: &Sender<InputEvent>, release: fn() -> InputEvent) -> bool {
    // 点击、Esc 或先松 Ctrl 都可能早于 V 抬起。拦截这一轮连发，不再打开面板。
    if vk == VK_V && super::V_DOWN.load(Ordering::Relaxed) {
        if down {
            V_REPEATS.fetch_add(1, Ordering::Relaxed);
        } else {
            super::V_DOWN.store(false, Ordering::Relaxed);
            if take_confirmation(&super::PANEL_OPEN) {
                let _ = tx.send(release());
            }
        }
        return true;
    }

    if let Some(bit) = modifier_bit(vk) {
        if down {
            // WebView 可能收走上一次抬起。新按下的 Ctrl 开始独立的快捷键。
            if bit & (BIT_LCTRL | BIT_RCTRL) != 0
                && !super::PANEL_OPEN.load(Ordering::Relaxed)
                && super::V_DOWN.load(Ordering::Relaxed)
            {
                reset_combo_state();
            }
            MODS.fetch_or(bit, Ordering::Relaxed);
        } else {
            MODS.fetch_and(!bit, Ordering::Relaxed);
        }
    }

    let mods = MODS.load(Ordering::Relaxed);
    let ctrl_down = mods & (BIT_LCTRL | BIT_RCTRL) != 0;
    let shift_down = mods & (BIT_LSHIFT | BIT_RSHIFT) != 0;
    if down && vk == VK_V && ctrl_down && shift_down {
        super::COMBO_ACTIVE.store(true, Ordering::Relaxed);
        super::V_DOWN.store(true, Ordering::Relaxed);
        super::PANEL_OPEN.store(true, Ordering::Relaxed);
        let _ = tx.send(InputEvent::ShowPanel);
        return true;
    }
    if !super::COMBO_ACTIVE.load(Ordering::Relaxed) {
        return false;
    }

    match vk {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => {
            if !down && !ctrl_down {
                super::COMBO_ACTIVE.store(false, Ordering::Relaxed);
                if take_confirmation(&super::PANEL_OPEN) {
                    let _ = tx.send(release());
                }
                // 点击、移出取消和先松 Ctrl 都可能吞掉修饰键抬起，在工作线程补还。
                let _ = tx.send(InputEvent::RestoreModifiers);
            }
        }
        // Shift 按下已交给系统，先松 Shift 再取消时也要让原窗口收到抬起。
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => return false,
        VK_ESCAPE if down && take_confirmation(&super::PANEL_OPEN) => {
            super::COMBO_ACTIVE.store(false, Ordering::Relaxed);
            let _ = tx.send(InputEvent::HidePanel);
        }
        _ => return false,
    }
    true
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

fn modifiers_released() -> bool {
    !key_down(VK_CONTROL)
        && !key_down(VK_LCONTROL)
        && !key_down(VK_RCONTROL)
        && !key_down(VK_SHIFT)
        && !key_down(VK_LSHIFT)
        && !key_down(VK_RSHIFT)
}

/// 钩子被系统旁路时，keyup 到不了回调，钩子自己跟踪的修饰键与组合状态会残留。
/// 残留会让之后的普通 Ctrl+V 被误判成再次触发，确认松手后统一清零。
fn reset_combo_state() {
    super::COMBO_ACTIVE.store(false, Ordering::Relaxed);
    super::V_DOWN.store(false, Ordering::Relaxed);
    MODS.store(0, Ordering::Relaxed);
}

/// 面板打开后盯住系统按键状态：LL 钩子偶尔会被系统超时旁路，
/// 松开时的 keyup 到不了回调，面板就停在打开状态、也不会粘贴。
/// 这里轮询到组合键完全松开后补发一次确认并清掉残留状态；正常路径由钩子先确认，
/// PANEL_OPEN 的 swap 保证两边只有一边生效。
pub fn start_release_watchdog(tx: Sender<InputEvent>) {
    use super::release::{Decision, ReleaseWatch};

    static GENERATION: AtomicU32 = AtomicU32::new(0);
    let generation = GENERATION.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    // WebView2 聚焦时 Esc 可能不经过钩子。先释放系统看到的 Ctrl，避免触发
    // Ctrl+Shift+Esc 或 Ctrl+Esc。带标记的按键不影响钩子跟踪的物理修饰键。
    if super::PANEL_OPEN.load(Ordering::Relaxed) {
        crate::paste::release_panel_ctrl();
    }
    std::thread::spawn(move || {
        let mut watch = ReleaseWatch::default();
        let mut repeats = V_REPEATS.load(Ordering::Relaxed);
        let mut saw_v = false;
        let mut first_release = None;
        let deadline = Instant::now() + Duration::from_secs(120);
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(40));
            let v = key_down(VK_V);
            saw_v |= v;
            let released = !v && modifiers_released();
            let active = super::COMBO_ACTIVE.load(Ordering::Relaxed);
            let open = super::PANEL_OPEN.load(Ordering::Relaxed);
            let held = super::V_DOWN.load(Ordering::Relaxed);
            let last_repeats = std::mem::replace(&mut repeats, V_REPEATS.load(Ordering::Relaxed));
            // 确认期间移回卡片不应改变首次松开的落点。
            if !released {
                first_release = None;
            } else if open {
                first_release.get_or_insert_with(release_at_cursor);
            }
            let current = GENERATION.load(Ordering::Relaxed) == generation;
            let released = released && repeats == last_repeats;
            // 初次 V 被吞，Ctrl 已由程序释放。系统只看到 Shift 抬起时不能提前粘贴。
            let pending_v = held && (!open || !saw_v);
            match watch.poll(current, active || held || open, released, pending_v) {
                Decision::Stop => break,
                Decision::Wait => continue,
                Decision::Reset => {
                    reset_combo_state();
                    if take_confirmation(&super::PANEL_OPEN) {
                        let _ = tx.send(first_release.unwrap_or(InputEvent::HidePanel));
                    }
                    break;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_releases_once_and_ignores_normal_paste() {
        let _guard = super::super::tests::PANEL_TEST.lock().unwrap();
        let (tx, rx) = channel();
        let key = |vk, down| handle_key(vk, down, &tx, || InputEvent::ReleaseAt(-100.0, 250.0));
        for ctrl_first in [false, true] {
            reset_combo_state();
            assert!(!key(VK_LCONTROL, true));
            assert!(!key(VK_V, true));
            assert!(!key(VK_V, false));
            assert!(!key(VK_LSHIFT, true));
            assert!(key(VK_V, true));
            assert!(key(VK_V, true));
            assert!(matches!(rx.try_recv(), Ok(InputEvent::ShowPanel)));
            if ctrl_first {
                assert!(key(VK_LCONTROL, false));
                key(VK_V, false);
            } else {
                assert!(key(VK_V, false));
                key(VK_LSHIFT, false);
                assert!(!key(VK_V, true));
                assert!(!key(VK_V, false));
                assert!(key(VK_LCONTROL, false));
            }
            assert!(matches!(
                rx.try_recv(),
                Ok(InputEvent::ReleaseAt(-100.0, 250.0))
            ));
            assert!(matches!(rx.try_recv(), Ok(InputEvent::RestoreModifiers)));
            assert!(rx.try_recv().is_err());
        }
        reset_combo_state();
    }

    #[test]
    fn shift_up_before_cancel_reaches_the_original_window() {
        let _guard = super::super::tests::PANEL_TEST.lock().unwrap();
        let (tx, rx) = channel();
        let key = |vk, down| handle_key(vk, down, &tx, || panic!("unexpected release"));
        reset_combo_state();
        assert!(!key(VK_LCONTROL, true));
        assert!(!key(VK_LSHIFT, true));
        assert!(key(VK_V, true));
        assert!(!key(VK_LSHIFT, false));
        assert!(key(VK_ESCAPE, true));
        assert!(key(VK_V, true));
        assert!(key(VK_V, false));
        assert!(!key(VK_LCONTROL, false));
        assert!(matches!(rx.try_recv(), Ok(InputEvent::ShowPanel)));
        assert!(matches!(rx.try_recv(), Ok(InputEvent::HidePanel)));
        assert!(rx.try_recv().is_err());
        assert_eq!(MODS.load(Ordering::Relaxed), 0);
        reset_combo_state();
    }

    #[test]
    fn click_or_escape_drains_repeats_until_v_up_in_either_order() {
        let _guard = super::super::tests::PANEL_TEST.lock().unwrap();
        let (tx, rx) = channel();
        let key = |vk, down| handle_key(vk, down, &tx, || panic!("unexpected release"));
        for cancel in [true, false] {
            for ctrl_first in [true, false] {
                reset_combo_state();
                key(VK_LCONTROL, true);
                key(VK_LSHIFT, true);
                assert!(key(VK_V, true));
                assert!(matches!(rx.try_recv(), Ok(InputEvent::ShowPanel)));
                if cancel {
                    assert!(key(VK_ESCAPE, true));
                    assert!(matches!(rx.try_recv(), Ok(InputEvent::HidePanel)));
                } else {
                    super::super::mark_panel_closed();
                }
                if ctrl_first {
                    key(VK_LCONTROL, false);
                }
                for _ in 0..20 {
                    assert!(key(VK_V, true));
                }
                assert!(key(VK_V, false));
                key(VK_LSHIFT, false);
                if !ctrl_first {
                    key(VK_LCONTROL, false);
                }
                if !cancel {
                    assert!(matches!(rx.try_recv(), Ok(InputEvent::RestoreModifiers)));
                }
                assert!(!key(VK_V, true));
                assert!(!key(VK_V, false));
                assert!(!key(VK_LCONTROL, true));
                assert!(!key(VK_V, true));
                assert!(!key(VK_V, false));
                assert!(!key(VK_LCONTROL, false));
                assert!(rx.try_recv().is_err());
            }
        }
        reset_combo_state();
    }

    #[test]
    fn context_menu_disarms_both_release_orders() {
        let _guard = super::super::tests::PANEL_TEST.lock().unwrap();
        let (tx, rx) = channel();
        let key = |vk, down| handle_key(vk, down, &tx, || panic!("unexpected release"));
        for order in [[VK_V, VK_LCONTROL], [VK_LCONTROL, VK_V]] {
            reset_combo_state();
            key(VK_LCONTROL, true);
            key(VK_LSHIFT, true);
            key(VK_V, true);
            assert!(matches!(rx.try_recv(), Ok(InputEvent::ShowPanel)));
            crate::ipc::disarm_release();
            for vk in order {
                key(vk, false);
            }
            key(VK_LSHIFT, false);
            assert!(matches!(rx.try_recv(), Ok(InputEvent::RestoreModifiers)));
            assert!(rx.try_recv().is_err());
        }
        reset_combo_state();
    }

    #[test]
    fn early_close_does_not_release_a_second_time() {
        let _guard = super::super::tests::PANEL_TEST.lock().unwrap();
        let (tx, rx) = channel();
        let key = |vk, down| handle_key(vk, down, &tx, || panic!("unexpected release"));
        reset_combo_state();
        key(VK_RCONTROL, true);
        key(VK_RSHIFT, true);
        key(VK_V, true);
        assert!(matches!(rx.try_recv(), Ok(InputEvent::ShowPanel)));
        super::super::mark_panel_closed();
        key(VK_V, false);
        key(VK_RCONTROL, false);
        assert!(matches!(rx.try_recv(), Ok(InputEvent::RestoreModifiers)));
        assert!(rx.try_recv().is_err());
        reset_combo_state();
    }
}
