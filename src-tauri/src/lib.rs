mod clipboard;
mod input;
mod ipc;
mod panel;
mod paste;
mod storage;
mod updater;

use std::sync::Mutex;

use tauri::{
    AppHandle, Manager,
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
};

/// 全局共享状态。
pub struct AppState {
    pub db: storage::Db,
    pub selection: Mutex<ipc::Selection>,
}

#[tauri::command]
fn ping() -> String {
    format!("cliparo {}", env!("CARGO_PKG_VERSION"))
}

#[tauri::command]
fn show_panel(app: AppHandle) {
    panel::request_show(&app);
}

/// 前端渲染完成后调用，避免打开时闪两次。
#[tauri::command]
fn reveal_panel(app: AppHandle) {
    panel::reveal(&app);
}

#[tauri::command]
fn hide_panel(app: AppHandle) {
    panel::hide_panel(&app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // 重复启动时直接唤起已运行实例的面板，避免装两个全局键盘钩子
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        panel::request_show(app);
    }));
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());
    builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            updater::get_update_status,
            updater::install_update,
            ping,
            show_panel,
            reveal_panel,
            hide_panel,
            panel::glass::sync_panel_glass,
            ipc::get_items,
            ipc::get_item_text,
            ipc::get_item_image,
            ipc::get_file_icon,
            ipc::get_file_image,
            ipc::disarm_release,
            #[cfg(target_os = "windows")]
            input::release_panel_key,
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
            let db =
                storage::Db::open(&data_dir.join("cliparo.db")).map_err(std::io::Error::other)?;
            app.manage(AppState {
                db,
                selection: Mutex::default(),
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
    let menu = Menu::with_items(app, &[&show])?;
    updater::setup(app, &menu)?;
    menu.append(&quit)?;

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
            "updates" => updater::check(app, true),
            "auto-updates" => updater::toggle(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    eprintln!("[cliparo] 托盘图标已创建");

    Ok(())
}
