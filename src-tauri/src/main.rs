// Without this attribute Windows opens a console next to the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    wowrealmpulse_desktop_lib::run()
}
