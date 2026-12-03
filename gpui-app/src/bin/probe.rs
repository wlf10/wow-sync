//! Environment probe: the smallest window that proves GPUI paints here.
//!
//! Kept as a second binary so the headless screenshot check can distinguish
//! "our layout is wrong" from "this display cannot present a GPUI frame".

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;

struct Probe;

impl Render for Probe {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(gpui::rgb(0xcc2222))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_2xl()
                    .text_color(gpui::rgb(0xffffff))
                    .child("GPUI probe: если видно этот текст, рендер работает"),
            )
    }
}

fn main() {
    application()
        .with_assets(assets::Assets)
        .run(|cx| {
            init(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(900.), px(300.)), cx)),
                ..TitleBar::window_options()
            };
            open_window(options, cx, |window, cx| {
                window.set_window_title("GPUIProbe");
                Theme::change(ThemeMode::Dark, Some(window), cx);
                cx.new(|_| Probe)
            })
            .expect("failed to open window");
        });
}
