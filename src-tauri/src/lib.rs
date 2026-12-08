mod clipboard;
mod input;
mod ipc;
mod panel;
mod paste;
mod storage;

use std::sync::atomic::AtomicI64;

use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

/// 全局共享状态：数据库 + 当前选中项（供原生层 confirm 时直接使用）。
pub struct AppState {
    pub db: storage::Db,
    pub selected_id: AtomicI64,
}

/// M0 自检：确认前后端 IPC 通道已连通。
#[tauri::command]
fn ping() -> String {
    format!("cliparo m0 {}", env!("CARGO_PKG_VERSION"))
}

/// 手动弹出面板（M0 用托盘菜单触发，验证面板本身不依赖热键也能工作）。
#[tauri::command]
fn show_panel(app: AppHandle) {
    panel::request_show(&app);
}

/// 前端把内容渲染好后调用：真正显示面板，避免打开时闪两下。
#[tauri::command]
fn reveal_panel(app: AppHandle) {
    panel::reveal(&app);
}

/// 关闭面板（前端 Esc 调用）。
#[tauri::command]
fn hide_panel(app: AppHandle) {
    panel::hide_panel(&app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_nspanel::init())
        .invoke_handler(tauri::generate_handler![
            ping,
            show_panel,
            reveal_panel,
            hide_panel,
            ipc::get_items,
            ipc::get_item_image,
            ipc::get_file_icon,
            ipc::get_file_image,
            ipc::set_pending_file_loads,
            ipc::set_selection,
            ipc::paste_item,
            ipc::pin_item,
            ipc::delete_item
        ])
        .setup(|app| {
            // 菜单栏应用：不占 Dock、不抢焦点
            #[cfg(target_os = "macos")]
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|err| std::io::Error::other(format!("定位数据目录失败: {err}")))?;
            let db = storage::Db::open(&data_dir.join("cliparo.db"))
                .map_err(std::io::Error::other)?;
            app.manage(AppState {
                db,
                selected_id: AtomicI64::new(0),
            });

            setup_tray(app.handle())?;
            panel::create_panel(app.handle())?;
            input::start(app.handle().clone());
            clipboard::start(app.handle().clone());

            // 诊断用：CLIPARO_AUTOSHOW=1 时启动 2 秒后自动弹面板
            if std::env::var_os("CLIPARO_AUTOSHOW").is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    panel::request_show(&handle);
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示面板", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 Cliparo", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    TrayIconBuilder::with_id("cliparo-tray")
        .icon(icon)
        .title("Cliparo")
        .tooltip("Cliparo")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                panel::request_show(app);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    eprintln!("[cliparo] 托盘图标已创建（菜单栏右上角，带 Cliparo 文字）");

    Ok(())
}
