use super::History;
use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBounds, WindowKind, WindowOptions, div, px, rgb, size,
};
use std::time::Duration;

pub(super) struct Toast(String);

impl Render for Toast {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x171b20))
            .text_color(rgb(0xe5eaf0))
            .p_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0x9da7b1))
                    .child("Angii · Currency Exchange"),
            )
            .child(div().text_sm().child(self.0.clone()))
    }
}

impl History {
    pub(super) fn dismiss_overlay(&mut self, cx: &mut Context<Self>) {
        self.overlay_epoch += 1;
        if let Some(handle) = self.overlay.take() {
            _ = handle.update(cx, |_, window, _| window.remove_window());
        }
    }

    pub(super) fn show_overlay(&mut self, message: String, cx: &mut Context<Self>) {
        if !self.overlay_enabled {
            return;
        }
        self.dismiss_overlay(cx);
        let epoch = self.overlay_epoch;
        let kind = overlay_kind(cx);
        let mut bounds = Bounds::centered(None, size(px(430.), px(96.)), cx);
        if let Some(display) = cx.primary_display() {
            let display = display.bounds();
            bounds.origin.x = display.origin.x + display.size.width - bounds.size.width - px(24.);
            bounds.origin.y = display.origin.y + px(54.);
        }
        let open = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                kind,
                focus: false,
                is_resizable: false,
                is_movable: false,
                ..Default::default()
            },
            |window, cx| {
                window.set_input_region(Some(&[]));
                cx.new(|_| Toast(message))
            },
        );
        cx.spawn(async move |view, cx| {
            let Ok(handle) = open.await else { return };
            let current = view
                .update(cx, |view, _| {
                    if view.overlay_epoch != epoch {
                        return false;
                    }
                    view.overlay = Some(handle);
                    true
                })
                .unwrap_or(false);
            if !current {
                _ = handle.update(cx, |_, window, _| window.remove_window());
                return;
            }
            cx.background_executor().timer(Duration::from_secs(4)).await;
            _ = handle.update(cx, |_, window, _| window.remove_window());
            _ = view.update(cx, |view, _| {
                if view.overlay_epoch == epoch {
                    view.overlay = None;
                }
            });
        })
        .detach();
    }
}

fn overlay_kind(cx: &App) -> WindowKind {
    #[cfg(target_os = "linux")]
    if cx.compositor_name() == "Wayland" {
        use gpui::layer_shell::{Anchor, KeyboardInteractivity, LayerShellOptions};
        return WindowKind::LayerShell(LayerShellOptions {
            namespace: "angii".into(),
            anchor: Anchor::TOP | Anchor::RIGHT,
            margin: Some((px(16.), px(24.), px(0.), px(0.))),
            keyboard_interactivity: KeyboardInteractivity::None,
            ..Default::default()
        });
    }
    let _ = cx;
    WindowKind::PopUp
}
