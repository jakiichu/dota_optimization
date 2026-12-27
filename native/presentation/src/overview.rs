use crate::{Section, Workspace, capture::heading, monitor::Monitor, skeleton};
use domain::Sample;
use gpui::{prelude::*, *};

pub(super) fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap_3()
        .rounded_lg()
        .p_5()
        .bg(rgb(0x151515))
}

pub(super) fn muted(text: impl Into<SharedString>) -> Div {
    div().text_sm().text_color(rgb(0xaaaaaa)).child(text.into())
}

const WINDOW: usize = 30;

fn metric(
    monitor: &Monitor,
    title: &'static str,
    read: fn(&Sample) -> Option<f64>,
    detail: Option<String>,
    compact: bool,
) -> Div {
    let get = |sample: &Sample| {
        read(sample)
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0., 100.))
    };
    let current = monitor.latest().and_then(get);
    let values: Vec<_> = monitor.recent(WINDOW).map(get).collect();
    let chart = crate::charts::load(&values, WINDOW, 48.);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_2()
        .child(muted(title))
        .child(
            div()
                .text_size(px(if compact { 24. } else { 34. }))
                .font_weight(FontWeight::MEDIUM)
                .child(current.map_or_else(|| "—".into(), |v| format!("{v:.0} %"))),
        )
        .child(chart)
        .child(
            div()
                .text_xs()
                .h(px(20.))
                .truncate()
                .text_color(rgb(0xaaaaaa))
                .child(detail.unwrap_or_default()),
        )
}

fn detail(label: &'static str, value: String, compact: bool) -> Div {
    div()
        .flex()
        .gap_2()
        .when(compact, |d| d.flex_col().gap_1())
        .border_t_1()
        .border_color(rgb(0x292929))
        .pt_3()
        .child(muted(label).flex_none().w(px(104.)))
        .child(
            div()
                .min_w_0()
                .when(!compact, |d| d.flex_1())
                .text_sm()
                .child(value),
        )
}

fn setting(label: &'static str, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_2()
        .items_center()
        .justify_between()
        .child(muted(label))
        .child(div().text_sm().child(value.into()))
}

