//! 只从项目的稳定版 Release 检查更新。安装包和签名留在原生层，面板只传回所见版本。
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, State,
    menu::{CheckMenuItem, MenuItem},
};
use tauri_plugin_updater::{Update, UpdaterExt};

const CHECK_INTERVAL: Duration = Duration::from_secs(15 * 60);
const RELEASES: &str = "https://github.com/kamisheng/cliparo/releases/download/";

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Available,
    Downloading,
    Installing,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
pub struct Status {
    version: String,
    phase: Phase,
    percent: Option<u8>,
}

#[derive(Default)]
struct Pending {
    checking: bool,
    candidate: Option<Update>,
    status: Option<Status>,
}

impl Pending {
    fn busy(&self) -> bool {
        self.status
            .as_ref()
            .is_some_and(|s| matches!(s.phase, Phase::Downloading | Phase::Installing))
    }

    fn begin(&mut self, version: &str) -> Option<Update> {
        if self.busy() || self.candidate.as_ref()?.version != version {
            return None;
        }
        self.status = Some(Status {
            version: version.into(),
            phase: Phase::Downloading,
            percent: None,
        });
        self.candidate.take()
    }
}

pub struct Updates {
    pending: Mutex<Pending>,
    action: MenuItem<tauri::Wry>,
    automatic: CheckMenuItem<tauri::Wry>,
}

fn supported() -> bool {
    if cfg!(debug_assertions) {
        return false;
    }
    // 解压替换只适用于 .app，直接运行的裸二进制所在目录不能作为更新目标。
    #[cfg(target_os = "macos")]
    return std::env::current_exe().is_ok_and(|exe| {
        exe.parent()
            .is_some_and(|dir| dir.ends_with("Contents/MacOS"))
            && exe
                .ancestors()
                .nth(3)
                .is_some_and(|dir| dir.extension().is_some_and(|ext| ext == "app"))
    });
    #[cfg(target_os = "windows")]
    return tauri::utils::platform::bundle_type().is_some();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    false
}

pub fn setup(app: &AppHandle, menu: &tauri::menu::Menu<tauri::Wry>) -> tauri::Result<()> {
    if !supported() {
        return Ok(());
    }
    let enabled = app.state::<crate::AppState>().db.auto_update_checks();
    let action = MenuItem::with_id(app, "updates", "检查更新", true, None::<&str>)?;
    let automatic = CheckMenuItem::with_id(
        app,
        "auto-updates",
        "自动检查更新",
        true,
        enabled,
        None::<&str>,
    )?;
    menu.append(&action)?;
    menu.append(&automatic)?;
    app.manage(Updates {
        pending: Mutex::default(),
        action,
        automatic,
    });
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        loop {
            if app
                .state::<Updates>()
                .automatic
                .is_checked()
                .unwrap_or(false)
            {
                check(&app, false);
            }
            std::thread::sleep(CHECK_INTERVAL);
        }
    });
    Ok(())
}

pub fn toggle(app: &AppHandle) {
    let menu = &app.state::<Updates>().automatic;
    if let Ok(enabled) = menu.is_checked() {
        if app
            .state::<crate::AppState>()
            .db
            .set_auto_update_checks(enabled)
            .is_err()
        {
            let _ = menu.set_checked(!enabled);
        } else if enabled {
            check(app, false);
        }
    }
}

fn valid_asset(
    url: &str,
    version: &str,
    installer: Option<tauri::utils::config::BundleType>,
) -> bool {
    use tauri::utils::config::BundleType;
    let name = match installer {
        Some(BundleType::App) => "Cliparo_aarch64.app.tar.gz".to_string(),
        Some(BundleType::Nsis) => format!("Cliparo_{version}_x64-setup.exe"),
        Some(BundleType::Msi) => format!("Cliparo_{version}_x64_en-US.msi"),
        _ => return false,
    };
    url == format!("{RELEASES}v{version}/{name}")
}

