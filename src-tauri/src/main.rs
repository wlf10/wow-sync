// Без этого атрибута на Windows рядом с окном открывается консоль.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    wowrealmpulse_desktop_lib::run()
}
