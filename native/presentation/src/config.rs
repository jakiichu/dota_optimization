use application::{EditSession, LoadConfig};
use domain::settings::{GROUPS, Kind, SETTINGS, Setting};
use gpui::{prelude::*, *};
struct Input {
    setting: &'static Setting,
    text: String,
}
pub struct Editor {
    session: EditSession,
    message: String,
    busy: bool,
    group: usize,
    focus: FocusHandle,
    input: Option<Input>,
}

impl Editor {
    pub fn new(load: LoadConfig, cx: &mut Context<Self>) -> Self {
        let mut editor = Self {
            session: EditSession::new(load),
            message: String::new(),
            busy: false,
            group: 0,
            focus: cx.focus_handle(),
            input: None,
        };
        editor.run(false, cx);
        editor
    }

    fn run(&mut self, save: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let mut session = self.session.clone();
        let task = cx.background_executor().spawn(async move {
            let result = if save {
                session.save()
            } else {
                session.refresh()
            };
            (session, result)
        });
        cx.spawn(async move |view, cx| {
            let (session, result) = task.await;
            let _ = view.update(cx, |editor, cx| {
                editor.busy = false;
                editor.session = session;
                editor.message = match result {
                    Ok(()) if save => "Сохранено в autoexec.cfg".into(),
                    Ok(()) => "Dota 2 найдена".into(),
                    Err(e) => e.to_string(),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn set(&mut self, key: &'static str, value: Option<String>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if let Err(error) = self.session.set(key, value) {
            self.message = error.into();
        } else {
            self.input = None;
        }
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = &mut self.input else { return };
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => self.input = None,
            "enter" => {
                let setting = input.setting;
                if let Some(value) = setting.parse_input(&input.text) {
                    self.set(setting.key, Some(value), cx);
                }
            }
            "backspace" => {
                input.text.pop();
            }
            "space" if input.text.len() < 32 => input.text.push(' '),
            _ if key.len() == 1 && "0123456789.-,".contains(key) && input.text.len() < 32 => {
                input.text.push_str(if key == "," { "." } else { key })
            }
            _ => return,
        }
        cx.notify();
    }

    fn row(
        &self,
        setting: &'static Setting,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let key = setting.key;
        let selected = self.session.value(key);
        let guide = setting.guide();
        let choices = guide.as_ref().map_or(&[][..], |g| g.choices);
        let editing = self.input.as_ref().filter(|i| i.setting.key == key);
        let mut options = vec![("Как в игре", None)];
        if setting.kind == Kind::Toggle {
            options.extend([("Вкл", Some("1")), ("Выкл", Some("0"))]);
        }
        if key == "fps_max" {
            options.extend([
                ("60", Some("60")),
                ("120", Some("120")),
                ("144", Some("144")),
                ("∞", Some("0")),
            ]);
        }
        let custom = selected.is_some() && !options.iter().any(|(_, v)| *v == selected);
        let enabled = !self.busy && self.input.is_none();
        let stacked = compact || editing.is_some();
        let controls = div()
            .flex()
            .flex_none()
            .gap_1()
            .when(stacked, |s| s.w_full().flex_wrap())
            .when(!stacked && key != "fps_max", |s| s.w(px(224.)));
        let controls = if editing.is_some() && !choices.is_empty() {
            controls
                .children(choices.iter().map(|&(name, v)| {
                    button(format!("{key}-{v}"), name.into(), selected == Some(v), true).on_click(
                        cx.listener(move |editor, _, _, cx| {
                            editor.set(key, Some(v.to_owned()), cx)
                        }),
                    )
                }))
                .child(
                    button(format!("{key}-cancel"), "Отмена".into(), false, true).on_click(
                        cx.listener(|editor, _, _, cx| {
                            editor.input = None;
                            cx.notify();
                        }),
                    ),
                )
        } else if let Some(input) = editing {
            let value = setting.parse_input(&input.text);
            let valid = value.is_some();
            controls
                .items_center()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .child(format!("{}│", input.text)),
                )
                .child(
                    button(format!("{key}-ok"), "Готово".into(), valid, valid).on_click(
                        cx.listener(move |editor, _, _, cx| {
                            if valid {
                                editor.set(key, value.clone(), cx);
                            }
                        }),
                    ),
                )
                .child(
                    button(format!("{key}-cancel"), "Отмена".into(), false, true).on_click(
                        cx.listener(|editor, _, _, cx| {
                            editor.input = None;
                            cx.notify();
                        }),
                    ),
                )
        } else {
            controls
                .children(options.into_iter().map(|(label, value)| {
                    button(
                        format!("{key}-{label}"),
                        label.into(),
                        value == selected,
                        enabled,
                    )
                    .when(key != "fps_max" && !stacked, |s| {
                        if value.is_none() {
                            s.w(px(104.))
                        } else {
                            s.flex_1()
                        }
                    })
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        if enabled {
                            editor.set(key, value.map(str::to_owned), cx);
                        }
                    }))
                }))
                .when(setting.kind != Kind::Toggle, |row| {
                    let label = if custom {
                        choices
                            .iter()
                            .find(|(_, v)| Some(*v) == selected)
                            .map_or(selected.unwrap(), |(label, _)| *label)
                    } else if !choices.is_empty() {
                        "Выбрать"
                    } else if setting.kind == Kind::Color {
                        "RGB"
                    } else {
                        "Своё число"
                    };
                    row.child(
                        button(format!("{key}-input"), label.into(), custom, enabled)
                            .when(!stacked && key != "fps_max", |s| {
                                s.flex_1().min_w_0().truncate()
                            })
                            .on_click(cx.listener(move |editor, _, window, cx| {
                                if !enabled {
                                    return;
                                }
                                editor.input = Some(Input {
                                    setting,
                                    text: String::new(),
                                });
                                editor.focus.focus(window);
                                cx.notify();
                            })),
                    )
                })
        };
        let description = div()
            .min_w_0()
            .when(stacked, |s| s.w_full())
            .when(!stacked, |s| s.flex_1())
            .child(setting.label)
            .child(
                div()
                    .when(!stacked, |s| s.truncate())
                    .text_xs()
                    .text_color(rgb(0x999999))
                    .child(key),
            );
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .py_2()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .when(stacked, |s| s.flex_col())
                    .when(!stacked, |s| s.items_center())
                    .child(description)
                    .child(controls),
            )
            .when_some(guide, |row, g| {
                row.child(
                    div()
                        .w_full()
                        .text_xs()
                        .text_color(rgb(0xbcbcbc))
                        .child(g.hint),
                )
            })
            .when(editing.is_some() && choices.is_empty(), |row| {
                row.child(div().w_full().text_xs().child(match setting.kind {
                    Kind::Color => "Введите три числа от 0 до 255 через пробел",
                    _ => "Введите число и нажмите Enter. Esc отменяет ввод.",
                }))
            })
    }
}

