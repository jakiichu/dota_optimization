use crate::Workspace;
use gpui::{prelude::*, *};

const MUTED: u32 = 0x999999;
const TEXT: u32 = 0xeeeeee;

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

    fn metadata(self) -> (&'static str, &'static str) {
        match self {
            Self::Audit => ("Обзор системы", "overview"),
            Self::Capture => ("Запись и разбор", "capture"),
            Self::Config => ("Настройки Dota", "settings"),
            Self::Compare => ("Сравнение", "compare"),
            Self::Sensors => ("Мониторинг", "activity"),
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

impl Workspace {
    pub fn sidebar(&self, cx: &Context<Self>) -> impl IntoElement {
        let machine = self.machine.read(cx);
        div()
            .id("sidebar")
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .flex_none()
            .w(px(252.))
            .h_full()
            .px(px(18.))
            .pt_8()
            .pb_5()
            .gap_1()
            .bg(rgb(0x121212))
            .children(Section::ALL.map(|section| self.nav_item(section, cx)))
            .child(div().flex_grow())
            .when(machine.is_pending(), |sidebar| {
                sidebar.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .px_3()
                        .py_4()
                        .child(caption("ВАШ КОМПЬЮТЕР"))
                        .child(crate::skeleton(0.7, 20.)),
                )
            })
            .when_some(machine.data(), |sidebar, machine| {
                sidebar.child(self.machine_panel(machine, cx))
            })
            .child(
                div()
                    .px_3()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
            )
    }

    fn machine_panel(&self, machine: &domain::Machine, cx: &Context<Self>) -> impl IntoElement {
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
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .text_color(rgb(0xcccccc))
                    .hover(|s| s.text_color(white()))
                    .child(if self.expanded { "▾" } else { "▸" })
                    .child(div().min_w_0().truncate().child(machine.name.clone()))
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
        let (label, icon) = section.metadata();
        let active = section == self.active;
        div()
            .id(icon)
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_3()
            .rounded_md()
            .cursor_pointer()
            .text_color(rgb(TEXT))
            .when(active, |s| s.bg(rgb(0xf5f5f5)).text_color(black()))
            .when(!active, |s| {
                s.hover(|s| s.bg(rgb(0x222222)).text_color(white()))
            })
            .child(svg().path(icon).size_5().flex_none())
            .text_sm()
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .child(label)
            .on_click(cx.listener(move |view, _, _, cx| {
                if view.active != section {
                    view.select(section, cx);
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
            let (_, icon) = section.metadata();
            assert!(ids.insert(icon), "duplicate navigation id: {icon}");
            assert!(Icons.load(icon).unwrap().is_some(), "missing icon: {icon}");
        }
        assert!(Section::ALL.contains(&Section::default()));
    }
}
