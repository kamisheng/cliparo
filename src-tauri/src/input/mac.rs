//! macOS 全局键拦截：CGEventTap。

use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Sender, channel};

use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement,
    CGEventType, CallbackResult, EventField,
};
use tauri::{AppHandle, Emitter};

use super::{COMBO_ACTIVE, InputEvent, PANEL_OPEN, V_DOWN, worker_loop};

/// 虚拟键码（Carbon HIToolbox 定义）
const KEY_V: u16 = 0x09;
const KEY_CMD: u16 = 0x37;
const KEY_RIGHT_CMD: u16 = 0x36;
const KEY_SHIFT: u16 = 0x38;
const KEY_RIGHT_SHIFT: u16 = 0x3C;
const KEY_ESCAPE: u16 = 0x35;

/// CGEventTap 内部含 CFMachPort，本身未标 Send/Sync。
/// 实际只在创建它的 runloop 线程上访问，Mutex 再兜一层，这里手动断言线程安全。
struct TapHolder(CGEventTap<'static>);
unsafe impl Send for TapHolder {}
unsafe impl Sync for TapHolder {}

static TAP: Mutex<Option<TapHolder>> = Mutex::new(None);

/// 启动全局键钩子（在独立线程里跑 runloop，不阻塞主线程）。
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        if !request_accessibility() {
            let msg = "未获得「辅助功能」权限，Cmd+Shift+V 无法拦截。请到：系统设置 → 隐私与安全性 → 辅助功能，勾选 Cliparo（src-tauri/target/debug/cliparo）后重启。";
            eprintln!("[cliparo] {msg}");
            let _ = app.emit("clip://log", serde_json::json!({ "message": msg }));
            return;
        }

        if !request_listen_access() {
            let msg = "未获得「输入监控」权限，Cmd+Shift+V 无法拦截。请到：系统设置 → 隐私与安全性 → 输入监控，勾选 Cliparo（src-tauri/target/debug/cliparo）后重启。";
            eprintln!("[cliparo] {msg}");
            let _ = app.emit("clip://log", serde_json::json!({ "message": msg }));
            return;
        }

        if let Err(err) = install_tap(app.clone()) {
            let msg = format!("CGEventTap 创建失败: {err}");
            eprintln!("[cliparo] {msg}");
            let _ = app.emit("clip://log", serde_json::json!({ "message": msg }));
        }
    });
}

/// 检查辅助功能权限；未授权时触发系统授权弹窗（只弹一次）。
fn request_accessibility() -> bool {
    use core_foundation::base::TCFType;
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::CFString;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrustedWithOptions(options: core_foundation::base::CFTypeRef) -> bool;
    }

    let key = CFString::new("AXTrustedCheckOptionPrompt");
    let value = CFBoolean::true_value();
    let options = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), value.as_CFType())]);
    unsafe { AXIsProcessTrustedWithOptions(options.as_CFTypeRef()) }
}

/// 检查「输入监控」权限；未授权时触发系统授权弹窗（只弹一次）。
/// 没有这个权限时 CGEventTap 仍可能创建成功，但收不到键盘事件。
fn request_listen_access() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPreflightListenEventAccess() -> bool;
        fn CGRequestListenEventAccess() -> bool;
    }

    unsafe { CGPreflightListenEventAccess() || CGRequestListenEventAccess() }
}