fn builder<R: tauri::Runtime>(app: &AppHandle<R>) -> tauri_plugin_updater::UpdaterBuilder {
    app.updater_builder()
        .timeout(Duration::from_secs(15))
        .version_comparator(|current, remote| {
            remote.version.pre.is_empty()
                && remote.version.build.is_empty()
                && remote.version > current
        })
}

pub fn check(app: &AppHandle, manual: bool) {
    let updates = app.state::<Updates>();
    {
        let mut pending = updates.pending.lock().unwrap();
        if manual && pending.candidate.is_some() {
            drop(pending);
            crate::panel::request_show(app);
            return;
        }
        if pending.checking || pending.busy() {
            return;
        }
        pending.checking = true;
    }
    if manual {
        let _ = updates.action.set_text("正在检查更新…");
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = async { builder(&app).build()?.check().await }.await;
        let updates = app.state::<Updates>();
        let (label, status) = {
            let mut pending = updates.pending.lock().unwrap();
            pending.checking = false;
            if pending.busy() {
                return;
            }
            let label = match result {
                Ok(Some(update))
                    if valid_asset(
                        update.download_url.as_str(),
                        &update.version,
                        tauri::utils::platform::bundle_type(),
                    ) && !update.signature.is_empty() =>
                {
                    pending.status = Some(Status {
                        version: update.version.clone(),
                        phase: Phase::Available,
                        percent: None,
                    });
                    pending.candidate = Some(update);
                    "查看可用更新"
                }
                Ok(None) => {
                    pending.status = None;
                    pending.candidate = None;
                    if manual {
                        "已是最新版本 · 再次检查"
                    } else {
                        "检查更新"
                    }
                }
                // 暂时离线时仍允许重试上次找到的更新。
                _ if pending.candidate.is_some() => "查看可用更新",
                _ if manual => "检查失败 · 重试",
                _ => "检查更新",
            };
            (label, pending.status.clone())
        };
        let _ = app.emit("clip://update-status", &status);
        let _ = updates.action.set_text(label);
        if manual && status.is_some() {
            crate::panel::request_show(&app);
        }
    });
}

#[tauri::command]
pub fn get_update_status(app: AppHandle) -> Option<Status> {
    app.try_state::<Updates>()?
        .pending
        .lock()
        .unwrap()
        .status
        .clone()
}

fn progress(received: u64, total: Option<u64>) -> Option<u8> {
    total
        .filter(|&size| size > 0)
        .map(|size| (received.saturating_mul(100) / size).min(100) as u8)
}

fn report(app: &AppHandle, phase: Phase, percent: Option<u8>) {
    let updates = app.state::<Updates>();
    let status = {
        let mut pending = updates.pending.lock().unwrap();
        let Some(status) = &mut pending.status else {
            return;
        };
        status.phase = phase;
        status.percent = percent;
        status.clone()
    };
    let _ = app.emit("clip://update-status", status);
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    updates: State<'_, Updates>,
    version: String,
) -> Result<(), ()> {
    let mut update = updates.pending.lock().unwrap().begin(&version).ok_or(())?;
    let _ = updates.action.set_enabled(false);
    report(&app, Phase::Downloading, None);
    let mut received = 0;
    let mut previous = None;
    update.timeout = Some(Duration::from_secs(300));
    let result = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                let percent = progress(received, total);
                if percent != previous {
                    report(&app, Phase::Downloading, percent);
                    previous = percent;
                }
            },
            || {},
        )
        .await;
    if let Ok(bytes) = result {
        report(&app, Phase::Installing, None);
        let installer = update.clone();
        let installed =
            tauri::async_runtime::spawn_blocking(move || installer.install(bytes)).await;
        if matches!(installed, Ok(Ok(()))) {
            // Windows 安装器会退出旧进程并重新启动应用。
            app.restart();
        }
    }
    updates.pending.lock().unwrap().candidate = Some(update);
    report(&app, Phase::Failed, None);
    let _ = updates.action.set_enabled(true);
    Ok(())
}

#[cfg(test)]
mod tests;
