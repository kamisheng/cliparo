//! 将圆角材质直接放在 WebView 下面，窗口其余区域保持透明。
use windows::{
    System::{DispatcherQueue, DispatcherQueueController},
    UI::{
        Composition::{
            CompositionBackdropBrush, CompositionRoundedRectangleGeometry, Compositor,
            ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual,
        },
        ViewManagement::UISettings,
    },
    Win32::{
        Foundation::HWND,
        Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute},
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController,
            DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
        },
    },
    core::{Interface, Result},
};

use super::Pane;
use std::cell::{OnceCell, RefCell};

struct Layer {
    visual: SpriteVisual,
    geometry: CompositionRoundedRectangleGeometry,
    frame: Option<Pane>,
}

impl Layer {
    fn apply(&mut self, pane: Pane) -> Result<()> {
        if self.frame == Some(pane) {
            return Ok(());
        }
        let mut size = self.geometry.Size()?;
        size.X = pane.width as f32;
        size.Y = pane.height as f32;
        self.geometry.SetSize(size)?;
        let mut radius = size;
        radius.X = pane.radius as f32;
        radius.Y = radius.X;
        self.geometry.SetCornerRadius(radius)?;
        let mut offset = self.visual.Offset()?;
        offset.X = pane.x as f32;
        offset.Y = pane.y as f32;
        self.visual.SetOffset(offset)?;
        self.visual.SetSize(size)?;
        if self.frame.is_none() {
            self.visual.SetIsVisible(true)?;
        }
        self.frame = Some(pane);
        Ok(())
    }
}

struct Backdrop {
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    settings: UISettings,
    layers: RefCell<Vec<Layer>>,
    brush: CompositionBackdropBrush,
    compositor: Compositor,
    _queue: Option<DispatcherQueueController>,
}

thread_local! {
    static BACKDROP: OnceCell<Option<Backdrop>> = const { OnceCell::new() };
}

impl Backdrop {
    fn new(hwnd: HWND) -> Result<Self> {
        // Tauri 已初始化 STA。与 WebView 共用 UI 线程及其消息循环。
        let queue = if DispatcherQueue::GetForCurrentThread().is_ok() {
            None
        } else {
            Some(unsafe {
                CreateDispatcherQueueController(DispatcherQueueOptions {
                    dwSize: size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_NONE,
                })?
            })
        };
        let compositor = Compositor::new()?;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        let enabled = 1i32;
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH,
                std::ptr::from_ref(&enabled).cast(),
                size_of_val(&enabled) as u32,
            )?;
        }
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        let brush = compositor.CreateHostBackdropBrush()?;
        let root = compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        Ok(Self {
            _target: target,
            root,
            settings: UISettings::new()?,
            layers: RefCell::new(Vec::new()),
            brush,
            compositor,
            _queue: queue,
        })
    }

    fn layer(&self) -> Result<Layer> {
        let geometry = self.compositor.CreateRoundedRectangleGeometry()?;
        let clip = self.compositor.CreateGeometricClipWithGeometry(&geometry)?;
        let visual = self.compositor.CreateSpriteVisual()?;
        visual.SetClip(&clip)?;
        visual.SetOpacity(0.55)?;
        visual.SetBrush(&self.brush)?;
        self.root.Children()?.InsertAtTop(&visual)?;
        Ok(Layer {
            visual,
            geometry,
            frame: None,
        })
    }

    fn update(&self, panes: &[Pane], scale: f64) -> Result<bool> {
        // 卡片拉伸只更新有变化的圆角和位置，搜索、预览切换时复用最多十二层。
        let panes = if self.settings.AdvancedEffectsEnabled()? {
            panes
        } else {
            &[]
        };
        let mut layers = self.layers.borrow_mut();
        for (i, pane) in panes.iter().enumerate() {
            if i == layers.len() {
                layers.push(self.layer()?);
            }
            layers[i].apply(pane.scaled(scale))?;
        }
        for layer in layers.iter_mut().skip(panes.len()) {
            if layer.frame.is_some() {
                layer.visual.SetIsVisible(false)?;
                layer.frame = None;
            }
        }
        Ok(!panes.is_empty())
    }
}

pub(super) fn sync(window: &tauri::WebviewWindow, panes: &[Pane], viewport: f64) -> bool {
    let (Ok(hwnd), Ok(size)) = (window.hwnd(), window.inner_size()) else {
        return false;
    };
    BACKDROP.with(|cell| {
        let Some(backdrop) = cell.get_or_init(|| Backdrop::new(HWND(hwnd.0)).ok()) else {
            return false;
        };
        backdrop
            .update(panes, size.width as f64 / viewport)
            .unwrap_or(false)
    })
}