fn install_tap(app: AppHandle) -> Result<(), &'static str> {
    let (tx, rx) = channel::<InputEvent>();

    // 回调里只做判断 + 入队，重活交给 worker
    let worker_app = app.clone();
    std::thread::spawn(move || worker_loop(worker_app, rx));

    let callback_tx = tx.clone();
    let tap = CGEventTap::new(
        CGEventTapLocation::HID,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        // TapDisabledByTimeout / TapDisabledByUserInput 不能放进这里，
        // core-graphics 生成 event mask 时会对 0xFFFFFFFE 做 `1 <<` 导致溢出 panic；
        // 这两类事件本来就会无条件送达回调。
        vec![
            CGEventType::KeyDown,
            CGEventType::KeyUp,
            CGEventType::FlagsChanged,
        ],
        move |_proxy, event_type, event| handle_event(event_type, event, &callback_tx),
    )
    .map_err(|_| "tap 创建被系统拒绝（多半是缺少输入监控权限）")?;

    let loop_source = tap
        .mach_port()
        .create_runloop_source(0)
        .map_err(|_| "runloop source 创建失败")?;
    CFRunLoop::get_current().add_source(&loop_source, unsafe { kCFRunLoopCommonModes });

    tap.enable();
    *TAP.lock().unwrap() = Some(TapHolder(tap));
    eprintln!("[cliparo] CGEventTap 已安装，开始拦截 Cmd+Shift+V");

    // 必须阻塞运行 runloop，否则线程退出、runloop 销毁，tap 就收不到事件了。
    // （CFRunLoop::run_current() 只跑一轮就返回，不能用。）
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRunLoopRun();
    }
    unsafe { CFRunLoopRun() };

    eprintln!("[cliparo] CFRunLoopRun 意外返回，tap 线程退出");

    Ok(())
}

fn handle_event(
    event_type: CGEventType,
    event: &CGEvent,
    tx: &Sender<InputEvent>,
) -> CallbackResult {
    // 系统因回调超时/用户输入禁用了 tap → 立刻重新启用
    if matches!(
        event_type,
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput
    ) {
        if let Ok(mut guard) = TAP.lock() {
            if let Some(tap) = guard.as_mut() {
                tap.0.enable();
            }
        }
        let _ = tx.send(InputEvent::Log("事件 tap 被系统禁用，已重新启用".into()));
        return CallbackResult::Keep;
    }

    // 自己合成的粘贴事件直接放行，避免死循环
    if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA)
        == crate::paste::PASTE_MARKER
    {
        return CallbackResult::Keep;
    }

    let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
    let flags = event.get_flags();
    let cmd_down = flags.contains(CGEventFlags::CGEventFlagCommand);
    let shift_down = flags.contains(CGEventFlags::CGEventFlagShift);

    if std::env::var_os("CLIPARO_DEBUG_KEYS").is_some() {
        eprintln!(
            "[cliparo][debug] type={:?} keycode={} flags={:#x} cmd={} shift={}",
            event_type,
            keycode,
            flags.bits(),
            cmd_down,
            shift_down
        );
    }

    // 松开 V 后即使还按着 Cmd，下一次按键也要重新判断完整组合。
    let active = COMBO_ACTIVE.load(Ordering::Relaxed);
    if !active || !V_DOWN.load(Ordering::Relaxed) {
        if matches!(event_type, CGEventType::KeyDown) && keycode == KEY_V && cmd_down && shift_down
        {
            COMBO_ACTIVE.store(true, Ordering::Relaxed);
            V_DOWN.store(true, Ordering::Relaxed);
            PANEL_OPEN.store(true, Ordering::Relaxed);
            let _ = tx.send(InputEvent::ShowPanel);
            return CallbackResult::Drop;
        }
        if !active
            || !matches!(
                keycode,
                KEY_CMD | KEY_RIGHT_CMD | KEY_SHIFT | KEY_RIGHT_SHIFT
            )
        {
            return CallbackResult::Keep;
        }
    }

    // 长按时忽略重复按下，松键时只确认一次。
    match keycode {
        KEY_V => {
            if matches!(event_type, CGEventType::KeyUp)
                && V_DOWN.swap(false, Ordering::Relaxed)
                && PANEL_OPEN.swap(false, Ordering::Relaxed)
            {
                let _ = tx.send(release_event(event));
            }
            CallbackResult::Drop
        }
        KEY_CMD | KEY_RIGHT_CMD => {
            // 兜底：面板还没关就松 Cmd，也确认粘贴；已经关过则不重复粘贴
            if matches!(event_type, CGEventType::FlagsChanged) && !cmd_down {
                COMBO_ACTIVE.store(false, Ordering::Relaxed);
                V_DOWN.store(false, Ordering::Relaxed);
                if PANEL_OPEN.swap(false, Ordering::Relaxed) {
                    let _ = tx.send(release_event(event));
                }
            }
            CallbackResult::Drop
        }
        KEY_SHIFT | KEY_RIGHT_SHIFT => CallbackResult::Drop,
        KEY_ESCAPE if matches!(event_type, CGEventType::KeyDown) => {
            COMBO_ACTIVE.store(false, Ordering::Relaxed);
            V_DOWN.store(false, Ordering::Relaxed);
            PANEL_OPEN.store(false, Ordering::Relaxed);
            let _ = tx.send(InputEvent::HidePanel);
            CallbackResult::Drop
        }
        _ => {
            // 面板打开期间用户仍按着 Cmd+Shift：去掉这两个修饰后放行，
            // 否则字母会全大写、数字会变成符号，搜索框没法正常输入。
            strip_combo_modifiers(event, flags);
            CallbackResult::Keep
        }
    }
}

