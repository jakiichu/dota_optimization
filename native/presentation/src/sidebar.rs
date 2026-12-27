use crate::Workspace;
use gpui_component::{
    Collapsible,
    sidebar::{Sidebar, SidebarToggleButton},
};

#[derive(IntoElement)]
struct Navigation {
    items: Vec<Stateful<Div>>,
    compact: bool,
}
impl Collapsible for Navigation {
    fn collapsed(mut self, collapsed: bool) -> Self {
        self.compact = collapsed;
        self
    }
    fn is_collapsed(&self) -> bool {
        self.compact
    }
}
impl RenderOnce for Navigation {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().flex().flex_col().gap_2().children(self.items)
    }
}

use crate::controls::tip;
use gpui::{prelude::*, *};

const MUTED: u32 = 0x999999;
const TEXT: u32 = 0xc4c4c4;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Audit,
    Capture,
    Config,
    Compare,
    Preferences,
}

impl Section {
    const ALL: [Self; 4] = [Self::Audit, Self::Config, Self::Capture, Self::Compare];

    fn metadata(self) -> (&'static str, &'static str) {
        match self {
            Self::Audit => ("Главная", "overview"),
            Self::Capture => ("Тестирование", "capture"),
            Self::Config => ("Настройки Dota", "settings"),
            Self::Compare => ("История", "history"),
            Self::Preferences => ("Настройки приложения", "gear"),
        }
    }

    pub fn label(self) -> &'static str {
        self.metadata().0
    }
}

use std::time::Instant;

pub(super) struct Motion {
    start: Instant,
    from: f32,
    to: f32,
    pub(super) initial_width: f32,
}

impl Motion {
    pub(super) fn start(previous: Option<&Self>, compact: bool) -> Self {
        let start = Instant::now();
        let to = if compact { 0. } else { 1. };
        let from = previous.map_or(1. - to, |m| m.at(start));
        let initial_width = previous.map_or(if compact { 252. } else { 48. }, |m| m.initial_width);
        Self {
            start,
            from,
            to,
            initial_width,
        }
    }
    fn at(&self, now: Instant) -> f32 {
        let duration = 0.25 * (self.to - self.from).abs().max(0.25);
        let t = (now.duration_since(self.start).as_secs_f32() / duration).min(1.);
        if t >= 1. {
            return self.to;
        }
        self.from + (self.to - self.from) * t * t * (3. - 2. * t)
    }
}

