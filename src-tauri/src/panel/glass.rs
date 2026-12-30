//! 透明窗口覆盖显示器，原生材质只覆盖前端测得的可见区域。

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "windows")]
mod windows;

#[derive(Clone, Copy, PartialEq, serde::Deserialize)]
pub struct Pane {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    radius: f64,
}

impl Pane {
    fn valid(&self) -> bool {
        (0.0..=65536.0).contains(&self.x)
            && (0.0..=65536.0).contains(&self.y)
            && (1.0..=640.0).contains(&self.width)
            && (1.0..=320.0).contains(&self.height)
            && (0.0..=self.width.min(self.height) / 2.0).contains(&self.radius)
    }

    fn scaled(self, scale: f64) -> Self {
        Self {
            x: self.x * scale,
            y: self.y * scale,
            width: self.width * scale,
            height: self.height * scale,
            radius: self.radius * scale,
        }
    }
}

#[tauri::command]
pub async fn sync_panel_glass(
    window: tauri::WebviewWindow,
    panes: Vec<Pane>,
    viewport_width: f64,
) -> &'static str {
    // 搜索栏、十条记录和预览。只接收几何信息，不读取桌面像素。
    if window.label() != super::PANEL_LABEL
        || !(1.0..=65536.0).contains(&viewport_width)
        || panes.len() > 12
        || !panes.iter().all(Pane::valid)
    {
        return "plain";
    }
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    let panel = window.clone();
    let _ = window.run_on_main_thread(move || {
        if !super::PENDING.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        #[cfg(target_os = "macos")]
        let applied = mac::sync(&panel, &panes, viewport_width);
        #[cfg(target_os = "windows")]
        let applied = if windows::sync(&panel, &panes, viewport_width) {
            "blur"
        } else {
            "plain"
        };
        let _ = tx.try_send(applied);
    });
    rx.recv().await.unwrap_or("plain")
}
