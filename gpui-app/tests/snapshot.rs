//! Headless screenshots of the window's tabs.
//!
//! There is no display server in CI or in the build container, and a windowed
//! GPUI process renders a black frame there. GPUI's headless platform renders
//! with the real renderer into an image instead, which is the only honest visual
//! check available in that environment.

use std::sync::Arc;

// Only the pieces the test needs: a glob import would pull gpui's own `test`
// macro over std's `#[test]`.
use gpui_kit::platform::current_headless_renderer;
use gpui_kit::{px, size, AppContext, HeadlessAppContext};
use gpui_wgpu::CosmicTextSystem;

use realmstats_gpui::app::RootView;
use wowrealmpulse_core::stats::Stats;

fn fixture() -> Stats {
    serde_json::from_str(include_str!("fixtures/stats.json")).expect("fixture parses")
}

/// Renders one tab into a PNG and returns the share of non-black pixels.
///
/// A blank frame is the failure this helper exists to catch: black pixels are
/// what a broken renderer produces, and such a test would otherwise pass.
fn shoot(tab: usize, path: &str) -> f64 {
    let stats = fixture();

    let text_system = Arc::new(CosmicTextSystem::new("sans-serif"));
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(gpui_kit::assets::Assets),
        || current_headless_renderer(),
    );

    // `init` installs the component theme; without it the first `cx.theme()`
    // panics with "no state of type Theme exists".
    cx.update(|app| {
        gpui_kit::init(app);
        gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, app);
    });

    let window = cx
        .open_window(size(px(1180.), px(940.)), |_window, cx| {
            let mut view = RootView::preview(stats.clone(), Vec::new());
            view.active = tab;
            cx.new(|_| view)
        })
        .expect("window opens");

    // Charts animate from zero, so a single parked frame is drawn empty. Advancing
    // the simulated clock runs those animations to their end state.
    for _ in 0..12 {
        cx.advance_clock(std::time::Duration::from_millis(120));
        cx.run_until_parked();
    }

    let image = cx
        .capture_screenshot(window.into())
        .expect("frame captured");
    image.save(path).expect("png saved");

    let mut light = 0usize;
    for pixel in image.pixels() {
        let [r, g, b, _] = pixel.0;
        if r > 90 || g > 90 || b > 90 {
            light += 1;
        }
    }
    let total = (image.width() * image.height()) as usize;
    let share = light as f64 / total as f64;
    println!("снимок {path}: {}x{}, светлых {:.2}%", image.width(), image.height(), share * 100.0);
    share
}

#[test]
fn renders_statistics_tab() {
    let path = std::env::var("SNAPSHOT_PATH")
        .unwrap_or_else(|_| "/tmp/realmstats-gpui-stats.png".to_string());
    let share = shoot(0, &path);
    assert!(
        share > 0.01,
        "кадр почти пустой: светлых пикселей {:.2}% — рендер не нарисовал интерфейс",
        share * 100.0
    );
}

#[test]
fn renders_sync_tab() {
    let path = std::env::var("SNAPSHOT_SYNC_PATH")
        .unwrap_or_else(|_| "/tmp/realmstats-gpui-sync.png".to_string());
    let share = shoot(1, &path);
    // The sync tab is text on dark cards — no big numbers and no charts, so the
    // share of bright pixels is an order of magnitude lower than on statistics.
    assert!(
        share > 0.002,
        "кадр почти пустой: светлых пикселей {:.2}% — рендер не нарисовал интерфейс",
        share * 100.0
    );
}