impl Workspace {
    pub fn sidebar(&mut self, window: &mut Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let target = self.preferences.compact;
        let progress = if let Some(motion) = &self.sidebar_motion {
            let value = motion.at(Instant::now());
            if value == motion.to {
                self.sidebar_motion = None;
            } else {
                window.request_animation_frame();
            }
            value
        } else if target {
            0.
        } else {
            1.
        };
        let width = 48. + 204. * progress;
        let compact = width < 110.;
        let fade = ((width - 110.) / 110.).clamp(0., 1.);
        let countdown = self.capture.read(cx).countdown();
        let toggle = div()
            .id("toggle-sidebar")
            .flex()
            .items_center()
            .justify_center()
            .size_8()
            .tooltip(tip(if target {
                "Развернуть меню"
            } else {
                "Свернуть меню"
            }))
            .child(
                SidebarToggleButton::left()
                    .collapsed(target)
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.change_preferences(|p| p.compact = !p.compact, cx);
                    })),
            );
        let brand = div()
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .pt_2()
            .h(px(44.))
            .when(compact, |d| d.justify_center())
            .when(!compact, |d| {
                d.pl_2()
                    .child(
                        div()
                            .opacity(fade)
                            .size_9()
                            .flex_none()
                            .rounded_lg()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(0xf4f4f4))
                            .child(svg().path("brand").size_6().text_color(black())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .opacity(fade)
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Кадроскоп"),
                    )
            })
            .child(toggle);
        let footer = div()
            .flex()
            .flex_col()
            .w_full()
            .gap_2()
            .when_some(countdown, |bar, time| {
                bar.child(
                    div()
                        .id("sidebar-recording")
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_2()
                        .when(compact, |d| d.flex_col().text_size(px(10.)))
                        .when(!compact, |d| {
                            d.px_2()
                                .text_sm()
                                .when(width > 210., |d| d.child("Идёт запись"))
                        })
                        .py_3()
                        .rounded_lg()
                        .bg(rgb(0x291b1b))
                        .text_color(rgb(0xffa69a))
                        .child(div().size_2().rounded_full().bg(rgb(0xff8476)))
                        .when(!compact, |d| d.child(div().flex_grow()))
                        .child(time)
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(0x392222)))
                        .tooltip(tip("Перейти к записи"))
                        .on_click(cx.listener(|view, _, _, cx| view.select(Section::Capture, cx))),
                )
            })
            .when_some(self.tray.clone(), |bar, tx| {
                bar.child(
                    div()
                        .id("to-tray")
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(42.))
                        .px_3()
                        .gap_3()
                        .cursor_pointer()
                        .rounded_lg()
                        .text_sm()
                        .text_color(rgb(TEXT))
                        .hover(|d| d.bg(rgb(0x222222)))
                        .tooltip(tip("Свернуть в трей"))
                        .when(compact, |d| d.px_0().pl(px(6.)))
                        .child(svg().path("tray").size_5().text_color(rgb(TEXT)))
                        .when(!compact, |d| {
                            d.child(div().whitespace_nowrap().opacity(fade).child("В трей"))
                        })
                        .on_click(move |_, _, _| {
                            let _ = tx.try_send(crate::tray::Command::Hide);
                        }),
                )
            })
            .child(self.nav_item(Section::Preferences, compact, fade, cx))
            .when(!compact, |d| {
                d.child(
                    div()
                        .opacity(fade)
                        .overflow_hidden()
                        .h(px(32. * fade))
                        .mt(px(8. * fade))
                        .pt(px(12. * fade))
                        .px_2()
                        .border_t_1()
                        .border_color(rgb(0x292929))
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                )
            });
        Sidebar::left()
            .w(px(width))
            .collapsed(progress == 0.)
            .header(brand)
            .child(Navigation {
                compact,
                items: Section::ALL
                    .into_iter()
                    .map(|s| self.nav_item(s, compact, fade, cx))
                    .collect(),
            })
            .footer(footer)
    }

    fn nav_item(
        &self,
        section: Section,
        compact: bool,
        fade: f32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (label, icon) = section.metadata();
        let active = self.active == section;
        div()
            .id(icon)
            .flex()
            .items_center()
            .h(px(36.))
            .flex_none()
            .rounded_md()
            .overflow_hidden()
            .cursor_pointer()
            .gap_2()
            .text_sm()
            .text_color(rgb(TEXT))
            .when(active, |d| {
                d.bg(rgb(0xf5f5f5))
                    .text_color(rgb(0x101010))
                    .font_weight(FontWeight::MEDIUM)
            })
            .when(!active, |d| {
                d.hover(|h| h.bg(rgb(0x303030)).text_color(white()))
            })
            .when(compact, |d| d.tooltip(tip(label)))
            .pl_2()
            .child(svg().path(icon).size_4().flex_none().text_color(if active {
                black()
            } else {
                rgb(0xe4e4e4).into()
            }))
            .when(!compact, |d| {
                d.child(div().opacity(fade).whitespace_nowrap().child(
                    if section == Section::Preferences {
                        "Приложение"
                    } else {
                        label
                    },
                ))
            })
            .on_click(cx.listener(move |v, _, _, cx| {
                if v.active != section || v.history_page != crate::compare::HistoryPage::List {
                    v.select(section, cx)
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::{Motion, Section};
    #[test]
    fn sidebar_motion_reverses_without_jumping() {
        use std::time::Duration;
        let mut motion = Motion::start(None, true);
        assert_eq!(motion.at(motion.start), 1.);
        assert_eq!(motion.at(motion.start + Duration::from_millis(260)), 0.);
        motion.start -= Duration::from_millis(90);
        let reverse = Motion::start(Some(&motion), false);
        assert_eq!(reverse.at(reverse.start), motion.at(reverse.start));
        assert_eq!(reverse.at(reverse.start + Duration::from_millis(260)), 1.);
    }
    use crate::icons::Icons;
    use gpui::AssetSource;
    use std::collections::HashSet;

    #[test]
    fn previous_start_pages_still_open_a_visible_section() {
        use domain::StartPage::*;
        for (page, section) in [
            (Overview, Section::Audit),
            (Monitor, Section::Audit),
            (Compare, Section::Compare),
            (Config, Section::Config),
            (Capture, Section::Capture),
        ] {
            assert!(Section::from(page) == section);
            assert!(Section::ALL.contains(&section));
        }
    }

    #[test]
    fn navigation_has_unique_ids_and_embedded_icons() {
        let mut ids = HashSet::new();
        for section in Section::ALL {
            let (_, icon) = section.metadata();
            assert!(ids.insert(icon), "duplicate navigation id: {icon}");
            assert!(Icons.load(icon).unwrap().is_some(), "missing icon: {icon}");
        }
        for icon in [
            "brand",
            "icons/panel-left-open.svg",
            "icons/panel-left-close.svg",
            "gear",
            "tray",
        ] {
            assert!(Icons.load(icon).unwrap().is_some());
        }
        assert!(Section::ALL.contains(&Section::default()));
    }
}