fn button(id: String, label: String, active: bool, enabled: bool) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .flex_none()
        .text_center()
        .whitespace_nowrap()
        .rounded_md()
        .px_2()
        .py_2()
        .text_sm()
        .bg(rgb(0x202020))
        .text_color(rgb(0xcccccc))
        .when(active, |s| s.bg(white()).text_color(black()))
        .when(enabled, |s| s.cursor_pointer())
        .when(enabled && !active, |s| s.hover(|s| s.bg(rgb(0x333333))))
        .when(!enabled, |s| s.opacity(0.45))
        .child(label)
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ready = self.input.is_none() && !self.busy;
        let can_save = ready && self.session.can_save();
        let can_reset = ready && self.session.count() > 0;
        let compact = window.viewport_size().width < px(860.);
        let status = div()
            .flex()
            .when(compact, |s| s.flex_col().items_start())
            .when(!compact, |s| s.items_center().justify_between())
            .gap_2()
            .child(
                div()
                    .min_w_0()
                    .when(compact, |s| s.w_full())
                    .when(!compact, |s| s.flex_1())
                    .text_color(rgb(0xcccccc))
                    .when(self.busy, |s| s.child(crate::skeleton(0.7, 18.)))
                    .when(!self.busy, |s| s.child(self.message.clone())),
            )
            .child(
                button("refresh".into(), "Повторить поиск".into(), false, ready).on_click(
                    cx.listener(move |editor, _, _, cx| {
                        if ready {
                            editor.run(false, cx)
                        }
                    }),
                ),
            );

        let tabs = GROUPS.iter().enumerate().map(|(i, name)| {
            button(
                format!("group-{i}"),
                name.to_string(),
                self.group == i,
                ready,
            )
            .on_click(cx.listener(move |editor, _, _, cx| {
                if ready {
                    editor.group = i;
                    cx.notify();
                }
            }))
        });

        let rows = SETTINGS
            .iter()
            .filter(|s| s.group == self.group)
            .map(|s| self.row(s, compact, cx));
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(
                div()
                    .when(compact, |s| s.w_full())
                    .when(!compact, |s| s.flex_1())
                    .child(format!("Изменений в черновике: {}", self.session.count())),
            )
            .child(
                button("reset".into(), "Отменить правки".into(), false, can_reset).on_click(
                    cx.listener(move |editor, _, _, cx| {
                        if can_reset {
                            editor.session.reset();
                            cx.notify();
                        }
                    }),
                ),
            )
            .child(
                button("save".into(), "Сохранить".into(), can_save, can_save).on_click(
                    cx.listener(move |editor, _, _, cx| {
                        if can_save {
                            editor.run(true, cx)
                        }
                    }),
                ),
            );
        let hint = "Часть команд доступна только разработчикам. Dota может игнорировать их. «Как в игре» оставляет управление игре и вашим командам. Изменения записываются отдельным блоком в autoexec.cfg. Перед перезаписью создаётся копия.";
        div()
            .flex()
            .flex_col()
            .gap_3()
            .text_sm()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(status)
            .child(div().flex().flex_wrap().gap_1().children(tabs))
            .child(actions)
            .child(
                div()
                    .rounded_lg()
                    .bg(rgb(0x151515))
                    .px_4()
                    .py_2()
                    .children(rows),
            )
            .child(div().text_color(rgb(0xaaaaaa)).child(hint))
    }
}
