use super::{Editor, Tab, button, note};
use crate::{
    capture::heading,
    overview::{card, muted},
};
use domain::settings::TEAM_COLORS;
use gpui::{prelude::*, *};
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};

const PALETTE: [u32; 10] = [
    0x65e673, 0x00ffff, 0x49a6ff, 0xa388ff, 0xff00ff, 0xff5264, 0xff953d, 0xffdc56, 0xf5f5f5,
    0x43d2a0,
];
fn parse(raw: &str) -> Option<u32> {
    let mut parts = raw.split_ascii_whitespace();
    let mut channel = || parts.next()?.parse::<u8>().ok().map(u32::from);
    Some(channel()? << 16 | channel()? << 8 | channel()?)
}
fn channels(c: u32) -> String {
    format!("{} {} {}", c >> 16, (c >> 8) & 255, c & 255)
}

fn arena(colors: [u32; 2], texture: Option<std::sync::Arc<RenderImage>>) -> Div {
    let mut map = div()
        .relative()
        .flex_none()
        .size(px(168.))
        .rounded_lg()
        .overflow_hidden()
        .bg(rgb(0x101d1c))
        .child(match texture {
            Some(image) => img(image).size(px(168.)).into_any_element(),
            None => svg()
                .path("arena")
                .size(px(168.))
                .text_color(rgb(0x42605a))
                .into_any_element(),
        });
    for (team, color) in colors.into_iter().enumerate() {
        for (i, (x, y)) in [
            (19., 148.),
            (19., 88.),
            (19., 48.),
            (86., 148.),
            (122., 148.),
            (64., 104.),
            (74., 94.),
            (52., 82.),
            (85., 114.),
        ]
        .into_iter()
        .enumerate()
        {
            let (x, y) = if team == 0 {
                (x, y)
            } else {
                (168. - x, 168. - y)
            };
            let size = if i == 0 {
                15.
            } else if i < 5 {
                8.
            } else {
                11.
            };
            map = map.child(
                div()
                    .absolute()
                    .left(px(x - size / 2.))
                    .top(px(y - size / 2.))
                    .size(px(size))
                    .when(i >= 5, |d| d.rounded_full())
                    .when(i < 5, |d| d.rounded_sm())
                    .bg(rgb(color))
                    .border_1()
                    .border_color(rgb(0x071010)),
            );
        }
    }
    map
}

fn packed(color: Hsla) -> u32 {
    let c = color.to_rgb();
    let byte = |x: f32| (x * 255.).round() as u32;
    byte(c.r) << 16 | byte(c.g) << 8 | byte(c.b)
}

impl Editor {
    pub(super) fn sync_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.tab == Tab::Interface || self.filtered && self.tab == Tab::Editor)
            || self.busy
            || !self.session.loaded()
            || self.input.is_some()
        {
            self.pickers = None;
            return;
        }
        let colors = self.team_colors();
        let states = self.pickers.get_or_insert_with(|| {
            std::array::from_fn(|i| {
                let picker = cx.new(|cx| ColorPickerState::new(window, cx));
                cx.subscribe(
                    &picker,
                    move |editor, source, event: &ColorPickerEvent, cx| {
                        if let ColorPickerEvent::Change(Some(color)) = event
                            && editor
                                .pickers
                                .as_ref()
                                .is_some_and(|states| states[i] == source)
                            && !editor.busy
                            && editor.session.loaded()
                            && editor.input.is_none()
                        {
                            let mut next = editor.team_colors();
                            next[i] = packed(*color);
                            editor.set_colors(Some(next), cx);
                        }
                    },
                )
                .detach();
                picker
            })
        });
        for (picker, color) in states.iter().zip(colors) {
            if picker
                .read(cx)
                .value()
                .is_none_or(|v| packed(v) != color || v.a != 1.)
            {
                picker.update(cx, |p, cx| p.set_value(rgb(color), window, cx));
            }
        }
    }

    pub(super) fn team_colors(&self) -> [u32; 2] {
        let mut colors = [PALETTE[0], PALETTE[5]];
        for (i, c) in colors.iter_mut().enumerate() {
            if let Some(value) = self.session.value(TEAM_COLORS[i + 1].0).and_then(parse) {
                *c = value;
            }
        }
        colors
    }
    pub(super) fn colors_panel(&self, cx: &Context<Self>) -> Div {
        let ready = self.session.loaded() && !self.busy && self.input.is_none();
        let colors = self.team_colors();
        let custom = TEAM_COLORS
            .iter()
            .any(|(key, _)| self.session.value(key).is_some());
        let dirty = TEAM_COLORS.iter().any(|(key, _)| self.session.changed(key));
        let controls = div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_w(px(242.))
            .children(colors.into_iter().enumerate().map(|(i, c)| {
                let label = if i == 0 {
                    "Союзники"
                } else {
                    "Противники"
                };
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(div().text_sm().child(label))
                    .map(|row| {
                        if let Some(states) = &self.pickers {
                            row.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .rounded_md()
                                    .bg(rgb(0x212121))
                                    .pr_2()
                                    .cursor_pointer()
                                    .child(
                                        ColorPicker::new(&states[i])
                                            .anchor(Corner::TopRight)
                                            .featured_colors(
                                                PALETTE.map(|c| rgb(c).into()).to_vec(),
                                            )
                                            .label(format!("#{c:06X}")),
                                    ),
                            )
                        } else if self.busy {
                            row.child(crate::skeleton(0.45, 32.))
                        } else {
                            row.child(muted(format!("#{c:06X}")))
                        }
                    })
            }));
        card().child(div().flex().flex_wrap().items_center().justify_between().gap_2()
            .child(heading("palette","Цвета команд").child(super::help("team-help","Нажмите на цвет и выберите оттенок или введите HEX и нажмите Enter. Расстановка маркеров условная. Dota 2 может игнорировать команды цвета.")))
            .child(button("reset-teams".into(),"Как в игре".into(),!custom,ready && custom)
                .on_click(cx.listener(move|v,_,_,cx|if ready && custom{v.set_colors(None,cx)}))))
            .child(div().flex().flex_wrap().items_center().gap_4().child(arena(colors,self.map.clone())).child(controls))
            .when(colors[0]==colors[1],|d|d.child(note("Цвета совпадают. Команды будет трудно различить.").text_color(rgb(0xeec47c))))
            .when(dirty,|d|d.child(muted("Примерка · нажмите «Сохранить» вверху.").text_color(rgb(0xeec47c))))
    }
    fn set_colors(&mut self, colors: Option<[u32; 2]>, cx: &mut Context<Self>) {
        for (i, &(key, _)) in TEAM_COLORS.iter().enumerate() {
            self.set(
                key,
                colors.map(|pair| {
                    if i == 0 {
                        "1".into()
                    } else {
                        channels(pair[i - 1])
                    }
                }),
                cx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PALETTE, channels, packed, parse};
    #[test]
    fn picker_round_trips_dota_rgb() {
        for value in PALETTE
            .into_iter()
            .chain([0x000000, 0xffffff, 0x0102fe, 0x818181, 0x123456])
        {
            let color = packed(gpui::rgb(value).into());
            assert_eq!(parse(&channels(color)), Some(value));
        }
    }
}
