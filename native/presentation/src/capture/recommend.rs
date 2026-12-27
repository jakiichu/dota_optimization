use super::*;
use domain::{recommendation::recommend, video::Preset};

impl Capture {
    pub(super) fn goal_picker(&self, ready: bool, cx: &Context<Self>) -> Div {
        div().flex().flex_col().gap_2().w_full()
            .child("Цель сравнения")
            .child(div().flex().gap_2().flex_wrap().children([Goal::Speed,Goal::Balance,Goal::Quality60].into_iter().map(|goal|{
                button(format!("goal-{}",goal.label()),goal.label().into(),self.bench.goal==goal,ready)
                    .on_click(cx.listener(move |v,_,_,cx|if ready {v.bench.goal=goal;cx.notify();}))
            })))
            .child(muted(match self.bench.goal {
                Goal::Speed=>"Учитываем средний FPS, 1% Low, бой 5×5, массовые способности и статтеры.",
                Goal::Balance=>"Выберем самую качественную графику с отставанием до 25% от лучшей оценки производительности.",
                Goal::Quality60=>"Выберем самую качественную графику с 1% Low не ниже 60 FPS на каждом этапе.",
            }))
    }

    pub(super) fn recommendation(&self, ready: bool, cx: &Context<Self>) -> Div {
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_md()
            .p_4()
            .bg(rgb(0x212121));
        let Some(tested) = &self.bench.tested else {
            return panel;
        };
        let rows: Vec<_> = self.bench.rows.iter().map(|r| r.1).collect();
        let choice = recommend(self.bench.goal, &rows, tested.preset);
        let fallback = rows
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.floor.total_cmp(&b.1.floor))
            .map(|r| r.0);
        let Some(i) = choice.or(fallback) else {
            return panel;
        };
        let m = rows[i];
        let name = &self.bench.rows[i].0;
        let preset = i.checked_sub(1).map(|k| Preset::ALL[k]);
        let apply = choice.is_some() && preset != tested.preset && preset.is_some();
        let title = if choice.is_none() {
            "Ни один вариант не удержал 60 FPS по 1% Low".to_string()
        } else if apply {
            format!("Рекомендуем «{name}»")
        } else {
            "Рекомендуем оставить текущую графику".into()
        };
        panel = panel
            .child(self.goal_picker(ready, cx))
            .child(div().text_lg().font_weight(FontWeight::MEDIUM).child(title));
        if choice.is_none() {
            let stage = ["Линия", "Лес", "Бой 5×5", "Массовые способности"][m.weakest];
            panel = panel.child(muted(format!(
                "Ближе всего «{name}». Худший этап — «{stage}», 1% Low {:.1} FPS.",
                m.floor
            )));
        }
        panel = panel.child(format!(
            "{:.1} FPS ({:+.1}%)   ·   1% Low {:.1}   ·   Бой 5×5 {:.1}   ·   Массовые способности {:.1}",
            m.fps, 100. * (m.fps / rows[0].fps - 1.), m.low, m.fight, m.effects
        ));
        let mut actions = div().flex().flex_wrap().gap_2();
        if let Some(preset) = preset.filter(|_| apply) {
            panel=panel.child(muted("Изменится только графика. Режим оптимизации и лимит FPS останутся прежними и могут повлиять на результат."));
            actions = actions.child(
                button(
                    "apply-tested".into(),
                    "Применить настройки".into(),
                    true,
                    ready,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    if ready {
                        v.apply_tested(preset, cx)
                    }
                })),
            );
        }
        panel.child(
            actions.child(
                button(
                    "keep-tested".into(),
                    "Оставить текущие".into(),
                    !apply,
                    ready,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    if ready {
                        v.bench.tested = None;
                        v.bench.message = "Графика оставлена без изменений.".into();
                        cx.notify();
                    }
                })),
            ),
        )
    }

    fn apply_tested(&mut self, preset: Preset, cx: &mut Context<Self>) {
        if self.busy || self.running() {
            return;
        }
        let Some(tested) = self.bench.tested.clone() else {
            return;
        };
        let editor = self.bench.editor.clone();
        let Some(mut video) = editor.update(cx, |v, cx| v.begin_recommendation(cx)) else {
            self.bench.message =
                "Дождитесь завершения операции и сохраните или отмените правки графики.".into();
            cx.notify();
            return;
        };
        self.busy = true;
        self.bench.message = "Сохраняем графику…".into();
        let job = cx.background_executor().spawn(async move {
            let result = video.save_tested(&tested, preset);
            (video, result)
        });
        cx.spawn(async move |view, cx| {
            let (video, result) = job.await;
            let _ = editor.update(cx, |v, cx| {
                v.finish_recommendation(result.is_ok().then_some(video), cx)
            });
            let _ = view.update(cx, |v, cx| {
                v.busy = false;
                v.bench.message = match result {
                    Ok(()) => {
                        v.bench.tested = None;
                        format!(
                            "Графика «{}» сохранена. Отменить можно в разделе «Графика».",
                            preset.name()
                        )
                    }
                    Err(e) => e.to_string(),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
