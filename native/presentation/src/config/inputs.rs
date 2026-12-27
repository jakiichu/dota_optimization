use super::{Editor, Tab};
use domain::video::OPTIONS;
use gpui::{prelude::*, *};
use gpui_component::{
    IndexPath,
    select::{Select, SelectEvent, SelectState},
    slider::{Slider, SliderEvent, SliderState},
};

pub(super) const SCALE: &str = "setting.mat_viewportscale";
const RANGES: [(&str, f32, f32); 3] = [
    ("fps_max", 0., 360.),
    ("fps_max_ui", 0., 240.),
    (SCALE, 60., 100.),
];

#[derive(Default)]
pub(super) struct Inputs {
    sliders: Vec<Entity<SliderState>>,
    accounts: Option<Entity<SelectState<Vec<String>>>>,
    labels: Vec<String>,
}

impl Editor {
    pub(super) fn sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.sliders.is_empty() {
            for (key, min, max) in RANGES {
                let slider = cx.new(|_| {
                    SliderState::new()
                        .min(min)
                        .max(max)
                        .step(1.)
                        .default_value(min)
                });
                cx.subscribe(&slider, move |editor, _, event: &SliderEvent, cx| {
                    if editor.busy || editor.input.is_some() {
                        return;
                    }
                    let SliderEvent::Change(value) = event;
                    let n = value.start().round() as u32;
                    if key == SCALE {
                        if let Some(spec) = OPTIONS.iter().find(|s| s.key == key) {
                            editor.video.set(spec, &format!("{:.2}", n as f64 / 100.));
                            cx.notify();
                        }
                    } else if editor.session.optimization().override_for(key).is_none() {
                        editor.set(key, Some(n.to_string()), cx);
                    }
                })
                .detach();
                self.inputs.sliders.push(slider);
            }
        }
        for ((key, min, max), state) in RANGES.into_iter().zip(&self.inputs.sliders) {
            let raw = if key == SCALE {
                self.video
                    .changes()
                    .get(key)
                    .map(String::as_str)
                    .or_else(|| self.video.current()?.config.as_ref().ok()?.get(key))
            } else {
                self.session.value(key)
            };
            let factor = if key == SCALE { 100. } else { 1. };
            let value = (raw.and_then(|v| v.parse::<f32>().ok()).unwrap_or_default() * factor)
                .round()
                .clamp(min, max);
            if state.read(cx).value().start() != value {
                state.update(cx, |s, cx| s.set_value(value, window, cx));
            }
        }
        if self.tab != Tab::Video {
            return;
        }
        let labels: Vec<_> = self
            .video
            .files()
            .iter()
            .map(|f| {
                f.profile
                    .as_ref()
                    .filter(|p| !p.name.is_empty())
                    .map_or_else(
                        || f.label.clone(),
                        |p| format!("{} · {}", p.name, p.steam_id),
                    )
            })
            .collect();
        let selected = self
            .video
            .files()
            .iter()
            .position(|f| self.video.current().is_some_and(|c| c.path == f.path))
            .map(IndexPath::new);
        if labels != self.inputs.labels || self.inputs.accounts.is_none() {
            let state = cx
                .new(|cx| SelectState::new(labels.clone(), selected, window, cx).searchable(false));
            cx.subscribe(&state, |editor, _, event: &SelectEvent<Vec<String>>, cx| {
                if !editor.busy
                    && editor.video.changes().is_empty()
                    && let SelectEvent::Confirm(Some(label)) = event
                    && let Some(i) = editor.inputs.labels.iter().position(|v| v == label)
                {
                    editor.video.select(i);
                    editor.sync_video_preset();
                    editor.video_error = None;
                    cx.notify();
                }
            })
            .detach();
            self.inputs.labels = labels;
            self.inputs.accounts = Some(state);
        } else if let Some(state) = &self.inputs.accounts
            && state.read(cx).selected_value() != selected.and_then(|ix| labels.get(ix.row))
        {
            state.update(cx, |s, cx| s.set_selected_index(selected, window, cx));
        }
    }

    pub(super) fn profile_picker(&self, enabled: bool) -> Div {
        div()
            .w(px(332.))
            .max_w_full()
            .when_some(self.inputs.accounts.as_ref(), |d, state| {
                d.child(
                    Select::new(state)
                        .placeholder("Выберите профиль Steam")
                        .cleanable(false)
                        .disabled(!enabled),
                )
            })
    }

    pub(super) fn slider(&self, key: &str, label: String, enabled: bool) -> Div {
        let i = RANGES.iter().position(|r| r.0 == key).unwrap();
        div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .py_1()
            .child(
                div().flex_1().min_w_0().child(
                    Slider::new(&self.inputs.sliders[i])
                        .horizontal()
                        .disabled(!enabled),
                ),
            )
            .child(div().text_sm().text_right().min_w(px(88.)).child(label))
    }
}

#[cfg(test)]
mod tests {
    use super::SCALE;
    use domain::video::{Changes, VideoConfig};
    #[test]
    fn render_slider_round_trips_every_percent() {
        let cfg = VideoConfig::parse(format!(r#""video.cfg" {{ "{SCALE}" "0.982456" }}"#)).unwrap();
        for n in 60..=100 {
            let value = format!("{:.2}", n as f64 / 100.);
            let edited = cfg.edit(&Changes::from([(SCALE, value.clone())])).unwrap();
            assert_eq!(edited.get(SCALE), Some(value.as_str()));
        }
    }
}
