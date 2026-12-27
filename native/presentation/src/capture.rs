use crate::hotkeys::{self, Event};
use crate::tables::{Cell, Grid};
use crate::{
    config::button,
    monitor::Monitor,
    overview::{card, muted},
};
use application::{FrameSource, ReadFrames, RecordingStore, Run, Runs};
use domain::{Frames, Recording, RecordingInfo, Sample};
use gpui::{prelude::*, *};
use std::time::Instant;

pub struct Capture {
    extras: bool,
    pub(super) loads: Runs,
    pub(super) reports: Runs,
    #[cfg(any(target_os = "linux", windows))]
    bench: Bench,
    store: RecordingStore,
    pub(super) storage_error: Option<String>,
    seconds: u32,
    pending_duration: Option<u32>,
    start: Option<Instant>,
    samples: Vec<Sample>,
    read: ReadFrames,
    busy: bool,
    #[cfg(target_os = "linux")]
    frame_keys: bool,
    #[cfg(target_os = "linux")]
    mango: Option<(u32, std::sync::Arc<application::FrameProgress>)>,
    listening: bool,
    pub(super) shortcuts: [domain::Shortcut; 2],
    shortcut_status: String,
    error: Option<String>,
}

impl Capture {
    pub(super) fn benchmark_active(&self) -> bool {
        #[cfg(any(target_os = "linux", windows))]
        {
            self.bench.active.is_some()
        }
        #[cfg(not(any(target_os = "linux", windows)))]
        {
            false
        }
    }
    pub fn new(
        monitor: &Entity<Monitor>,
        read: ReadFrames,
        #[cfg(any(target_os = "linux", windows))] benchmark: application::Benchmark,
        #[cfg(any(target_os = "linux", windows))] editor: Entity<crate::config::Editor>,
        store: RecordingStore,
        preferences: domain::Preferences,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(
            monitor,
            |view, monitor, _: &crate::monitor::SampleReady, cx| {
                #[cfg(any(target_os = "linux", windows))]
                if view.bench.active.is_some() || {
                    #[cfg(target_os = "linux")]
                    {
                        view.mango.is_some()
                    }
                    #[cfg(windows)]
                    {
                        false
                    }
                } {
                    if let Some(progress) = view.bench.active.clone() {
                        view.collect_series(&progress);
                    }
                    cx.notify();
                }
                let Some(start) = view.start else { return };
                if let Some(sample) = monitor.read(cx).latest() {
                    view.samples.push(sample.clone());
                }
                if start.elapsed().as_secs() >= view.seconds as u64 {
                    view.finish();
                }
                cx.notify();
            },
        )
        .detach();
        let mut view = Self {
            extras: false,
            #[cfg(any(target_os = "linux", windows))]
            bench: Bench {
                service: benchmark,
                editor,
                goal: Goal::Balance,
                tested: None,
                profile: String::new(),
                recovery: false,
                confirm: false,
                choose_mode: false,
                compared_mode: None,
                rows: Vec::new(),
                setup: None,
                installed: false,
                message: String::new(),
                active: None,
            },
            store,
            storage_error: None,
            loads: Runs::default(),
            reports: Runs::default(),
            seconds: preferences.duration,
            pending_duration: None,
            start: None,
            samples: vec![],
            read,
            busy: false,
            #[cfg(target_os = "linux")]
            frame_keys: false,
            #[cfg(target_os = "linux")]
            mango: None,
            listening: false,
            shortcuts: preferences.shortcuts,
            shortcut_status: String::new(),
            error: None,
        };
        match (store.load)() {
            Ok((entries, skipped)) => {
                for (path, entry, info) in entries {
                    view.restore(entry, Some(path), info);
                }
                if skipped > 0 {
                    view.storage_error = Some(format!("Не удалось прочитать записей: {skipped}."));
                }
            }
            Err(e) => view.storage_error = Some(format!("Не удалось загрузить историю: {e}")),
        }
        #[cfg(any(target_os = "linux", windows))]
        view.bench_action(application::BenchAction::Status, cx);
        if preferences.background_keys {
            view.enable_shortcuts(cx);
        }
        view
    }

    pub(super) fn countdown(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        if let Some((seconds, p)) = &self.mango {
            return Some(time_label(
                seconds.saturating_sub(
                    p.measured_seconds
                        .load(std::sync::atomic::Ordering::Relaxed),
                ),
            ));
        }
        self.start.map(|start| {
            time_label(
                self.seconds
                    .saturating_sub(start.elapsed().as_secs() as u32),
            )
        })
    }

    pub(super) fn running(&self) -> bool {
        self.start.is_some()
    }

