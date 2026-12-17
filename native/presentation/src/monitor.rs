use application::{HISTORY, History, INTERVAL, Sensors};

use crate::skeleton;
use domain::Sample;
use gpui::{prelude::*, *};
const MUTED: u32 = 0xaaaaaa;

pub struct Monitor {
    history: History,
    _poll: Task<()>,
}

impl Monitor {
    pub fn new(mut sensors: Sensors, cx: &mut Context<Self>) -> Self {
        let executor = cx.background_executor().clone();
        let poll = cx.spawn(async move |view, cx| {
            loop {
                let delay = executor.timer(INTERVAL);
                let (next, sample) = executor
                    .spawn(async move {
                        let sample = sensors();
                        (sensors, sample)
                    })
                    .await;
                sensors = next;
                if view
                    .update(cx, |monitor: &mut Self, cx| {
                        monitor.history.record(sample);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                delay.await;
            }
        });
        Self {
            history: History::default(),
            _poll: poll,
        }
    }

    fn panel(
        &self,
        title: &'static str,
        load: fn(&Sample) -> Option<f64>,
        details: String,
    ) -> impl IntoElement {
        let current = self.history.samples().back().and_then(load);
        let values = self.history.samples().iter().map(load);
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_3()
            .rounded_lg()
            .bg(rgb(0x151515))
            .p_5()
            .child(row(title, format_metric(current, "%")))
            .when(values.clone().any(|v| v.is_some()), |panel| {
                panel.child(
                    div().flex().items_end().h(px(90.)).w_full().children(
                        std::iter::repeat_n(None, HISTORY - self.history.samples().len())
                            .chain(values)
                            .map(|value| {
                                div()
                                    .flex_1()
                                    .h_full()
                                    .flex()
                                    .items_end()
                                    .pr(px(1.))
                                    .when_some(value, |bar, v| {
                                        bar.child(
                                            div()
                                                .w_full()
                                                .min_h(px(1.))
                                                .h(relative((v / 100.).clamp(0., 1.) as f32))
                                                .bg(rgb(0xdadada)),
                                        )
                                    })
                            }),
                    ),
                )
            })
            .child(note(details))
    }
}

fn loading_panel(title: &'static str, chart: bool) -> impl IntoElement {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_3()
        .rounded_lg()
        .bg(rgb(0x151515))
        .p_5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .h_7()
                .child(div().font_weight(FontWeight::MEDIUM).child(title))
                .child(skeleton(if chart { 0.1 } else { 0.25 }, 18.)),
        )
        .when(chart, |panel| {
            panel
                .child(skeleton(1., 90.))
                .child(div().h_5().flex().items_center().child(skeleton(0.55, 12.)))
        })
}

fn format_metric(value: Option<f64>, unit: &str) -> String {
    value.map_or_else(|| "—".into(), |v| format!("{v:.0} {unit}"))
}

fn row(title: &'static str, value: String) -> impl IntoElement {
    div()
        .flex()
        .justify_between()
        .items_center()
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
        .child(div().text_xl().child(value))
}

fn note(text: impl Into<SharedString>) -> impl IntoElement {
    div().text_sm().text_color(rgb(MUTED)).child(text.into())
}

impl Render for Monitor {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let body = div().flex().flex_col().gap_4().child(note(
            "Загрузка за последние 2 минуты · обновление раз в секунду",
        ));
        let Some(s) = self.history.samples().back() else {
            return body
                .child(loading_panel("Процессор", true))
                .child(loading_panel("Видеокарта", true))
                .child(loading_panel("Оперативная память", false));
        };
        if s.ram.is_none() && s.cpu.is_none() && s.gpu.is_none() && self.history.samples().len() > 1
        {
            return body.child(note("Не удалось получить показания системных датчиков."));
        }
        let ram = s.ram.map_or_else(
            || "—".into(),
            |(used, total)| format!("{used:.1} из {total:.1} ГиБ"),
        );
        let body = if self.history.samples().len() == 1 && s.cpu.is_none() {
            body.child(loading_panel("Процессор", true))
        } else {
            body.child(self.panel(
                "Процессор",
                |s| s.cpu,
                format!(
                    "Температура  {}     ·     Средняя частота  {}",
                    format_metric(s.cpu_temp, "°C"),
                    format_metric(s.cpu_mhz, "МГц")
                ),
            ))
        };
        body.child(self.panel(
            "Видеокарта",
            |s| s.gpu,
            if s.gpu.is_none() {
                "Драйвер не передаёт загрузку GPU".into()
            } else {
                format!(
                    "Температура  {}     ·     Частота  {}     ·     Видеопамять  {}",
                    format_metric(s.gpu_temp, "°C"),
                    format_metric(s.gpu_mhz, "МГц"),
                    format_metric(s.vram_mib, "МиБ")
                )
            },
        ))
        .child(
            div()
                .rounded_lg()
                .bg(rgb(0x151515))
                .p_5()
                .child(row("Оперативная память", ram)),
        )
    }
}
