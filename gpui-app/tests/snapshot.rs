//! Headless screenshot of the statistics tab.
//!
//! There is no display server in CI or in the build container, and a windowed
//! GPUI process renders a black frame there. GPUI's headless platform renders
//! with the real renderer into an image instead, which is the only honest visual
//! check available in that environment.

use std::sync::Arc;

// Only the pieces the test needs: a glob import would pull gpui's own `test`
// macro over std's `#[test]`.
use gpui_kit::HeadlessAppContext;
use gpui_kit::platform::current_headless_renderer;
use gpui_kit::{px, size, AppContext};
use gpui_wgpu::CosmicTextSystem;

use realmstats_gpui::app::RootView;
use wowrealmpulse_core::stats::Stats;

fn fixture() -> Stats {
    serde_json::from_str(include_str!("fixtures/stats.json")).expect("fixture parses")
}

#[test]
fn renders_statistics_tab() {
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
            cx.new(|_| RootView::preview(stats.clone(), Vec::new()))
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
    let path = std::env::var("SNAPSHOT_PATH")
        .unwrap_or_else(|_| "/tmp/realmstats-gpui-stats.png".to_string());
    image.save(&path).expect("png saved");

    // A blank frame is the failure this test exists to catch: black pixels are
    // what a broken renderer produces, and it would otherwise pass silently.
    let mut dark = 0usize;
    let mut light = 0usize;
    for pixel in image.pixels() {
        let [r, g, b, _] = pixel.0;
        if r < 24 && g < 24 && b < 24 {
            dark += 1;
        } else if r > 90 || g > 90 || b > 90 {
            light += 1;
        }
    }
    let total = (image.width() * image.height()) as usize;
    println!(
        "снимок {path}: {}x{}, тёмных {:.1}%, светлых {:.1}%",
        image.width(),
        image.height(),
        dark as f64 * 100.0 / total as f64,
        light as f64 * 100.0 / total as f64,
    );

    assert!(
        light as f64 / total as f64 > 0.01,
        "кадр почти пустой: светлых пикселей {:.2}% — рендер не нарисовал интерфейс",
        light as f64 * 100.0 / total as f64
    );
}
