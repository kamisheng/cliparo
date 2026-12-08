//! macOS 全局键拦截：CGEventTap。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;

use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventType, CallbackResult, EventField,
};
use tauri::{AppHandle, Emitter, Manager};

/// 虚拟键码（Carbon HIToolbox 定义）
const KEY_V: u16 = 0x09;
const KEY_CMD: u16 = 0x37;
const KEY_RIGHT_CMD: u16 = 0x36;
const KEY_SHIFT: u16 = 0x38;
const KEY_RIGHT_SHIFT: u16 = 0x3C;
const KEY_ESCAPE: u16 = 0x35;

enum InputEvent {
    ShowPanel,
    HidePanel,
    ConfirmPaste,
    Log(String),
}

/// CGEventTap 内部含 CFMachPort，本身未标 Send/Sync。
/// 实际只在创建它的 runloop 线程上访问，Mutex 再兜一层，这里手动断言线程安全。
struct TapHolder(CGEventTap<'static>);
unsafe impl Send for TapHolder {}
unsafe impl Sync for TapHolder {}

static TAP: Mutex<Option<TapHolder>> = Mutex::new(None);
/// 组合键是否处于“已触发、等待松手确认”的状态（回调里无锁读写）
static COMBO_ACTIVE: AtomicBool = AtomicBool::new(false);
/// 触发键 V 是否仍被按住（区分“触发键抬起”和后续搜索输入）
static V_DOWN: AtomicBool = AtomicBool::new(false);
/// 面板当前是否处于打开状态（V 抬起关闭后，松 Cmd 不再重复粘贴）
static PANEL_OPEN: AtomicBool = AtomicBool::new(false);
/// 用户已松手、但因缩略图还在加载而暂缓的粘贴（加载完自动执行）
static PENDING_CONFIRM: AtomicBool = AtomicBool::new(false);
/// 是否已有线程在等加载结束（避免重复起等待线程）
static WAITING_LOAD: AtomicBool = AtomicBool::new(false);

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
/// 注意：没有这个权限时 CGEventTap 仍可能创建成功，但完全收不到键盘事件。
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
    let worker_tx = tx.clone();
    std::thread::spawn(move || worker_loop(worker_app, rx, worker_tx));

    let callback_tx = tx.clone();
    let tap = CGEventTap::new(
        CGEventTapLocation::HID,
        CGEventTapPlacement::HeadInsertEventTap,
        CGEventTapOptions::Default,
        // 注意：TapDisabledByTimeout / TapDisabledByUserInput 不能放进这里，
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
    // 系统因回调超时/用户输入禁用了 tap → 立刻重启用（M4 再加 watchdog）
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

    // 自己合成的粘贴事件：放行，绝不吞（否则死循环）
    if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA)
        == crate::paste::PASTE_MARKER
    {
        return CallbackResult::Keep;
    }

    let keycode =
        event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16;
    let flags = event.get_flags();
    let cmd_down = flags.contains(CGEventFlags::CGEventFlagCommand);
    let shift_down = flags.contains(CGEventFlags::CGEventFlagShift);

    if std::env::var_os("CLIPARO_DEBUG_KEYS").is_some() {
        eprintln!(
            "[cliparo][debug] type={:?} keycode={} flags={:#x} cmd={} shift={}",
            event_type, keycode, flags.bits(), cmd_down, shift_down
        );
    }

    // 未触发时：只认 Cmd+Shift+V 的 keydown，其余一律放行（普通 Cmd+V 绝不受影响）
    if !COMBO_ACTIVE.load(Ordering::Relaxed) {
        if matches!(event_type, CGEventType::KeyDown)
            && keycode == KEY_V
            && cmd_down
            && shift_down
        {
            COMBO_ACTIVE.store(true, Ordering::Relaxed);
            V_DOWN.store(true, Ordering::Relaxed);
            PANEL_OPEN.store(true, Ordering::Relaxed);
            let _ = tx.send(InputEvent::ShowPanel);
            return CallbackResult::Drop;
        }
        return CallbackResult::Keep;
    }

    // 已触发：按住 V 开面板，松开 V 关闭并粘贴；期间 Cmd/Shift 事件全部吞掉
    match keycode {
        KEY_V => {
            match event_type {
                CGEventType::KeyDown => {
                    // 长按的 repeat 忽略；重新按下则再次打开
                    if !V_DOWN.swap(true, Ordering::Relaxed) {
                        PANEL_OPEN.store(true, Ordering::Relaxed);
                        let _ = tx.send(InputEvent::ShowPanel);
                    }
                    CallbackResult::Drop
                }
                CGEventType::KeyUp => {
                    if V_DOWN.swap(false, Ordering::Relaxed) {
                        // 面板可能已被点击/Enter 关掉，此时不再重复粘贴
                        if PANEL_OPEN.swap(false, Ordering::Relaxed) {
                            let _ = tx.send(InputEvent::ConfirmPaste);
                        }
                    }
                    CallbackResult::Drop
                }
                _ => CallbackResult::Drop,
            }
        }
        KEY_CMD | KEY_RIGHT_CMD => {
            // 兜底：面板还没关就松 Cmd，也确认粘贴；已经关过则不重复粘贴
            if matches!(event_type, CGEventType::FlagsChanged) && !cmd_down {
                COMBO_ACTIVE.store(false, Ordering::Relaxed);
                V_DOWN.store(false, Ordering::Relaxed);
                if PANEL_OPEN.swap(false, Ordering::Relaxed) {
                    let _ = tx.send(InputEvent::ConfirmPaste);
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
    event.set_flags(
        flags & !(CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift),
    );
}

/// 面板经其他路径关闭时调用，避免松 V 时重复确认粘贴。
/// 同时取消「等加载结束再粘贴」的待执行动作：面板都已关闭，就不该再自动粘贴。
pub fn mark_panel_closed() {
    PANEL_OPEN.store(false, Ordering::Relaxed);
    PENDING_CONFIRM.store(false, Ordering::Relaxed);
}

/// 用户主动点了某个条目（走 paste_item 命令），要取消等待中的自动粘贴，
/// 否则加载结束后还会再粘贴一次，形成双粘贴。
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
                // 注意要「记住这次松手」，等加载结束由等待线程补发一次 ConfirmPaste，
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
                            // 加超时兜底：万一前端计数异常（页面重载等），最多等 20s 就强行粘贴，
                            // 绝不能让面板卡死。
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
                    "[cliparo] 事件: confirm-paste（已收到 Cmd 松开）loads={} pending={}",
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
    let id = state.selected_id.load(Ordering::Relaxed);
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