//! Statistics tab — the same aggregates the site front page and the addon's
//! server window show. Data comes from `GET /api/stats`, which the site caches
//! for a minute, so refreshing by hand is cheap.

use gpui_kit::component::button::Button;
use gpui_kit::component::chart::{AreaChart, BarChart};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme};
use gpui_kit::*;
use wowrealmpulse_core::stats::{ClassFaction, Stats};

use crate::app::RootView;
use crate::fmt;

/// Class tokens come from the game client; the window speaks Russian.
const CLASS_RU: &[(&str, &str)] = &[
    ("WARRIOR", "Воин"),
    ("PALADIN", "Паладин"),
    ("HUNTER", "Охотник"),
    ("ROGUE", "Разбойник"),
    ("PRIEST", "Жрец"),
    ("DEATHKNIGHT", "Рыцарь смерти"),
    ("SHAMAN", "Шаман"),
    ("MAGE", "Маг"),
    ("WARLOCK", "Чернокнижник"),
    ("MONK", "Монах"),
    ("DRUID", "Друид"),
    ("DEMONHUNTER", "Охотник на демонов"),
    ("EVOKER", "Пробудитель"),
];

fn class_ru(token: &str) -> String {
    let upper = token.to_uppercase();
    CLASS_RU
        .iter()
        .find(|(key, _)| *key == upper)
        .map(|(_, value)| (*value).to_string())
        .unwrap_or_else(|| token.to_string())
}

fn faction_ru(token: &str) -> &str {
    match token {
        "Alliance" => "Альянс",
        "Horde" => "Орда",
        other => other,
    }
}

/// One chart datum: both chart types read a label and a number.
#[derive(Clone)]
struct Point {
    label: String,
    value: f64,
}

pub fn render(app: &RootView, cx: &mut Context<RootView>) -> AnyElement {
    let Some(stats) = app.stats.data.as_ref() else {
        let title = if app.stats.loading {
            "Загрузка статистики…"
        } else {
            "Статистика недоступна"
        };
        let mut panel = v_flex()
            .p_6()
            .gap_3()
            .child(div().text_lg().child(title.to_string()));

        if let Some(err) = app.stats.error.clone() {
            panel = panel.child(div().text_sm().text_color(cx.theme().red).child(err));
        }

        return panel.child(refresh_button(cx)).into_any_element();
    };

    v_flex()
        .p_4()
        .gap_3()
        .w_full()
        .child(header(app, cx))
        // Numbers first: the owner reads totals before the chart.
        .child(totals_row(stats, cx))
        .child(online_card(stats, app.no_motion, cx))
        .child(
            h_flex()
                .gap_3()
                .items_start()
                .child(levels_card(stats, app.no_motion, cx))
                .child(classes_card(stats, cx)),
        )
        .child(prime_card(stats, cx))
        .into_any_element()
}

fn refresh_button(cx: &mut Context<RootView>) -> impl IntoElement {
    Button::new("stats-refresh")
        .label("Обновить")
        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.refresh_stats(cx)))
}

fn header(app: &RootView, cx: &mut Context<RootView>) -> impl IntoElement {
    let fresh = fmt::ago(app.stats.fetched_at);
    let loading = if app.stats.loading { " · обновляется…" } else { "" };

    h_flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(
            v_flex()
                .gap_1()
                .child(div().text_xl().child("Статистика сервера"))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Данные сайта, обновлено {fresh}{loading}")),
                ),
        )
        .child(refresh_button(cx))
}

