use crate::Workspace;
use gpui::{prelude::*, *};

const MUTED: u32 = 0xa0b0b5;
const ACCENT: u32 = 0xb0e8d0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Audit,
    Capture,
    Config,
    Compare,
    Sensors,
}

impl Section {
    const ALL: [Self; 5] = [
        Self::Audit,
        Self::Capture,
        Self::Config,
        Self::Compare,
        Self::Sensors,
    ];

    fn metadata(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Audit => ("Обзор системы", "Что стоит проверить", "overview"),
            Self::Config => ("Настройки Dota", "Конфиг и управление", "settings"),
            Self::Sensors => ("Мониторинг", "Нагрузка в реальном времени", "activity"),
            Self::Capture => ("Запись и разбор", "Найдите причину рывков", "capture"),
            Self::Compare => ("Сравнение", "Помогли ли изменения", "compare"),
        }
    }

    pub fn label(self) -> &'static str {
        self.metadata().0
    }
}

fn caption(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(10.))
        .text_color(rgb(MUTED))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn brand() -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_2()
        .py_3()
        .mb_4()
        .text_size(px(22.))
        .font_weight(FontWeight::BOLD)
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size_9()
                .rounded_lg()
                .border_1()
                .border_color(rgb(0x5a8170))
                .child(svg().path("activity").size_5().text_color(rgb(ACCENT))),
        )
        .child("кадроскоп")
}

impl Workspace {
    pub fn sidebar(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("sidebar")
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .flex_none()
            .w(px(252.))
            .h_full()
            .px(px(18.))
            .py_5()
            .gap_2()
            .bg(rgb(0x141c20))
            .border_r_1()
            .border_color(rgb(0x2c393e))
            .child(brand())
            .child(div().px_3().child(caption("РАБОЧЕЕ ПРОСТРАНСТВО")))
            .children(Section::ALL.map(|section| self.nav_item(section, cx)))
            .child(div().flex_grow())
            .when_some(self.machine.as_ref(), |sidebar, machine| {
                sidebar.child(self.machine_panel(machine, cx))
            })
            .child(
                div()
                    .px_3()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(concat!("кадроскоп ", env!("CARGO_PKG_VERSION"))),
            )
    }

    fn machine_panel(
        &self,
        machine: &crate::machine::Machine,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_4()
            .text_sm()
            .child(caption("ВАШ КОМПЬЮТЕР"))
            .child(
                div()
                    .id("machine")
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(ACCENT)))
                    .child(if self.expanded { "▾ " } else { "▸ " })
                    .child(machine.name.clone())
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.expanded = !view.expanded;
                        cx.notify();
                    })),
            )
            .when(self.expanded, |panel| {
                panel.children(
                    machine
                        .details
                        .iter()
                        .map(|value| div().text_xs().text_color(rgb(MUTED)).child(value.clone())),
                )
            })
    }

    fn nav_item(&self, section: Section, cx: &Context<Self>) -> impl IntoElement {
        let (label, hint, icon) = section.metadata();
        let active = section == self.active;
        div()
            .id(icon)
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .px_2()
            .py_3()
            .rounded_md()
            .cursor_pointer()
            .border_l(px(3.))
            .border_color(transparent_black())
            .text_color(rgb(MUTED))
            .when(active, |s| {
                s.bg(rgb(0x1e292b))
                    .border_color(rgb(ACCENT))
                    .text_color(rgb(ACCENT))
            })
            .when(!active, |s| {
                s.hover(|s| s.bg(rgb(0x202b30)).text_color(rgb(0xecf2f2)))
            })
            .child(svg().path(icon).size_5().flex_none())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(if active { 0xb1c5bf } else { MUTED }))
                            .child(hint),
                    ),
            )
            .on_click(cx.listener(move |view, _, _, cx| {
                if view.active != section {
                    view.active = section;
                    cx.notify();
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::Section;
    use crate::icons::Icons;
    use gpui::AssetSource;
    use std::collections::HashSet;

    #[test]
    fn navigation_has_unique_ids_and_embedded_icons() {
        let mut ids = HashSet::new();
        for section in Section::ALL {
            let (_, _, icon) = section.metadata();
            assert!(ids.insert(icon), "duplicate navigation id: {icon}");
            assert!(Icons.load(icon).unwrap().is_some(), "missing icon: {icon}");
        }
        assert!(Section::ALL.contains(&Section::default()));
    }
}
