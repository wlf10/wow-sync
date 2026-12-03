//! Sync tab — discovered WoW clients and the upload history.
//!
//! `M1` shows what the core already answers: which clients exist and how fresh
//! their SavedVariables are. The upload button and the history table land in
//! `M2` on top of `core::upload::Uploader` and `core::state::Store`.

use gpui_kit::component::button::Button;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme};
use gpui_kit::*;
use wowrealmpulse_core::discovery::Client;

use crate::app::RootView;
use crate::fmt;

pub fn render(app: &RootView, cx: &mut Context<RootView>) -> AnyElement {
    let mut list = v_flex().gap_2();

    if app.clients.is_empty() {
        list = list.child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(if app.scanning {
                    "Ищу клиенты World of Warcraft…".to_string()
                } else {
                    "Клиенты не найдены. Укажите папку игры в настройках.".to_string()
                }),
        );
    }

    for (index, client) in app.clients.iter().enumerate() {
        list = list.child(client_row(index, client, cx));
    }

    v_flex()
        .p_4()
        .gap_3()
        .w_full()
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    v_flex()
                        .gap_1()
                        .child(div().text_xl().child("Синхронизация"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "Найдено клиентов: {}{}",
                                    app.clients.len(),
                                    if app.scanning { " · сканирую…" } else { "" }
                                )),
                        ),
                )
                .child(
                    Button::new("rescan")
                        .label("Найти клиентов")
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.rescan(cx))),
                ),
        )
        .child(site_card(app, cx))
        .child(
            v_flex()
                .p_3()
                .gap_2()
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().tab_bar)
                .child(div().text_sm().child("Клиенты игры"))
                .child(list),
        )
        .child(
            v_flex()
                .p_3()
                .gap_2()
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().tab_bar)
                .child(div().text_sm().child("Выгрузка"))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Кнопка выгрузки и история переносятся в следующем шаге."),
                ),
        )
        .into_any_element()
}

/// Site address and when its statistics were last fetched.
///
/// The refresh action lives here rather than on the stats tab: the tab shows
/// data, this one owns synchronization with the site.
fn site_card(app: &RootView, cx: &mut Context<RootView>) -> impl IntoElement {
    let fresh = fmt::ago(app.stats.fetched_at);
    let loading = if app.stats.loading { " · обновляю…" } else { "" };

    v_flex()
        .p_3()
        .gap_2()
        .rounded(px(8.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().tab_bar)
        .child(div().text_sm().child("Сайт статистики"))
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    v_flex()
                        .gap_1()
                        .child(div().text_sm().child(app.site.clone()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Данные обновлены {fresh}{loading}")),
                        ),
                )
                .child(
                    Button::new("stats-refresh-sync").label("Обновить").on_click(
                        cx.listener(|this, _: &ClickEvent, _window, cx| this.refresh_stats(cx)),
                    ),
                ),
        )
}

fn client_row(index: usize, client: &Client, cx: &Context<RootView>) -> impl IntoElement {
    let newest = client.newest();
    let details = match newest {
        Some(file) => format!(
            "{} · {} · {}",
            file.path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| file.kind.clone()),
            fmt::bytes(file.size),
            fmt::ago(file.modified),
        ),
        None => "SavedVariables не найдены".to_string(),
    };

    let title = format!("{} · {}", client.flavor, client.account);

    v_flex()
        .id(("client", index))
        .gap_1()
        .p_2()
        .rounded(px(6.))
        .bg(cx.theme().background)
        .child(div().text_sm().child(title))
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(details),
        )
}