fn card(cx: &Context<RootView>, title: &str) -> Div {
    v_flex()
        .flex_1()
        .p_3()
        .gap_2()
        .rounded(px(8.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().tab_bar)
        .child(div().text_sm().child(title.to_string()))
}

fn online_card(stats: &Stats, no_motion: bool, cx: &Context<RootView>) -> impl IntoElement {
    let points: Vec<Point> = stats
        .online
        .iter()
        .map(|hour| Point {
            label: hour.name.clone(),
            value: hour.count as f64,
        })
        .collect();

    card(cx, "Онлайн по часам · 24 ч, уникальных игроков").child(
        div().h(px(190.)).w_full().child(
            AreaChart::new(points)
                .x(|point| point.label.clone())
                .y(|point| point.value)
                .stroke(cx.theme().blue)
                .tick_margin(4)
                .y_axis(true)
                .appear(!no_motion),
        ),
    )
}

fn levels_card(stats: &Stats, no_motion: bool, cx: &Context<RootView>) -> impl IntoElement {
    let points: Vec<Point> = stats
        .levels
        .iter()
        .filter(|level| level.count > 0)
        .map(|level| Point {
            label: level.name.clone(),
            value: level.count as f64,
        })
        .collect();

    card(cx, "Уровни").child(
        div().h(px(180.)).w_full().child(
            BarChart::new(points)
                .band(|point| point.label.clone())
                .value(|point| point.value)
                .band_tick_count(8)
                .value_axis(true)
                .appear(!no_motion),
        ),
    )
}

fn classes_card(stats: &Stats, cx: &Context<RootView>) -> impl IntoElement {
    let max_total = stats
        .class_faction
        .iter()
        .map(|row| row.total)
        .max()
        .unwrap_or(1) as f32;

    let mut panel = card(cx, "Классы");

    if stats.class_faction.is_empty() {
        // Older site builds answered without the split; the plain class list
        // still carries the totals, so fall back to it rather than an empty box.
        for class in &stats.classes {
            panel = panel.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(120.)).text_sm().child(class_ru(&class.name)))
                    .child(div().w(px(70.)).text_xs().child(fmt::num(class.count))),
            );
        }
        return panel;
    }

    for row in &stats.class_faction {
        panel = panel.child(class_row(row, max_total, cx));
    }
    panel
}

/// One class row: a single bar split by faction, scaled to the biggest class.
///
/// The leftover `rest` segment is what makes bars comparable across classes: the
/// track is always the widest class, so a small class draws a short bar instead
/// of a full-width one.
fn class_row(row: &ClassFaction, max_total: f32, cx: &Context<RootView>) -> impl IntoElement {
    let rest = (max_total - row.total as f32).max(0.0);

    h_flex()
        .gap_2()
        .items_center()
        .child(div().w(px(120.)).text_sm().child(class_ru(&row.class)))
        .child(
            div()
                .flex_1()
                .h(px(8.))
                .flex()
                .rounded(px(4.))
                .overflow_hidden()
                .bg(cx.theme().background)
                .child(
                    div()
                        .h_full()
                        .flex_grow(row.alliance as f32)
                        .bg(cx.theme().blue),
                )
                .child(
                    div()
                        .h_full()
                        .flex_grow(row.horde as f32)
                        .bg(cx.theme().red),
                )
                .child(div().h_full().flex_grow(rest)),
        )
        .child(
            div()
                .w(px(70.))
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(fmt::num(row.total)),
        )
}

fn totals_row(stats: &Stats, cx: &Context<RootView>) -> impl IntoElement {
    let factions_total: i64 = stats.factions.iter().map(|f| f.count).sum();
    let mut factions = v_flex().gap_1();

    for faction in &stats.factions {
        let color = if faction.name == "Horde" {
            cx.theme().red
        } else {
            cx.theme().blue
        };

        factions = factions.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(div().w(px(8.)).h(px(8.)).rounded(px(4.)).bg(color))
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .child(faction_ru(&faction.name).to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(fmt::num(faction.count)),
                ),
        );
    }

    h_flex()
        .gap_3()
        .items_stretch()
        .child(kpi("всего игроков", fmt::num(stats.total), cx))
        .child(kpi("встречено за сутки", fmt::num(stats.today), cx))
        .child(kpi("новых за сутки", fmt::num(stats.new_today), cx))
        .child(
            v_flex()
                .flex_1()
                .p_3()
                .gap_1()
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().tab_bar)
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Фракции · {}", fmt::num(factions_total))),
                )
                .child(factions),
        )
}

fn kpi(label: &str, value: String, cx: &Context<RootView>) -> impl IntoElement {
    v_flex()
        .flex_1()
        .p_3()
        .gap_1()
        .rounded(px(8.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().tab_bar)
        .child(div().text_2xl().child(value))
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(label.to_string()),
        )
}

fn prime_card(stats: &Stats, cx: &Context<RootView>) -> impl IntoElement {
    let max = stats
        .prime_heat
        .iter()
        .flat_map(|week| week.iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    let mut grid = v_flex().gap_1();

    for (day_index, week) in stats.prime_heat.iter().enumerate() {
        let mut row = h_flex().gap_1();
        for value in week {
            let share = (*value as f32 / max).clamp(0.0, 1.0);
            let cell = div().w(px(20.)).h(px(18.)).rounded(px(3.));
            row = row.child(if *value == 0 {
                cell.bg(cx.theme().background)
            } else {
                cell.bg(cx.theme().blue.opacity(0.15 + share * 0.85))
            });
        }
        let _ = day_index;
        grid = grid.child(row);
    }

    card(cx, "Прайм-тайм · 28 дней, по дням недели").child(grid)
}
