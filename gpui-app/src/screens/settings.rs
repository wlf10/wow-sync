//! Settings tab.
//!
//! `M1` shows the values the window runs with. Editing (site address, upload
//! key, autostart, game folder) lands in `M4`, together with the settings file
//! that already exists on the Tauri side.

use gpui_kit::component::{h_flex, v_flex, ActiveTheme};
use gpui_kit::*;

use crate::app::{RootView, SITE, TZ};

pub fn render(_app: &RootView, cx: &mut Context<RootView>) -> AnyElement {
    v_flex()
        .p_4()
        .gap_3()
        .w_full()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().child("Настройки"))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Пока только чтение — редактирование переносится в M4"),
                ),
        )
        .child(
            v_flex()
                .p_3()
                .gap_2()
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().tab_bar)
                .child(row("Сайт", SITE, cx))
                .child(row("Часовой пояс графиков", TZ, cx))
                .child(row(
                    "Ключ выгрузки боёв",
                    "хранится в настройках приложения, здесь не показывается",
                    cx,
                )),
        )
        .into_any_element()
}

fn row(label: &str, value: &str, cx: &Context<RootView>) -> impl IntoElement {
    h_flex()
        .gap_3()
        .items_center()
        .child(
            div()
                .w(px(220.))
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label.to_string()),
        )
        .child(div().flex_1().text_sm().child(value.to_string()))
}