    pub(super) fn hotkey(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            #[cfg(target_os = "linux")]
            Event::Start if self.frame_keys && !self.busy && !self.running() => {
                self.analyze(FrameSource::MangoHud(self.seconds, Default::default()), cx)
            }
            Event::Start if !self.busy && !self.running() => {
                self.samples.clear();
                self.start = Some(Instant::now());
            }
            #[cfg(any(target_os = "linux", windows))]
            Event::Stop if self.bench.active.is_some() => self.bench.cancel(),
            #[cfg(target_os = "linux")]
            Event::Stop if self.mango.is_some() => self.stop_mango(),
            Event::Stop if self.running() => self.finish(),
            Event::Ready(keys) => self.shortcut_status = format!("В фоне · {keys}"),
            Event::Failed(error) => {
                self.listening = false;
                self.shortcut_status = format!("Фоновые сочетания недоступны: {error}");
            }
            _ => return,
        }
        cx.notify();
    }

    fn enable_shortcuts(&mut self, cx: &mut Context<Self>) {
        if self.listening {
            return;
        }
        self.listening = true;
        let keys = self.shortcuts;
        self.shortcut_status = "Ожидание разрешения системы…".into();
        let (tx, rx) = async_channel::unbounded();
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = hotkeys::listen(tx.clone(), keys).await {
                    let _ = tx.send(Event::Failed(e)).await;
                }
            })
            .detach();
        cx.spawn(async move |view, cx| {
            while let Ok(event) = rx.recv().await {
                if view
                    .update(cx, |capture, cx| capture.hotkey(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn restore(&mut self, entry: Recording, path: Option<std::path::PathBuf>, info: RecordingInfo) {
        match &entry {
            Recording::Load(samples) => {
                if let Some(run) = Run::load(samples) {
                    self.loads.add(run, entry, path);
                    self.loads.entries.last_mut().unwrap().info = info;
                }
            }
            Recording::Report { source, frames } => {
                self.reports.add(Run::frames(frames, source), entry, path);
                self.reports.entries.last_mut().unwrap().info = info;
            }
        }
    }

    pub(super) fn clear_history(&mut self) -> Result<(), String> {
        self.loads.clear(self.store.delete);
        self.reports.clear(self.store.delete);
        let remaining = self.loads.entries.len() + self.reports.entries.len();
        if remaining > 0 {
            Err(format!(
                "Не удалось удалить записей: {remaining}. Они остались в истории."
            ))
        } else {
            Ok(())
        }
    }

    pub(super) fn remove(&mut self, frames: bool, index: usize) -> Result<(), String> {
        let runs = if frames {
            &mut self.reports
        } else {
            &mut self.loads
        };
        runs.remove(index, self.store.delete)
            .map(|_| ())
            .map_err(|e| format!("Не удалось удалить запись: {e}"))
    }

    pub(super) fn rename(
        &mut self,
        frames: bool,
        index: usize,
        name: String,
    ) -> Result<(), String> {
        let runs = if frames {
            &mut self.reports
        } else {
            &mut self.loads
        };
        let entry = runs
            .entries
            .get_mut(index)
            .ok_or("Запись больше недоступна")?;
        if let Some(path) = &entry.path {
            (self.store.rename)(path, &name)
                .map_err(|e| format!("Не удалось сохранить название: {e}"))?;
        }
        entry.info.name = name;
        Ok(())
    }

    fn complete(&mut self, entry: Recording) {
        let info = RecordingInfo {
            name: String::new(),
            duration: self.start.map(|s| s.elapsed().as_secs_f64()),
        };
        let path = (self.store.save)(&entry, &info)
            .map_err(|e| {
                self.storage_error = Some(format!(
                    "Запись доступна только до закрытия окна. Ошибка сохранения: {e}"
                ));
            })
            .ok();
        self.restore(entry, path, info);
    }

    pub(super) fn set_duration(&mut self, seconds: u32) {
        if self.running() {
            self.pending_duration = Some(seconds);
        } else {
            self.seconds = seconds;
        }
    }
    fn finish(&mut self) {
        if Run::load(&self.samples).is_some() {
            let samples = std::mem::take(&mut self.samples);
            self.complete(Recording::Load(samples));
        }
        self.start = None;
        if let Some(seconds) = self.pending_duration.take() {
            self.seconds = seconds;
        }
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Открыть CSV MangoHud или PresentMon".into()),
        });
        self.busy = true;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = picker.await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                match result {
                    Ok(Ok(Some(mut paths))) => {
                        if let Some(path) = paths.pop() {
                            view.analyze(FrameSource::File(path), cx);
                        }
                    }
                    Ok(Ok(None)) => (),
                    _ => view.error = Some("Не удалось открыть окно выбора файла.".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(target_os = "linux")]
    fn stop_mango(&self) {
        if let Some((_, progress)) = &self.mango {
            progress
                .stop
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    fn analyze(&mut self, source: FrameSource, cx: &mut Context<Self>) {
        self.busy = true;
        self.error = None;
        let label = match &source {
            FrameSource::File(path) => path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            #[cfg(windows)]
            FrameSource::PresentMon(_) => "Dota 2".into(),
            #[cfg(target_os = "linux")]
            FrameSource::MangoHud(seconds, progress) => {
                self.mango = Some((*seconds, progress.clone()));
                "Dota 2 · MangoHud".into()
            }
        };
        let read = self.read;
        let job = cx.background_executor().spawn(async move { read(source) });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                #[cfg(target_os = "linux")]
                {
                    view.mango = None;
                }
                match result {
                    Ok(frames) => {
                        view.complete(Recording::Report {
                            source: label,
                            frames,
                        });
                    }
                    Err(message) => view.error = Some(message),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn series(title: &str, mut values: Vec<Option<f64>>, slots: usize) -> Div {
    values.resize(slots.max(values.len()), None);
    let (sum, peak, n) = values
        .iter()
        .flatten()
        .fold((0., 0_f64, 0), |(sum, peak, n), &v| {
            (sum + v, peak.max(v), n + 1)
        });
    if n == 0 {
        return div()
            .flex()
            .flex_col()
            .gap_2()
            .child(muted(format!("{title} · нет данных")))
            .child(div().h(px(60.)));
    }
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(muted(format!(
            "{title}    Среднее {:.0} %    Пик {peak:.0} %",
            sum / n as f64
        )))
        .child(crate::charts::load(&values, values.len(), 60.))
}

pub(super) fn details(entry: &Recording) -> Div {
    match entry {
        Recording::Load(samples) => load_chart(samples, samples.len()),
        Recording::Report { frames, .. } => report(frames),
    }
}
fn load_chart(samples: &[Sample], slots: usize) -> Div {
    card()
        .child(format!(
            "Нагрузка системы  ·  замеров: {}  ·  среднее на графиках за 3 с",
            samples.len()
        ))
        .child(series(
            "CPU",
            samples.iter().map(|s| s.cpu).collect(),
            slots,
        ))
        .child(series(
            "GPU",
            samples.iter().map(|s| s.gpu).collect(),
            slots,
        ))
        .child(series(
            "ОЗУ",
            samples
                .iter()
                .map(|s| s.ram.filter(|(_, t)| *t > 0.).map(|(u, t)| 100. * u / t))
                .collect(),
            slots,
        ))
}

fn report(f: &Frames) -> Div {
    let max = f.peaks.iter().copied().fold(0., f64::max);
    card()
        .child("Разбор кадров")
        .child(muted(format!(
            "{} кадров  ·  {:.1} с  ·  {:.1} FPS в среднем",
            f.count, f.seconds, f.fps
        )))
        .child(format!(
            "P99  {:.1} мс     ·     {}  {}",
            f.p99, if f.stutter_episodes { "Статтеры" } else { "Пики кадров (старый расчёт)" }, f.stutters
        ))
        .when_some(f.low_one,|d,low|d.child(div().flex().gap_2().items_center()
            .child(format!("1% Low  {low:.1} FPS"))
            .child(super::config::help("low-help","FPS по среднему времени самого медленного 1% кадров. Чем выше, тем плавнее игра."))))
        .when(!f.stages.is_empty(),|d|d.child(div().flex().flex_col().gap_2()
            .child(heading("activity","Этапы теста"))
            .child(Grid::new("stage-grid",[("Этап",175.),("Время",76.),("Кадры",78.),("FPS",72.),("1% Low",88.),("P99, мс",86.),(if f.stutter_episodes {"Статтеры"} else {"Пики"},100.)],
                f.stages.iter().map(|(name,stage)|[
                    Cell::new(name),Cell::new(format!("{:.1} с",stage.seconds)),Cell::new(stage.count.to_string()),
                    Cell::new(format!("{:.1}",stage.fps)),Cell::number(stage.low_one),Cell::number(Some(stage.p99)),Cell::new(stage.stutters.to_string())
                ])))))
        .child(crate::charts::peaks(&f.peaks, max))
        .child(muted(format!(
            "Пики времени кадра по ходу записи · максимум {max:.1} мс"
        )))
        .when_some(f.worst, |panel, (at, ms)| {
            panel.child(format!("Самый долгий кадр среди пиков на {at:.2} с  ·  {ms:.1} мс"))
        })
        .child(muted(if f.stutter_episodes {
            "Статтер начинается с кадра от 25 мс, который длится минимум вдвое дольше локальной медианы. Пики с перерывом меньше 50 мс считаются одним эпизодом."
        } else {
            "Старый расчёт учитывал каждый кадр вдвое дольше локальной медианы с разницей от 4 мс. Эти пики не сравниваются с новыми эпизодами."
        }))
}

fn time_label(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

pub(super) fn heading(icon: &'static str, text: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .font_weight(FontWeight::MEDIUM)
        .child(svg().path(icon).size_5().text_color(rgb(0xcccccc)))
        .child(text)
}

fn shortcut(label: &'static str, key: domain::Shortcut) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .child(muted(label))
        .child(hotkeys::kbd(key))
}

fn timer(total: u32, start: Option<Instant>) -> Div {
    let elapsed = start.map_or(0, |t| t.elapsed().as_secs().min(total as u64) as u32);
    let remaining = total - elapsed;
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(44.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(time_label(remaining)),
                        )
                        .child(muted(if start.is_some() {
                            "осталось"
                        } else {
                            "длительность"
                        })),
                )
                .when(start.is_some(), |row| {
                    row.child(
                        div()
                            .text_sm()
                            .text_color(rgb(0xff978b))
                            .child("●  Идёт запись"),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_end()
                .h(px(24.))
                .children((0..=60).map(|i| {
                    let active = start.is_some() && i * total <= elapsed * 60;
                    div().flex_1().flex().justify_center().child(
                        div()
                            .w(px(2.))
                            .rounded_full()
                            .h(px(if i % 10 == 0 {
                                24.
                            } else if i % 5 == 0 {
                                16.
                            } else {
                                9.
                            }))
                            .bg(rgb(if active {
                                0xff978b
                            } else if i % 10 == 0 {
                                0xaaaaaa
                            } else {
                                0x484848
                            })),
                    )
                })),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(rgb(0x999999))
                .children([0, total / 2, total].map(|t| div().child(time_label(t)))),
        )
}

impl Capture {
    fn load_buttons(&self, target: Entity<Self>) -> (Div, Stateful<Div>) {
        let running = self.running();
        let ready = !running && !self.busy;
        let durations = [30, 60, 120].map(|n| {
            let target = target.clone();
            button(
                format!("duration-{n}"),
                match n {
                    30 => "30 сек",
                    60 => "1 мин",
                    _ => "2 мин",
                }
                .into(),
                self.seconds == n,
                ready,
            )
            .px_3()
            .on_click(move |_, _, cx| {
                target.update(cx, |view, cx| {
                    if !view.busy && !view.running() {
                        view.seconds = n;
                        cx.notify();
                    }
                })
            })
        });
        let record = div()
            .id("record-load")
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap_2()
            .rounded_md()
            .px_4()
            .py_3()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .bg(white())
            .text_color(black())
            .when(self.busy, |btn| btn.opacity(0.45))
            .when(!self.busy, |btn| {
                btn.cursor_pointer().hover(|b| b.bg(rgb(0xe4e4e4)))
            })
            .child(
                div()
                    .size(px(10.))
                    .bg(rgb(0xe04d42))
                    .when(!running, |dot| dot.rounded_full())
                    .when(running, |dot| dot.rounded_sm()),
            )
            .child(if running {
                "Остановить"
            } else {
                "Начать запись"
            })
            .on_click(move |_, _, cx| {
                target.update(cx, |view, cx| {
                    if view.running() {
                        view.finish();
                    } else if !view.busy {
                        view.samples.clear();
                        view.start = Some(Instant::now());
                    }
                    cx.notify();
                })
            });
        (
            div()
                .flex()
                .flex_wrap()
                .rounded_lg()
                .bg(rgb(0x0e0e0e))
                .p_1()
                .gap_1()
                .children(durations),
            record,
        )
    }
}

impl Render for Capture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.start.is_some();
        let ready = !running && !self.busy;
        let (durations, record) = self.load_buttons(cx.entity());
        let samples = match self.loads.entries.last().map(|r| &r.recording) {
            Some(Recording::Load(values)) if self.start.is_none() => values,
            _ => &self.samples,
        };
        let frames = self
            .reports
            .entries
            .last()
            .and_then(|r| match &r.recording {
                Recording::Report { frames, .. } => Some(frames),
                _ => None,
            });
        let compact = window.viewport_size().width < px(935.);
        let secondary = || card().when(!compact, |panel| panel.flex_1().min_w_0());
        let controls = secondary()
            .gap_4()
            .p_6()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .justify_between()
                    .child(heading("activity", "Нагрузка системы"))
                    .child(muted("CPU  ·  GPU  ·  ОЗУ   /   раз в секунду")),
            )
            .child(timer(self.seconds, self.start))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(durations)
                    .child(record),
            );
        let import_button = div().flex().flex_wrap().gap_2().child(
            button("import".into(), "Открыть CSV".into(), false, ready)
                .px_3()
                .on_click(cx.listener(move |view, _, _, cx| {
                    if ready {
                        view.import(cx)
                    }
                })),
        );
        let imports = div().flex().flex_wrap().gap_2();
        #[cfg(windows)]
        let imports = imports.child(
            button("record-game".into(), "Записать кадры".into(), false, ready).on_click(
                cx.listener(move |view, _, _, cx| {
                    if ready {
                        view.analyze(FrameSource::PresentMon(view.seconds), cx)
                    }
                }),
            ),
        );
        #[cfg(target_os = "linux")]
        let imports = imports.child(if let Some((_, progress)) = &self.mango {
            let stopping = progress.stop.load(std::sync::atomic::Ordering::Relaxed);
            button(
                "stop-frames".into(),
                if stopping {
                    "Завершение…"
                } else {
                    "Остановить запись"
                }
                .into(),
                true,
                !stopping,
            )
            .on_click(cx.listener(|v, _, _, cx| {
                v.stop_mango();
                cx.notify();
            }))
        } else {
            button(
                "record-frames".into(),
                format!("Записать кадры · {} с", self.seconds),
                true,
                ready,
            )
            .on_click(cx.listener(move |v, _, _, cx| {
                if ready && !v.busy {
                    v.analyze(FrameSource::MangoHud(v.seconds, Default::default()), cx)
                }
            }))
        });
        let status = String::from("Ожидание данных о кадрах…");
        #[cfg(target_os = "linux")]
        let status = if let Some((seconds, p)) = &self.mango {
            use std::sync::atomic::Ordering::Relaxed;
            let count = p.count.load(Relaxed);
            let fps = p.fps.load(Relaxed);
            if count == 0 {
                "Подключаемся к MangoHud…".into()
            } else {
                format!(
                    "{} · {} кадров · осталось {} с",
                    if fps > 0 {
                        format!("{fps} FPS · {:.1} мс/кадр", 1000. / fps as f64)
                    } else {
                        "Идёт запись".into()
                    },
                    count,
                    seconds.saturating_sub(
                        p.measured_seconds
                            .load(std::sync::atomic::Ordering::Relaxed)
                    )
                )
            }
        } else {
            status
        };
        let frames_panel = secondary()
            .child(heading("capture", "Записать свою игру"))
            .child(muted(if cfg!(windows) {
                "Запустите Dota 2 для записи через PresentMon или откройте готовый CSV."
            } else {
                "Для записи своего матча запустите Dota 2 с MangoHud. Для автоматического теста используйте кнопку выше."
            }))
            .child(div().flex_grow())
            .when(self.busy && !self.benchmark_active(), |panel| {
                #[cfg(target_os="linux")]
                if let Some((seconds,p))=&self.mango {
                    use std::sync::atomic::Ordering::Relaxed;
                    if p.stop.load(Relaxed) {return panel.child(crate::controls::waiting("Завершаем запись…"));}
                    if p.count.load(Relaxed)>0 {
                        return panel.child(muted(status)).child(crate::controls::progress(p.measured_seconds.load(Relaxed),*seconds));
                    }
                }
                panel.child(crate::controls::waiting(status))
            })
            .when_some(self.error.clone(), |panel, e| {
                panel.child(div().text_sm().text_color(rgb(0xffac99)).child(e))
            })
            .child(imports);
        let keys = secondary().child(heading("keyboard", "Горячие клавиши"));
        #[cfg(target_os = "linux")]
        let keys = keys.child(
            div().flex().flex_wrap().gap_1().children(
                ["Нагрузка", "Кадры"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| {
                        button(
                            format!("key-mode-{i}"),
                            name.into(),
                            self.frame_keys == (i == 1),
                            ready,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if ready {
                                v.frame_keys = i == 1;
                                cx.notify();
                            }
                        }))
                    }),
            ),
        );
        let keys = keys
            .child(shortcut("Старт", self.shortcuts[0]))
            .child(shortcut("Стоп", self.shortcuts[1]))
            .when(!self.listening, |panel| {
                panel.child(
                    div().flex().child(
                        button(
                            "enable-shortcuts".into(),
                            "Включить в фоне".into(),
                            false,
                            true,
                        )
                        .px_3()
                        .on_click(cx.listener(|view, _, _, cx| view.enable_shortcuts(cx))),
                    ),
                )
            })
            .when(!self.shortcut_status.is_empty(), |panel| {
                panel.child(muted(self.shortcut_status.clone()))
            });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .when(cfg!(any(target_os = "linux", windows)), |d| {
                #[cfg(any(target_os = "linux", windows))]
                let d = d.child(self.bench_panel(ready, cx));
                d
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_4()
                    .when(compact, |row| row.flex_col())
                    .child(frames_panel)
                    .child(controls),
            )
            .child(crate::controls::fold(
                self.extras,
                div().flex().child(
                    crate::controls::disclosure(
                        "more-tools",
                        "Импорт CSV и горячие клавиши",
                        self.extras,
                        true,
                    )
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.extras = !v.extras;
                        cx.notify();
                    })),
                ),
                keys.child(import_button),
            ))
            .when_some(self.storage_error.clone(), |body, e| body.child(muted(e)))
            .when(!samples.is_empty(), |body| {
                body.child(load_chart(
                    samples,
                    if running {
                        self.seconds as usize
                    } else {
                        samples.len()
                    },
                ))
            })
            .when_some(frames, |body, f| body.child(report(f)))
    }
}

#[cfg(any(target_os = "linux", windows))]
use application::{BenchAction, FrameProgress};
#[cfg(any(target_os = "linux", windows))]
mod recommend;
#[cfg(any(target_os = "linux", windows))]
use domain::recommendation::{Goal, Measurement};
#[cfg(any(target_os = "linux", windows))]
struct Bench {
    editor: Entity<crate::config::Editor>,
    goal: Goal,
    tested: Option<application::video::TestedVideo>,
    service: application::Benchmark,
    profile: String,
    recovery: bool,
    confirm: bool,
    choose_mode: bool,
    compared_mode: Option<domain::settings::Optimization>,
    rows: Vec<(String, Measurement)>,
    setup: Option<(BenchAction, String)>,
    installed: bool,
    message: String,
    active: Option<std::sync::Arc<FrameProgress>>,
}
#[cfg(any(target_os = "linux", windows))]
impl Bench {
    fn cancel(&self) {
        if let Some(p) = &self.active {
            p.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
}
#[cfg(any(target_os = "linux", windows))]
impl Capture {
    fn collect_series(&mut self, progress: &FrameProgress) {
        let completed = std::mem::take(&mut *progress.series.lock().unwrap());
        for (name, frames) in completed {
            if let Some(m) = Measurement::from_test(&frames) {
                self.bench.rows.push((name.clone(), m));
            }
            self.complete(Recording::Report {
                source: if self.bench.compared_mode.is_some() {
                    format!("Dota 2 · Тест v3 · Конфиг · {name}")
                } else {
                    format!("Dota 2 · Тест v3 · Без лимита FPS · {name}")
                },
                frames,
            });
        }
    }

    pub(super) fn addon_settings(&self, entity: Entity<Self>) -> Div {
        let ready = !self.busy && !self.running();
        let mut panel = card()
            .child(heading("gpu", "Тестовая карта Dota 2"))
            .child(muted(if self.bench.installed {
                "Аддон установлен. История замеров останется после удаления."
            } else {
                "Карта устанавливается при первом тесте."
            }));
        let mut buttons = div().flex().gap_2().flex_wrap();
        for (action, label) in [
            (BenchAction::Status, "Проверить"),
            (BenchAction::Remove, "Удалить аддон"),
        ] {
            if action == BenchAction::Remove && !self.bench.installed {
                continue;
            }
            let target = entity.clone();
            buttons = buttons.child(
                button(format!("addon-{label}"), label.into(), false, ready).on_click(
                    move |_, _, cx| {
                        if ready {
                            target.update(cx, |v, cx| v.bench_action(action, cx));
                        }
                    },
                ),
            );
        }
        if !self.bench.message.is_empty() {
            panel = panel.child(muted(self.bench.message.clone()));
        }
        panel.child(buttons)
    }

    fn bench_action(&mut self, action: BenchAction, cx: &mut Context<Self>) {
        if self.busy || self.running() {
            return;
        }
        self.busy = true;
        self.error = None;
        let progress = std::sync::Arc::new(FrameProgress::default());
        if let Some((pending, user)) = self.bench.setup.take()
            && pending == action
        {
            *progress.setup_account.lock().unwrap() = Some(user);
        }
        self.bench.confirm = false;
        self.bench.choose_mode = false;
        if let BenchAction::CompareMode(mode) = action {
            self.bench.compared_mode = Some(mode);
        } else if matches!(
            action,
            BenchAction::Compare | BenchAction::Run | BenchAction::RunWithoutMode
        ) {
            self.bench.compared_mode = None;
        }
        if matches!(action, BenchAction::Run | BenchAction::RunWithoutMode) {
            self.bench.rows.clear();
            self.bench.tested = None;
        }
        if matches!(action, BenchAction::Compare | BenchAction::CompareMode(_)) {
            self.bench.rows.clear();
            self.bench.tested = None;
            *progress.profile.lock().unwrap() = self.bench.profile.clone();
        }
        self.bench.active = Some(progress.clone());
        self.bench.message.clear();
        let service = self.bench.service;
        let job = cx
            .background_executor()
            .spawn(async move { service(action, &progress) });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            let _ = view.update(cx, |v, cx| {
                use std::sync::atomic::Ordering::Relaxed;
                v.busy = false;
                let progress = v.bench.active.take().unwrap();
                v.bench.profile = progress.profile.lock().unwrap().clone();
                v.bench.recovery = progress.recovery.load(Relaxed);
                v.bench.setup = progress
                    .setup_account
                    .lock()
                    .unwrap()
                    .take()
                    .map(|user| (action, user));
                if progress.addon_present.load(Relaxed) {
                    v.bench.installed = true;
                }
                v.collect_series(&progress);
                match result {
                    Ok(Some(frames)) => {
                        let mode = progress.test_mode.lock().unwrap().clone();
                        let delta = v
                            .last_single()
                            .map(|previous| {
                                format!(" · {:+.1} FPS к прошлому тесту", frames.fps - previous.fps)
                            })
                            .unwrap_or_default();
                        v.bench.message = format!(
                            "{mode} · {:.1} FPS{delta} · P99 {:.1} мс",
                            frames.fps, frames.p99
                        );
                        v.complete(Recording::Report {
                            source: format!("Dota 2 · Тест v3 · Без лимита FPS · {mode}"),
                            frames,
                        });
                    }
                    Ok(None) if matches!(action,BenchAction::CompareMode(_)) => {
                        if let [base,mode]=v.bench.rows.as_slice(){
                            v.bench.message=format!("{} · {:+.1} FPS ({:+.1}%) к тесту без оптимизации. Настройки восстановлены.",mode.0,mode.1.fps-base.1.fps,100.*(mode.1.fps/base.1.fps-1.));
                        }
                    }
                    Ok(None) if action == BenchAction::Compare => {
                        if !v.bench.recovery && v.bench.rows.len()==domain::video::Preset::ALL.len()+1 {
                            v.bench.tested=progress.tested.lock().unwrap().take();
                        }
                        v.bench.message =
                            "Серия завершена. Исходные настройки восстановлены.".into();
                    }
                    Ok(None) if action == BenchAction::Restore => {
                        v.bench.message = "Исходные настройки восстановлены.".into();
                    }
                    Ok(None) => v.bench.installed = progress.stage.load(Relaxed) == 1,
                    Err(e) => v.bench.message = e,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn last_single(&self) -> Option<&Frames> {
        self.reports
            .entries
            .iter()
            .rev()
            .find_map(|r| match &r.recording {
                Recording::Report { source, frames }
                    if source == "Dota 2 · Тест v3 · Без лимита FPS"
                        || source
                            .strip_prefix("Dota 2 · Тест v3 · Без лимита FPS · ")
                            .is_some_and(|s| {
                                matches!(s, "Без оптимизации" | "Агрессивный" | "Облегчённый")
                            }) =>
                {
                    Some(frames)
                }
                _ => None,
            })
    }

    fn bench_panel(&self, ready: bool, cx: &Context<Self>) -> Div {
        let control = |id: &str, name: &str, a: BenchAction, primary: bool| {
            button(id.into(), name.into(), primary, ready).on_click(cx.listener(
                move |v, _, _, cx| {
                    if ready {
                        v.bench_action(a, cx)
                    }
                },
            ))
        };
        let mut row = div().flex().flex_wrap().items_center().gap_2();
        let mut measured = None;
        if let Some(p) = &self.bench.active {
            use std::sync::atomic::Ordering::Relaxed;
            let stage = p.stage.load(Relaxed);
            let pass = p.pass.load(Relaxed);
            let stopping = p.stop.load(Relaxed);
            let measuring = matches!(stage, 4 | 7 | 8 | 9);
            let seconds = p.measured_seconds.load(Relaxed);
            if !stopping && (measuring || stage == 10 || (stage == 5 && seconds == 44)) {
                measured = Some(seconds);
            }
            if stopping || !measuring {
                row = row.child(crate::controls::spinner());
            }
            if let Some(mode) = self.bench.compared_mode.filter(|_| pass > 0) {
                row = row.child(format!(
                    "{pass}/2 · {}",
                    if pass == 1 {
                        "Без оптимизации"
                    } else {
                        mode.label()
                    }
                ));
            } else if pass > 0 {
                let presets = domain::video::Preset::ALL;
                let total = presets.len() + 1;
                let name = pass
                    .checked_sub(2)
                    .and_then(|i| presets.get(i))
                    .map_or("Исходные", |v| v.name());
                row = row.child(format!("{pass}/{total} · {name}"));
            }
            row = row
                .child(muted(if p.stop.load(Relaxed) && stage != 5 {
                    "Отмена…"
                } else {
                    match stage {
                        2 => "Ждём запуск Dota 2. Steam может обрабатывать шейдеры…",
                        6 => "Загрузка локальной карты…",
                        3 if cfg!(windows) => "Прогрев · подключение PresentMon…",
                        3 => "Прогрев · подключение MangoHud…",
                        10 => "Смена сцены · замер приостановлен",
                        4 => "1 из 4 · Линия и волна крипов",
                        7 => "2 из 4 · Лесной лагерь",
                        8 => "3 из 4 · Бой 5×5",
                        9 => "4 из 4 · Массовые способности",
                        5 => "Выход из Dota 2. Если игра не закрылась, закройте её вручную.",
                        _ => "Проверяем файлы…",
                    }
                }))
                .when(stage >= 2 && stage != 5 && !stopping, |d| {
                    d.child(
                        button("cancel5".into(), "Отменить замер".into(), false, true).on_click(
                            cx.listener(|v, _, _, cx| {
                                v.bench.cancel();
                                cx.notify();
                            }),
                        ),
                    )
                });
        } else if let Some((action, user)) = &self.bench.setup {
            row = row
                .child(muted(format!("Аккаунт · {user}")))
                .child(control(
                    "prepare-test",
                    "Настроить и запустить тест",
                    *action,
                    true,
                ))
                .child(
                    button("cancel-setup".into(), "Отмена".into(), false, true).on_click(
                        cx.listener(|v, _, _, cx| {
                            v.bench.setup = None;
                            v.bench.message.clear();
                            cx.notify();
                        }),
                    ),
                );
        } else if self.bench.recovery {
            row = row
                .child(control(
                    "restore5",
                    "Восстановить настройки",
                    BenchAction::Restore,
                    false,
                ))
                .child(control(
                    "recover-repeat",
                    "Восстановить и повторить тест",
                    BenchAction::Run,
                    true,
                ));
        } else if self.bench.choose_mode {
            use domain::settings::Optimization::*;
            row=row.child(muted("Два запуска на одной графике. Сначала без режима, затем с выбранным. Ручные команды останутся в обоих тестах.").w_full())
                .child(control("light-pair","Облегчённый",BenchAction::CompareMode(Light),true))
                .child(control("aggressive-pair","Агрессивный",BenchAction::CompareMode(Aggressive),true))
                .child(button("back-pair".into(),"Назад".into(),false,true).on_click(cx.listener(|v,_,_,cx|{v.bench.choose_mode=false;cx.notify();})));
        } else if self.bench.confirm {
            row=row.child(self.goal_picker(ready,cx)).child(muted(format!("Аккаунт · {}. Сравним текущую графику и четыре пресета. На время серии отключим режим оптимизации. После каждого прогона вернём исходный video.txt. {}",self.bench.profile,if cfg!(windows){"Для записи нужен PresentMon. Если игра не закроется автоматически, закройте её вручную."}else{"Для автоматического выхода из игры нужны KDE Plasma 6 и qdbus6."})).w_full())
                .child(control("start-series","Начать серию",BenchAction::Compare,true))
                .child(button("back-series".into(),"Назад".into(),false,true).on_click(cx.listener(|v,_,_,cx|{v.bench.confirm=false;cx.notify();})));
        } else {
            row = row.child(control(
                "run5",
                if self.last_single().is_some() || !self.bench.rows.is_empty() {
                    "Повторить тест"
                } else if self.bench.installed {
                    "Запустить Dota 2 и тест"
                } else {
                    "Установить аддон и запустить тест"
                },
                BenchAction::Run,
                true,
            ));
            row = row
                    .child(control("without-mode","Тест без оптимизации",BenchAction::RunWithoutMode,false)
                        .tooltip(crate::controls::tip("На один прогон отключим режим Кадроскопа. Ручные команды и графика останутся. После выхода вернём режим.")))
                    .child(button("pair".into(),"Сравнить с конфигом".into(),false,ready).on_click(cx.listener(move|v,_,_,cx|if ready {
                        v.bench.choose_mode=true;v.bench.message.clear();cx.notify();
                    })))
                    .child(button("series".into(),"Сравнить пресеты".into(),false,ready).on_click(cx.listener(move|v,_,_,cx|if ready{
                        if v.bench.profile.is_empty(){v.bench.message="Не найден активный профиль с video.txt. Войдите в Steam и проверьте карту в настройках приложения.".into();}
                        else{v.bench.confirm=true;v.bench.message.clear();}
                        cx.notify();
                    })));
        }
        card().child(heading("gpu","Проверить производительность"))
            .child(muted("Линия, лес, бой 5×5 и массовые способности. 44 секунды замеров без прогрева и переходов."))
            .child(muted("Закройте Dota 2 перед тестом. Кадроскоп снимет лимит FPS на время замера, затем закроет игру и вернёт лимит."))
            .child(row)
            .when_some(measured,|d,elapsed|d.child(div().flex().items_center().gap_3()
                .child(div().flex_1().child(crate::controls::progress(elapsed,44)))
                .child(muted(format!("{elapsed} / 44 с")).flex_none())))
            .when(self.bench.message.is_empty() && self.bench.active.is_none(),|d|d.when_some(self.last_single(),|d,f|d.child(muted(format!("Последний одиночный тест · {:.1} FPS · P99 {:.1} мс",f.fps,f.p99)))))
            .when(self.bench.recovery,|d|d.child(muted("Осталась копия настроек после теста. Закройте Dota 2 перед восстановлением.")))
            .when(self.bench.tested.is_some() && !self.bench.recovery && !self.bench.confirm && !self.bench.choose_mode && self.bench.active.is_none(), |d|d.child(self.recommendation(ready,cx)))
            .when(!self.bench.rows.is_empty(),|d|{
                let base=self.bench.rows[0].1.fps;
                let best=self.bench.rows.iter().map(|r|r.1.fps).fold(0.,f64::max);
                let smooth=self.bench.rows.iter().map(|r|r.1.p99).fold(f64::INFINITY,f64::min);
                d.child(muted(if self.bench.compared_mode.is_some(){"Изменение относительно теста без режима оптимизации."}else{"Изменение FPS относительно исходной графики."}))
                .child(Grid::new("results-grid",[(if self.bench.compared_mode.is_some(){"Режим"}else{"Пресет"},175.),("FPS",72.),("Δ FPS",90.),("1% Low",88.),("P99, мс",88.),("Статтеры",102.)],
                  self.bench.rows.iter().enumerate().map(|(i,(name,Measurement{fps,p99,stalls,low,..}))|{
                    let delta=100.*(fps/base-1.);
                    [Cell::new(name),
                    Cell::number(Some(*fps)).color(if *fps==best {0x88d9bd}else{0xeeeeee}),
                    Cell::new(if i==0{"—".into()}else{format!("{delta:+.1}%")}).color(if delta>=0.05{0x88d9bd}else if delta<=-0.05{0xf09991}else{0xaaaaaa}),
                    Cell::number(Some(*low)),Cell::number(Some(*p99)).color(if *p99==smooth{0x88d9bd}else{0xeeeeee}),Cell::new(stalls.to_string())]
                })))
            })
            .when(!self.bench.message.is_empty(),|d|d.child(muted(self.bench.message.clone())))
    }
}