/// 去掉事件上的 Command / Shift 修饰，让字符按正常大小写进入搜索框。
fn strip_combo_modifiers(event: &CGEvent, flags: CGEventFlags) {
    event.set_flags(flags & !(CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift));
}

fn release_event(event: &CGEvent) -> InputEvent {
    let point = event.location();
    InputEvent::ReleaseAt(point.x, point.y)
}

#[cfg(test)]
mod tests {
    use super::{InputEvent, KEY_CMD, KEY_SHIFT, KEY_V, handle_event};
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventType, CallbackResult};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use core_graphics::geometry::CGPoint;
    use std::sync::mpsc::channel;

    #[test]
    fn release_reports_the_pointer_once_and_leaves_regular_paste_alone() {
        use CGEventType::{FlagsChanged, KeyDown, KeyUp};
        let _guard = super::super::tests::PANEL_TEST.lock().unwrap();
        let (tx, rx) = channel();
        let command = CGEventFlags::CGEventFlagCommand;
        let combo = command | CGEventFlags::CGEventFlagShift;
        let outside = CGPoint::new(119.0, 145.0);
        // 在进程内调用回调，不把测试按键发送给系统。
        let key = |code, kind, flags| {
            let source = CGEventSource::new(CGEventSourceStateID::Private).unwrap();
            let event = CGEvent::new_keyboard_event(source, code, matches!(kind, KeyDown)).unwrap();
            event.set_flags(flags);
            event.set_location(outside);
            handle_event(kind, &event, &tx)
        };
        for cmd_first in [false, true] {
            assert!(matches!(key(KEY_V, KeyDown, combo), CallbackResult::Drop));
            assert!(matches!(rx.try_recv(), Ok(InputEvent::ShowPanel)));
            if cmd_first {
                key(KEY_CMD, FlagsChanged, CGEventFlags::empty());
                key(KEY_V, KeyUp, CGEventFlags::empty());
            } else {
                key(KEY_V, KeyUp, combo);
                key(KEY_SHIFT, FlagsChanged, command);
                assert!(matches!(key(KEY_V, KeyDown, command), CallbackResult::Keep));
                assert!(matches!(key(KEY_V, KeyUp, command), CallbackResult::Keep));
                key(KEY_CMD, FlagsChanged, CGEventFlags::empty());
            }
            assert!(matches!(rx.try_recv(), Ok(InputEvent::ReleaseAt(x, y))
                if (x, y) == (outside.x, outside.y)));
            assert!(rx.try_recv().is_err());
        }

        key(KEY_V, KeyDown, combo);
        assert!(matches!(rx.try_recv(), Ok(InputEvent::ShowPanel)));
        crate::ipc::disarm_release();
        key(KEY_V, KeyUp, combo);
        key(KEY_CMD, FlagsChanged, CGEventFlags::empty());
        assert!(rx.try_recv().is_err());
    }
}
