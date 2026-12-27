use application::{HISTORY, History, INTERVAL, Sensors};

use crate::{
    capture::heading,
    overview::{card, muted},
    skeleton,
};
use domain::Sample;
use gpui::{prelude::*, *};
pub(super) struct SampleReady;
impl EventEmitter<SampleReady> for Monitor {}

pub struct Monitor {
    history: History,
    pub(super) period: usize,
    _poll: Task<()>,
}

impl Monitor {
    pub fn new(mut sensors: Sensors, period: usize, cx: &mut Context<Self>) -> Self {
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
                        cx.emit(SampleReady);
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
            period,
            _poll: poll,
        }
    }

    pub(super) fn recent(&self, count: usize) -> impl Iterator<Item = &Sample> {
        let samples = self.history.samples();
        samples.iter().skip(samples.len().saturating_sub(count))
    }

    pub(super) fn latest(&self) -> Option<&Sample> {
        self.history.samples().back()
    }

    fn panel(
        &self,
        icon: &'static str,
        title: &'static str,
        read: fn(&Sample) -> Option<f64>,
        details: Div,
    ) -> Div {
        let values: Vec<_> = self
            .recent(self.period)
            .map(|s| read(s).filter(|v| v.is_finite()).map(|v| v.clamp(0., 100.)))
            .collect();
        let current = values.last().copied().flatten();
        let stats = summary(values.iter().flatten().copied());
        let waiting =
            values.is_empty() || (icon == "cpu" && values.len() == 1 && current.is_none());
        let panel = card().child(heading(icon, title));
        if waiting {
            return panel.child(skeleton(0.45, 36.)).child(skeleton(1., 84.));
        }
        let metrics = div()
            .flex()
            .flex_wrap()
            .gap_3()
            .items_end()
            .justify_between()
            .child(
                div()
                    .text_size(px(34.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(metric(current, "%")),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(stat("Среднее", metric(stats.map(|v| v.0), "%")))
                    .child(stat("Пик", metric(stats.map(|v| v.1), "%"))),
            );
        panel
            .child(metrics)
            .when(stats.is_some(), |p| p.child(chart(&values, self.period)))
            .when(stats.is_none(), |p| {
                p.child(
                    div()
                        .h(px(102.))
                        .flex()
                        .items_center()
                        .child(muted("Нет данных о загрузке")),
                )
            })
            .child(details)
    }
}

fn chart(values: &[Option<f64>], period: usize) -> Div {
    let line = crate::charts::load(values, period, 76.);
    div().flex().flex_col().gap_2().child(line).child(
        div()
            .flex()
            .justify_between()
            .text_xs()
            .text_color(rgb(0x999999))
            .child(format!("−{period} с"))
            .child(format!("−{} с", period / 2))
            .child("Сейчас"),
    )
}

fn stat(label: &'static str, value: String) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_xs().text_color(rgb(0xaaaaaa)).child(label))
        .child(div().text_sm().child(value))
}

fn details() -> Div {
    div()
        .flex()
        .flex_wrap()
        .justify_between()
        .gap_3()
        .border_t_1()
        .border_color(rgb(0x2a2a2a))
        .pt_3()
}

fn summary(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let (sum, peak, n) = values.fold((0., 0_f64, 0), |(sum, peak, n), v| {
        (sum + v, peak.max(v), n + 1)
    });
    (n > 0).then(|| (sum / n as f64, peak))
}

fn metric(value: Option<f64>, unit: &str) -> String {
    value
        .filter(|v| v.is_finite())
        .map_or_else(|| "—".into(), |v| format!("{v:.0} {unit}"))
}

fn memory(s: &Sample) -> Option<f64> {
    let (used, total) = s.ram?;
    (total > 0.).then(|| used / total * 100.)
}

impl Render for Monitor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = window.viewport_size().width < px(965.);
        let picker = crate::controls::group(
            "monitor-period",
            &[(30, "30 сек"), (60, "1 мин"), (HISTORY, "2 мин")],
            self.period,
            true,
            cx.listener(|view, &period, _, cx| {
                view.period = period;
                cx.notify();
            }),
        );
        let latest = self.latest();
        let toolbar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(picker)
            .child(muted(match latest {
                None => "Получаем показания…",
                Some(s) if s.cpu.is_none() && s.gpu.is_none() && s.ram.is_none() => {
                    "Нет показаний датчиков"
                }
                _ => "На графиках среднее за 3 с",
            }));
        let cpu = self.panel(
            "cpu",
            "Процессор",
            |s| s.cpu,
            details()
                .child(stat(
                    "Температура",
                    metric(latest.and_then(|s| s.cpu_temp), "°C"),
                ))
                .child(stat(
                    "Средняя частота",
                    metric(latest.and_then(|s| s.cpu_mhz), "МГц"),
                )),
        );
        let gpu = self.panel(
            "gpu",
            "Видеокарта",
            |s| s.gpu,
            details()
                .child(stat(
                    "Температура",
                    metric(latest.and_then(|s| s.gpu_temp), "°C"),
                ))
                .child(stat(
                    "Частота",
                    metric(latest.and_then(|s| s.gpu_mhz), "МГц"),
                ))
                .child(stat(
                    "Видеопамять",
                    metric(latest.and_then(|s| s.vram_mib), "МиБ"),
                )),
        );
        let ram = latest.and_then(|s| s.ram).filter(|(_, t)| *t > 0.);
        let size = |value: Option<f64>| value.map_or_else(|| "—".into(), |v| format!("{v:.1} ГиБ"));
        let memory_panel = self.panel(
            "ram",
            "Оперативная память",
            memory,
            details()
                .child(stat("Занято", size(ram.map(|(u, _)| u))))
                .child(stat("Доступно", size(ram.map(|(u, t)| t - u))))
                .child(stat("Всего", size(ram.map(|(_, t)| t)))),
        );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_4()
                    .when(compact, |d| d.flex_col())
                    .child(cpu.when(!compact, |d| d.flex_1().min_w_0()))
                    .child(gpu.when(!compact, |d| d.flex_1().min_w_0())),
            )
            .child(memory_panel)
    }
}

#[cfg(test)]
mod tests {
    use super::{Sample, memory, summary};
    #[test]
    fn summary_uses_only_available_readings() {
        assert_eq!(
            summary([None, Some(0.), Some(60.)].into_iter().flatten()),
            Some((30., 60.))
        );
        assert_eq!(summary(std::iter::empty()), None);
    }
    #[test]
    fn memory_requires_valid_capacity() {
        let mut sample = Sample {
            ram: Some((3., 12.)),
            ..Default::default()
        };
        assert_eq!(memory(&sample), Some(25.));
        sample.ram = Some((0., 0.));
        assert_eq!(memory(&sample), None);
    }
}
