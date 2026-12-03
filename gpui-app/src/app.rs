//! Window state and tab shell.
//!
//! One view owns everything in `M1`: the three tabs, the fetched statistics and
//! the discovered WoW clients. Screens are pure render functions over this
//! state, so a later split into `Entity<screens>` stays mechanical.

use gpui_kit::component::notification::Notification;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{v_flex, ActiveTheme, TitleBar, WindowExt};
use gpui_kit::*;
use wowrealmpulse_core::discovery::{self, Client};
use wowrealmpulse_core::state::now_unix;
use wowrealmpulse_core::stats::{self, Stats};

use crate::menu::{About, CheckUpdates, OpenSettings};
use crate::screens;
use crate::updates;

pub const SITE: &str = "https://foragerstats.com";
/// The site applies this zone to the aggregates before sending them, because a
/// chart of "hours" only means something in a fixed zone.
pub const TZ: &str = "Europe/Moscow";

#[derive(Default)]
pub struct StatsState {
    pub data: Option<Stats>,
    pub error: Option<String>,
    pub loading: bool,
    pub fetched_at: u64,
}

pub struct RootView {
    pub active: usize,
    pub stats: StatsState,
    pub clients: Vec<Client>,
    pub scanning: bool,
    pub site: String,
    /// Charts draw themselves in with an appear animation. A headless snapshot
    /// captures the first frame, where that animation masks the series entirely,
    /// so the preview turns it off instead of faking a hundred frames.
    pub no_motion: bool,
}

impl RootView {
    /// A view over a fixed snapshot, with no network and no filesystem.
    ///
    /// Used by the headless screenshot test: the window must render the real
    /// layout, but a test may not depend on the site being up.
    pub fn preview(stats: Stats, clients: Vec<Client>) -> Self {
        Self {
            active: 0,
            stats: StatsState {
                data: Some(stats),
                error: None,
                loading: false,
                fetched_at: now_unix(),
            },
            clients,
            scanning: false,
            site: SITE.to_string(),
            no_motion: true,
        }
    }

    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            active: 0,
            stats: StatsState::default(),
            clients: Vec::new(),
            scanning: false,
            site: SITE.to_string(),
            no_motion: false,
        };
        this.refresh_stats(cx);
        this.rescan(cx);
        this
    }

    /// Fetch `/api/stats`. `stats::fetch` is blocking `ureq`, so it runs on the
    /// background executor and only the state swap happens on the UI thread.
    pub fn refresh_stats(&mut self, cx: &mut Context<Self>) {
        if self.stats.loading {
            return;
        }
        self.stats.loading = true;
        cx.notify();

        let site = self.site.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { stats::fetch(&site, TZ) })
                .await;

            this.update(cx, |state, cx| {
                state.stats.loading = false;
                state.stats.fetched_at = now_unix();
                match result {
                    Ok(data) => {
                        state.stats.data = Some(data);
                        state.stats.error = None;
                    }
                    Err(err) => state.stats.error = Some(err.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Walk the known client roots. Also blocking filesystem work.
    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let clients = cx.background_spawn(async { discovery::discover() }).await;
            this.update(cx, |state, cx| {
                state.clients = clients;
                state.scanning = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.active = index;
        cx.notify();
    }

    /// Menu item «Настройки…» (Cmd+, on macOS, Ctrl+, elsewhere).
    fn open_settings(&mut self, _: &OpenSettings, _window: &mut Window, cx: &mut Context<Self>) {
        self.active = 2;
        cx.notify();
    }

    /// Menu item «О программе»: version and what this window actually is.
    fn about(&mut self, _: &About, window: &mut Window, cx: &mut Context<Self>) {
        let version = updates::current().to_string();

        window.open_dialog(cx, move |dialog, _window, cx| {
            dialog.title("О программе").child(
                v_flex()
                    .gap_2()
                    .child(div().text_xl().child("RealmPulse"))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("Версия {version}")),
                    )
                    .child(div().text_sm().child("Окно на GPUI Kit 0.12 · Rust, без webview"))
                    .child(div().text_sm().child("Читает SavedVariables и выгружает их на foragerstats.com"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("github.com/wlf10/wow-sync"),
                    ),
            )
        });
    }

    /// Menu item «Проверить обновления…».
    ///
    /// The check is a network call, so it runs on the background executor and
    /// reports through a notification instead of blocking the window.
    fn check_updates(&mut self, _: &CheckUpdates, window: &mut Window, cx: &mut Context<Self>) {
        window.push_notification(Notification::info("Проверяю обновления…"), cx);

        cx.spawn_in(window, async move |_this, cx| {
            let result = cx.background_spawn(async { updates::check() }).await;

            cx.update(|window, cx| {
                let note = match result {
                    Ok(updates::Status::NoReleases) => Notification::info(
                        "Опубликованных релизов GPUI-сборки пока нет".to_string(),
                    ),
                    Ok(updates::Status::UpToDate(latest)) => Notification::success(format!(
                        "Установлена последняя версия {latest}"
                    )),
                    Ok(updates::Status::Outdated { latest, .. }) => Notification::warning(
                        format!("Опубликована версия {latest} — обновите приложение"),
                    ),
                    Err(err) => {
                        Notification::warning(format!("Не удалось проверить обновления: {err}"))
                    }
                };
                window.push_notification(note.title("Обновления"), cx);
            })
            .ok();
        })
        .detach();
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.active {
            0 => screens::stats::render(self, cx),
            1 => screens::sync::render(self, cx),
            _ => screens::settings::render(self, cx),
        };

        v_flex()
            .size_full()
            .key_context("RealmPulse")
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::about))
            .on_action(cx.listener(Self::check_updates))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                TitleBar::new()
                    .child(
                        TabBar::new("rp-tabs")
                            .segmented()
                            .selected_index(self.active)
                            .on_click(cx.listener(|this, index: &usize, _window, cx| {
                                this.set_tab(*index, cx);
                            }))
                            .child(Tab::new().label("Статистика"))
                            .child(Tab::new().label("Синхронизация"))
                            .child(Tab::new().label("Настройки")),
                    )
                    .child(
                        div()
                            .mr_4()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("foragerstats.com"),
                    ),
            )
            .child(div().flex_1().overflow_y_scrollbar().child(body))
    }
}