impl Workspace {
    fn launch_dota(&mut self, cx: &mut Context<Self>) {
        if self.launching || self.capture.read(cx).benchmark_active() {
            return;
        }
        self.read_summary(cx);
        self.launching = true;
        self.launch_status.clear();
        cx.notify();
        let store = self.steam_store;
        let job = cx.background_executor().spawn(async move {
            let accounts = (store.scan)()?;
            let account = accounts
                .iter()
                .find(|a| a.profile.recent)
                .or_else(|| accounts.first())
                .ok_or_else(|| std::io::Error::other("Войдите в Steam и повторите запуск."))?;
            (store.play)(account, None, false)
        });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            let _ = view.update(cx, |v, cx| {
                v.launching = false;
                v.launch_status = result.unwrap_or_else(|e| e.to_string());
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn read_summary(&mut self, cx: &mut Context<Self>) {
        let (load, video) = self.config_source;
        let job = cx
            .background_executor()
            .spawn(async move { crate::optimization::Summary::read(load, video) });
        self.summary_task = Some(cx.spawn(async move |view, cx| {
            let summary = job.await;
            let _ = view.update(cx, |v, cx| {
                v.summary = Some(summary);
                cx.notify();
            });
        }));
    }

    fn shortcut(
        section: Section,
        text: &'static str,
        primary: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(("overview-link", section as usize))
            .rounded_md()
            .px_3()
            .py_2()
            .bg(rgb(0x242424))
            .when(!primary, |d| d.hover(|s| s.bg(rgb(0x333333))))
            .when(primary, |d| {
                d.bg(white())
                    .text_color(black())
                    .hover(|s| s.bg(rgb(0xe4e4e4)))
            })
            .cursor_pointer()
            .text_sm()
            .flex()
            .items_center()
            .gap_2()
            .child(text)
            .child(svg().path("right").size_4().text_color(rgb(0xcccccc)))
            .on_click(cx.listener(move |view, _, _, cx| view.select(section, cx)))
    }

    pub(super) fn overview(&self, compact: bool, cx: &Context<Self>) -> Div {
        let monitor = self.monitor.read(cx);
        let sample = monitor.latest();
        let ram = sample.and_then(|s| s.ram).filter(|(_, t)| *t > 0.);
        let temperature =
            |v: Option<f64>| v.filter(|n| n.is_finite()).map(|n| format!("{n:.0} °C"));
        let header = |icon, title| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(heading(icon, title))
        };
        let load = card()
            .p_6()
            .gap_4()
            .child(
                header("activity", "Текущая нагрузка").child(
                    crate::config::button(
                        "monitor-toggle".into(),
                        if self.detailed {
                            "Свернуть"
                        } else {
                            "Мониторинг"
                        }
                        .into(),
                        false,
                        true,
                    )
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.detailed = !v.detailed;
                        cx.notify();
                    })),
                ),
            )
            .when(sample.is_none(), |p| p.child(skeleton(1., 140.)))
            .when_some(sample, |panel, s| {
                panel.child(
                    div()
                        .flex()
                        .gap_5()
                        .when(compact, |d| d.gap_2())
                        .child(metric(
                            monitor,
                            "CPU",
                            |s| s.cpu,
                            temperature(s.cpu_temp),
                            compact,
                        ))
                        .child(metric(
                            monitor,
                            "GPU",
                            |s| s.gpu,
                            temperature(s.gpu_temp),
                            compact,
                        ))
                        .child(metric(
                            monitor,
                            "ОЗУ",
                            |s| s.ram.filter(|(_, t)| *t > 0.).map(|(u, t)| u / t * 100.),
                            ram.map(|(u, t)| format!("{u:.1} из {t:.1} ГиБ")),
                            compact,
                        )),
                )
            })
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x999999))
                    .child("Последние 30 с  ·  на графиках среднее за 3 с"),
            );
        let machine = self.machine.read(cx);
        let hardware = card()
            .child(
                header("overview", "Компьютер")
                    .when_some(machine.data(), |h, m| h.child(muted(m.name.clone()))),
            )
            .when(machine.is_pending(), |p| p.child(skeleton(0.7, 24.)))
            .when(!machine.is_pending() && machine.data().is_none(), |p| {
                p.child(muted("Не удалось прочитать характеристики компьютера."))
            })
            .when_some(machine.data(), |p, m| {
                p.children(
                    m.details
                        .iter()
                        .map(|(key, value)| detail(key, value.clone(), compact)),
                )
            })
            .when_some(ram, |p, (_, total)| {
                p.child(detail("Память", format!("{total:.1} ГиБ"), compact))
            });
        let secondary = || card().when(!compact, |d| d.flex_1().min_w_0());
        let changes = self.editor.read(cx).draft_count();
        let capture = self.capture.read(cx);
        let last = capture.reports.entries.iter().rev().find_map(|entry| {
            if let domain::Recording::Report { source, frames } = &entry.recording
                && (source.starts_with("Dota 2 · Тест v3 · ")
                    || source.starts_with("Dota 2 · Тест v2 · ")
                    || source.starts_with("Dota 2 · Бой 5×5 · ")
                    || source.starts_with("5×5 · "))
            {
                Some(format!("{:.1} FPS", frames.fps))
            } else {
                None
            }
        });
        let game = secondary()
            .child(header("settings", "Оптимизация Dota 2").when_some(
                self.summary.as_ref().and_then(|s| s.mode),
                |h, mode| {
                    let on = mode != domain::settings::Optimization::Off;
                    h.child(
                        div()
                            .rounded_md()
                            .px_2()
                            .py_1()
                            .text_xs()
                            .bg(rgb(if on { 0x18332c } else { 0x292929 }))
                            .text_color(rgb(if on { 0x88d9bd } else { 0xcccccc }))
                            .child(mode.label()),
                    )
                },
            ))
            .when(self.summary.is_none(), |d| d.child(skeleton(0.7, 18.)))
            .when_some(self.summary.as_ref(), |d, s| {
                d.when_some(s.error.clone(), |d, error| {
                    d.child(muted(error).text_color(rgb(0xeec47c)))
                })
                .when_some(s.profile.clone(), |d, name| {
                    d.child(muted(format!("Графика · {name}")).text_xs().truncate())
                })
                .child(setting("Пресет", s.graphics))
                .child(setting("Лимит FPS", s.fps.clone()))
                .child(setting("3D-сцены", s.models))
            })
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(0x303030))
                    .pt_2()
                    .child(setting(
                        "Последний тест Dota 2",
                        last.unwrap_or_else(|| "Нет замеров".into()),
                    )),
            )
            .when(changes > 0, |p| {
                p.child(muted(format!("Не сохранено · {changes}")).text_color(rgb(0xeec47c)))
            })
            .child(div().flex_grow())
            .when(!self.launch_status.is_empty(), |d| {
                d.child(muted(self.launch_status.clone()))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .when(self.launching, |row| row.child(crate::controls::spinner()))
                    .child(
                        crate::config::button(
                            "home-play".into(),
                            if self.launching {
                                "Запускаем…"
                            } else {
                                "Запустить Dota 2"
                            }
                            .into(),
                            true,
                            !self.launching && !capture.benchmark_active(),
                        )
                        .on_click(cx.listener(|v, _, _, cx| v.launch_dota(cx))),
                    )
                    .child(Self::shortcut(Section::Config, "Настроить", false, cx)),
            );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_4()
                    .when(compact, |d| d.flex_col())
                    .child(game)
                    .child(hardware.when(!compact, |d| d.flex_1().min_w_0())),
            )
            .child(load)
            .when(self.detailed, |d| d.child(self.monitor.clone()))
    }
}
