//! Native application menu.
//!
//! On macOS the menu lives in the system menu bar, which is where people look
//! for the app's own items; the window's tabs stay, so the same actions are
//! reachable by mouse as before. On Linux and Windows GPUI has no menu-bar
//! platform support, so `set_menus` is a no-op there — the key bindings below
//! still work, and the tabs remain.

use gpui_kit::*;

actions!(realm_pulse, [About, OpenSettings, CheckUpdates, QuitApp]);

/// Build the menu bar and the shortcuts that mirror it.
pub fn install(cx: &mut App) {
    let app_menu = Menu::new("RealmStats").items(vec![
        MenuItem::action("О программе RealmStats", About),
        MenuItem::separator(),
        MenuItem::action("Настройки…", OpenSettings),
        MenuItem::action("Проверить обновления…", CheckUpdates),
        MenuItem::separator(),
        MenuItem::action("Завершить RealmStats", QuitApp),
    ]);

    cx.set_menus(vec![app_menu]);

    cx.bind_keys([
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-q", QuitApp, None),
        // Linux and Windows: the same actions without a menu bar.
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("ctrl-q", QuitApp, None),
    ]);
}

/// Actions that do not belong to a view are handled once, globally.
pub fn register_handlers(cx: &mut App) {
    cx.on_action(|_: &QuitApp, cx: &mut App| cx.quit());
}
