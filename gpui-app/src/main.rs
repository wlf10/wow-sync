//! RealmStats on GPUI Kit.
//!
//! The Tauri window stays the shipping product for now; this binary is the GPUI
//! port `M1`, built and checked next to it. Both use the same `core` crate, so
//! nothing about discovery, upload or history is duplicated here.

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;

use realmstats_gpui::app::RootView;
use realmstats_gpui::menu;

fn main() {
    application()
        .with_assets(assets::Assets)
        .run(|cx| {
            init(cx);
            menu::install(cx);
            menu::register_handlers(cx);

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(
                    None,
                    size(px(1180.), px(940.)),
                    cx,
                )),
                ..TitleBar::window_options()
            };

            open_window(options, cx, |window, cx| {
                window.activate_window();
                window.set_window_title("RealmStats");
                Theme::change(ThemeMode::Dark, Some(window), cx);
                cx.new(|cx| RootView::new(cx))
            })
            .expect("failed to open window");
        });
}
