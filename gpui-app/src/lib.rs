//! RealmStats on GPUI Kit — window state, screens, menu and formatting.
//!
//! Split into a library so both the binary and the headless screenshot test can
//! build the same `RootView`.

pub mod app;
pub mod fmt;
pub mod menu;
pub mod screens;
pub mod updates;
