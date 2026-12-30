use std::cell::RefCell;

use objc2::{MainThreadMarker, rc::Retained, runtime::AnyClass};
use objc2_app_kit::{
    NSGlassEffectView, NSGlassEffectViewStyle, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::Pane;

thread_local! {
    static VIEWS: RefCell<Vec<Retained<NSView>>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn sync(window: &tauri::WebviewWindow, panes: &[Pane], viewport: f64) -> &'static str {
    let (Some(mtm), Ok(ptr)) = (MainThreadMarker::new(), window.ns_view()) else {
        return "plain";
    };
    // 窗口在主线程调用期间持有 contentView；材质在 WebView 下层，不接管键鼠。
    let Some(root) = (unsafe { ptr.cast::<NSView>().as_ref() }) else {
        return "plain";
    };
    let size = root.bounds().size;
    let flipped = root.isFlipped();
    let glass = AnyClass::get(c"NSGlassEffectView").is_some();
    VIEWS.with_borrow_mut(|views| {
        for (i, pane) in panes.iter().enumerate() {
            let p = pane.scaled(size.width / viewport);
            let y = if flipped {
                p.y
            } else {
                size.height - p.y - p.height
            };
            let frame = NSRect::new(NSPoint::new(p.x, y), NSSize::new(p.width, p.height));
            if i == views.len() {
                let view = if glass {
                    let lens = NSGlassEffectView::initWithFrame(mtm.alloc(), frame);
                    lens.setStyle(NSGlassEffectViewStyle::Clear);
                    lens.into_super()
                } else {
                    let effect = NSVisualEffectView::initWithFrame(mtm.alloc(), frame);
                    effect.setMaterial(NSVisualEffectMaterial::Popover);
                    effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
                    effect.setState(NSVisualEffectState::Active);
                    effect.setWantsLayer(true);
                    effect.into_super()
                };
                root.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, None);
                views.push(view);
            }
            let view = &views[i];
            // 拉伸时仅更新变形的卡片，避免每帧重排其余玻璃视图。
            if view.frame() != frame {
                view.setFrame(frame);
            }
            if glass && let Some(glass) = view.downcast_ref::<NSGlassEffectView>() {
                if glass.cornerRadius() != p.radius {
                    glass.setCornerRadius(p.radius);
                }
            } else if let Some(layer) = view.layer() {
                layer.setCornerRadius(p.radius);
                layer.setMasksToBounds(true);
            }
            if view.isHidden() {
                view.setHidden(false);
            }
        }
        for view in views.iter().skip(panes.len()) {
            if !view.isHidden() {
                view.setHidden(true);
            }
        }
    });
    if panes.is_empty() {
        "plain"
    } else if glass {
        "glass"
    } else {
        "blur"
    }
}
