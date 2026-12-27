mod colors;
mod inputs;
mod steam;
mod video;
use application::video::{VideoSession, VideoStore};
use application::{EditSession, LoadConfig};
use domain::settings::{Availability, Kind, Optimization, SETTINGS, Setting};
use domain::video::Preset;
use gpui::{prelude::*, *};
struct Input {
    setting: &'static Setting,
    text: String,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Steam,
    Transfer,
    Home,
    Editor,
    Interface,
    Video,
}

pub struct Editor {
    inputs: inputs::Inputs,
    pickers: Option<[Entity<gpui_component::color_picker::ColorPickerState>; 2]>,
    map: Option<std::sync::Arc<RenderImage>>,
    steam: steam::State,
    transfer: steam::State,
    session: EditSession,
    video: VideoSession,
    video_error: Option<String>,
    preset: Preset,
    show_preset: bool,
    show_commands: bool,
    show_mode: bool,
    show_keys: bool,
    video_store: VideoStore,
    graphics: &'static str,
    launch: &'static str,
    accounts: String,
    summary_task: Option<Task<()>>,
    video_details: bool,
    manual_video: bool,
    filtered: bool,
    message: String,
    busy: bool,
    tab: Tab,
    failed: bool,
    focus: FocusHandle,
    input: Option<Input>,
}

impl Editor {
    pub fn new(
        load: LoadConfig,
        video: VideoStore,
        store: application::steam::Store,
        minimap: fn() -> Option<Vec<u8>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut editor = Self {
            inputs: Default::default(),
            pickers: None,
            map: None,
            session: EditSession::new(load),
            steam: steam::State::new(store),
            transfer: steam::State::new(store),
            video: VideoSession::new(video),
            video_error: None,
            preset: Preset::Competitive,
            show_preset: false,
            show_commands: false,
            show_mode: false,
            show_keys: false,
            video_store: video,
            graphics: "…",
            launch: "…",
            accounts: "…".into(),
            summary_task: None,
            video_details: false,
            manual_video: false,
            filtered: false,
            message: String::new(),
            busy: false,
            tab: Tab::Home,
            failed: false,
            focus: cx.focus_handle(),
            input: None,
        };
        let task = cx.background_executor().spawn(async move {
            let buffer = ::image::RgbaImage::from_raw(1024, 1024, minimap()?)?;
            Some(std::sync::Arc::new(RenderImage::new(vec![
                ::image::Frame::new(buffer),
            ])))
        });
        cx.spawn(async move |view, cx| {
            let map = task.await;
            let _ = view.update(cx, |v, cx| {
                v.map = map;
                cx.notify();
            });
        })
        .detach();
        editor.read_status(cx);
        editor.run(false, cx);
        editor
    }

    pub(super) fn draft_count(&self) -> usize {
        self.session.count() + self.video.changes().len() + usize::from(self.steam.dirty())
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
                editor.message.clear();
                editor.failed = false;
                if save {
                    cx.emit(crate::feedback::Notice(
                        result
                            .map(|_| "autoexec.cfg сохранён. Проверьте результат в игре.".into())
                            .map_err(|e| e.to_string()),
                    ));
                } else if let Err(e) = result {
                    editor.failed = true;
                    editor.message = e.to_string();
                }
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
            self.failed = true;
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
        let override_value = self.session.optimization().override_for(key);
        let forced = override_value.or_else(|| {
            domain::settings::effect_override(key).filter(|_| self.session.minimal_effects())
        });
        let selected = forced.or_else(|| self.session.value(key));
        let guide = setting.guide();
        let choices = guide.as_ref().map_or(&[][..], |g| g.choices);
        let editing = self.input.as_ref().filter(|i| i.setting.key == key);
        let mut options = vec![("Как в игре", None)];
        if setting.kind == Kind::Toggle {
            options.extend([
                ("Вкл", Some(setting.toggle_value(true))),
                ("Выкл", Some(setting.toggle_value(false))),
            ]);
        }
        let fps = matches!(key, "fps_max" | "fps_max_ui");
        if fps {
            options.push(("Без лимита", Some("0")));
        } else if key == "cl_ragdoll_limit" {
            options.extend([("0", Some("0")), ("5", Some("5")), ("20", Some("20"))]);
        }
        let custom = selected.is_some() && !options.iter().any(|(_, v)| *v == selected);
        let enabled = forced.is_none() && !self.busy && self.input.is_none();
        let stacked = compact || editing.is_some() || setting.kind == Kind::Number;
        let changed = self.session.changed(key);
        let controls = div()
            .flex()
            .flex_none()
            .gap_1()
            .rounded_lg()
            .p_1()
            .bg(rgb(0x0e0e0e))
            .when(stacked, |s| s.w_full().flex_wrap())
            .when(!stacked && key != "fps_max", |s| s.w(px(252.)));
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
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(rgb(0x242424))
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
                    let label = if fps {
                        "Ввести FPS"
                    } else if custom {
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(changed, |title| {
                        title.child(
                            div()
                                .flex_none()
                                .size(px(6.))
                                .rounded_full()
                                .bg(rgb(0xeec47c)),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .font_weight(FontWeight::MEDIUM)
                            .child(match key {
                                "fps_max" => "В матче",
                                "fps_max_ui" => "В главном меню",
                                "dota_hud_reduced_flash" => "Снижение яркости вспышек",
                                "cl_ragdoll_limit" => "Число тел после гибели",
                                _ => setting.label,
                            }),
                    )
                    .when_some(guide.as_ref(), |d, g| d.child(help(key, g.hint))),
            )
            .when(self.show_keys, |d| {
                d.child(div().text_xs().mt_1().text_color(rgb(0x929292)).child(key))
            });
        let display = |value: Option<&str>| match value {
            None => "Как в игре".to_owned(),
            Some(v) if setting.kind == Kind::Toggle => {
                if v == setting.toggle_value(true) {
                    "Вкл".into()
                } else {
                    "Выкл".into()
                }
            }
            Some("0") if key.starts_with("fps_max") => "Без лимита".into(),
            Some(v) if key.starts_with("fps_max") => format!("{v} FPS"),
            Some(v) => v.to_string(),
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_2()
            .py_3()
            .border_t_1()
            .border_color(rgb(0x292929))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .when(stacked, |s| s.flex_col())
                    .when(!stacked, |s| s.items_center())
                    .child(description)
                    .when(fps && editing.is_none(), |d| {
                        d.child(self.slider(
                            key,
                            match selected {
                                Some("0") => "Без лимита".into(),
                                Some(v) => format!("{v} FPS"),
                                None => "Как в игре".into(),
                            },
                            enabled,
                        ))
                    })
                    .child(controls),
            )
            .when(changed, |d| {
                d.child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .flex_wrap()
                        .child(div().text_xs().text_color(rgb(0xeec47c)).child(format!(
                            "{} → {}",
                            display(self.session.saved(key)),
                            display(self.session.value(key))
                        )))
                        .child(
                            button(
                                format!("undo-edit-{key}"),
                                "Отменить".into(),
                                false,
                                !self.busy && self.input.is_none(),
                            )
                            .on_click(cx.listener(
                                move |editor, _, _, cx| {
                                    if !editor.busy && editor.input.is_none() {
                                        editor.session.undo(key);
                                        cx.notify();
                                    }
                                },
                            )),
                        ),
                )
            })
            .when(forced.is_some(), |d| {
                d.child(note(if override_value.is_some() {
                    "Значение задаёт агрессивный режим. Ручная настройка сохранена отдельно."
                } else {
                    "Действует «Минимум эффектов». Выключите набор для ручной настройки."
                }))
            })
            .when(editing.is_some() && choices.is_empty(), |row| {
                row.child(div().w_full().text_xs().child(match setting.kind {
                    Kind::Color => "Введите три числа от 0 до 255 через пробел",
                    _ => "Введите число и нажмите Enter. Esc отменяет ввод.",
                }))
            })
    }

    fn portrait_panel(&self, cx: &Context<Self>) -> Div {
        let key = Optimization::MODELS;
        let aggressive = self.session.optimization() == Optimization::Aggressive;
        let selected = self.session.value(key);
        let ready = self.session.loaded() && !self.busy && self.input.is_none();
        crate::overview::card().p_4()
            .child(div().flex().flex_wrap().gap_2().items_center()
                .child(crate::capture::heading("gpu","3D-сцены главного меню"))
                .child(div().text_xs().rounded_md().px_2().py_1().bg(rgb(0x30271a)).text_color(rgb(0xeec47c)).child("Эксперимент")).child(help("models-help","Без моделей и фона FPS в меню может вырасти. Влияние на матч не проверено. Ручной выбор важнее режима. Изменения вступят в силу при следующем запуске.")))

            .when(selected==Some("0") || (selected.is_none() && aggressive),|d|d.child(note("Без моделей можно застрять на экране события. Перед событием включите модели и перезапустите игру.").text_color(rgb(0xeec47c))))
            .child(crate::controls::group("portrait",&[(None,if aggressive {"По режиму · выкл."}else{"Как в игре"}),(Some(true),"Включить модели"),(Some(false),"Выключить модели")],selected.map(|s|s=="1"),ready,
                cx.listener(move|v,&value: &Option<bool>,_,cx|v.set(key,value.map(|on|u8::from(on).to_string()),cx))))
            .when(self.show_keys,|d|d.child(note(key)))
    }

    fn optimization_panel(&self, cx: &Context<Self>) -> Div {
        use Optimization::*;
        let models = self.session.value(Optimization::MODELS);
        let mode = self.session.optimization();
        let ready = self.session.loaded() && !self.busy && self.input.is_none();
        let changed = self.session.optimization_changed();
        let status = if !self.session.loaded() {
            "Сначала найдите Dota 2".into()
        } else if changed {
            format!(
                "{} → {} · нажмите «Сохранить» вверху",
                self.session.saved_optimization().label(),
                mode.label()
            )
        } else {
            format!("В autoexec.cfg · {}", mode.label())
        };
        div().flex().flex_col().gap_3().py_4()
            .child(div().flex().flex_wrap().gap_2().items_center().justify_between()
                .child(crate::capture::heading("gpu","Режим оптимизации").child(help("mode-help",match mode {
                Off if changed=>"После сохранения Кадроскоп удалит команды режима. Уже записанные игрой настройки графики могут остаться.",
                Off=>"Облегчённый упрощает графику. Агрессивный дополнительно упрощает частицы и 3D-сцены меню.",
                Light=>"Упрощает освещение, материалы, воду и окружение. Отключает тени и включает FXAA. Меню и управление остаются прежними.",
                Aggressive=>"Включает облегчённый режим, снижает детализацию частиц и по умолчанию отключает 3D-сцены меню.",
            })))
                .child(div().text_xs().text_color(rgb(if changed{0xeec47c}else{0xaaaaaa})).child(status)))
            .child(crate::controls::group("optimization", &[Off,Light,Aggressive].map(|m|(m,m.label())),mode,ready,
                cx.listener(|editor,&choice,_,cx|{
                    editor.session.select_optimization(choice);
                    editor.show_mode=false;
                    editor.message.clear();
                    cx.notify();
                })))
            .when(mode!=Off,|d|d
                .child(note("Для всех аккаунтов. Может переопределить графику из пресета."))
                .child(crate::controls::fold(self.show_mode,div().flex().child(crate::controls::disclosure("opt-list",format!("Команды режима · {}",mode.commands_for(models.is_some()).count()),self.show_mode,true)
                    .on_click(cx.listener(|editor,_,_,cx|{editor.show_mode = !editor.show_mode;cx.notify();}))),
                    div().rounded_md().bg(rgb(0x0e0e0e)).p_3().text_xs()
                    .children(mode.commands_for(models.is_some()).map(|(key,value)|div().child(format!("{key} {value}")))))))
    }

    fn effects_panel(&self, cx: &Context<Self>) -> Div {
        let on = self.session.minimal_effects();
        let ready = !self.busy && self.input.is_none() && self.session.loaded();
        let changed = self.session.effects_changed();
        let state = match (changed, on) {
            (true, true) => "Включится после сохранения",
            (true, false) => "Удалится из файла после сохранения",
            (false, true) => "Включено в autoexec.cfg",
            (false, false) if !self.session.loaded() => "Для включения нужна установленная Dota 2",
            _ => "Выключено",
        };
        div().flex().flex_col().gap_2().py_3()
            .child(div().flex().items_center().justify_between().flex_wrap().gap_2()
                .child(crate::capture::heading("settings","Минимум эффектов").text_base().child(help("effects-help","Отключает свет от частиц, кровь и останки. Выключите, чтобы настроить их вручную. Dota может запомнить прежние значения.")))
                .child(crate::controls::toggle("effects-toggle",on,ready)
                    .on_click(cx.listener(move |editor,_,_,cx|if ready {editor.session.toggle_effects();cx.notify();}))))
            .child(div().text_xs().text_color(rgb(if changed{0xeec47c}else if on{0x8ed6ad}else{0xaaaaaa})).child(state))
            .child(crate::controls::fold(self.show_commands,div().flex().child(crate::controls::disclosure("effects-list",format!("Команды эффектов · {}",domain::settings::MINIMAL_EFFECTS.len()),self.show_commands,true)
                    .on_click(cx.listener(|editor,_,_,cx|{editor.show_commands = !editor.show_commands;cx.notify();}))),
                    div().rounded_md().bg(rgb(0x0e0e0e)).p_3().text_xs()
                .children(domain::settings::MINIMAL_EFFECTS.iter().map(|(key,value)|div().child(format!("{key} {value}"))))))
    }

    fn navigate(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == Tab::Home {
            self.read_status(cx);
        }
        self.tab = tab;
        self.filtered = false;
        if (tab == Tab::Steam && !self.steam.loaded)
            || (tab == Tab::Transfer && !self.transfer.loaded)
        {
            self.steam_action(steam::Action::Scan, cx);
        }
        if tab == Tab::Video && self.video.changes().is_empty() {
            self.run_video(false, cx);
        }
        cx.notify();
    }

    fn read_status(&mut self, cx: &mut Context<Self>) {
        let video = self.video_store;
        let steam = self.steam.store;
        let job = cx
            .background_executor()
            .spawn(async move { ((video.scan)(), (steam.scan)()) });
        self.summary_task = Some(cx.spawn(async move |view, cx| {
            let (files, accounts) = job.await;
            let _ = view.update(cx, |v, cx| {
                v.graphics = match files {
                    Err(_) => "Ошибка чтения",
                    Ok(files) => match crate::optimization::profile(&files) {
                        None if files.is_empty() => "Нет video.txt",
                        None => "Выберите аккаунт",
                        Some(f) => match &f.config {
                            Ok(cfg) => cfg.matching_preset().map_or("Свои настройки", Preset::name),
                            Err(_) => "Ошибка чтения",
                        },
                    },
                };
                v.accounts = accounts.as_ref().map_or_else(
                    |_| "Ошибка чтения".into(),
                    |a| format!("Аккаунтов · {}", a.len()),
                );
                v.launch = match accounts {
                    Err(_) => "Ошибка чтения",
                    Ok(list) if list.is_empty() => "Нет аккаунтов",
                    Ok(list) => match list.as_slice() {
                        [one] => Some(one),
                        _ => list.iter().find(|a| a.profile.recent),
                    }
                    .map_or("Выберите аккаунт", |a| {
                        match &a.launch {
                            Err(_) => "Ошибка чтения",
                            Ok(line) => {
                                let flags = application::steam::tokens(line);
                                if flags.contains(&"-vulkan") {
                                    "Vulkan"
                                } else if flags.contains(&"-dx11") {
                                    "DirectX 11"
                                } else if flags.contains(&"-novid") {
                                    "Без заставки"
                                } else if line.trim().is_empty() {
                                    "По умолчанию"
                                } else {
                                    "Свои параметры"
                                }
                            }
                        }
                    }),
                };
                cx.notify();
            });
        }));
    }

    fn home(&self, compact: bool, cx: &Context<Self>) -> Stateful<Div> {
        use crate::overview::muted;
        let ready = !self.busy;
        let interface = self.session.interface_count();
        let sections = [
            (
                "Производительность",
                Tab::Video,
                "monitor",
                "Графика",
                self.graphics,
                self.video.changes().len(),
            ),
            (
                "",
                Tab::Editor,
                "activity",
                "Оптимизация",
                if self.session.loaded() {
                    self.session.optimization().label()
                } else {
                    "—"
                },
                self.session.count() - interface,
            ),
            (
                "",
                Tab::Steam,
                "gear",
                "Параметры запуска",
                self.launch,
                usize::from(self.steam.dirty()),
            ),
            (
                "Персонализация",
                Tab::Interface,
                "palette",
                "Интерфейс и игра",
                "",
                interface,
            ),
            (
                "Управление",
                Tab::Transfer,
                "compare",
                "Перенос настроек",
                self.accounts.as_str(),
                0,
            ),
        ];
        div()
            .id("dota-start")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_2xl().child("Настройки Dota"))
                    .when(self.failed || self.busy, |body| {
                        body.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .items_center()
                                .p_3()
                                .rounded_lg()
                                .bg(rgb(0x211e17))
                                .child(
                                    div()
                                        .min_w_0()
                                        .when(!compact, |d| d.flex_1())
                                        .text_color(rgb(0xeec47c))
                                        .child(if self.busy {
                                            "Ищем Dota 2…".into()
                                        } else {
                                            self.message.clone()
                                        }),
                                )
                                .when(ready, |d| {
                                    d.child(
                                        button(
                                            "home-refresh".into(),
                                            "Повторить поиск".into(),
                                            false,
                                            true,
                                        )
                                        .on_click(
                                            cx.listener(|editor, _, _, cx| editor.run(false, cx)),
                                        ),
                                    )
                                }),
                        )
                    })
                    .children(
                        sections
                            .into_iter()
                            .map(|(group, tab, icon, name, hint, dirty)| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .when(!group.is_empty(), |d| d.child(muted(group).mt_2()))
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("dota-{tab:?}")))
                                            .flex()
                                            .flex_none()
                                            .gap_3()
                                            .items_center()
                                            .rounded_lg()
                                            .p_4()
                                            .bg(rgb(0x171717))
                                            .when(ready, |d| {
                                                d.cursor_pointer().hover(|d| d.bg(rgb(0x242424)))
                                            })
                                            .child(
                                                div()
                                                    .rounded_lg()
                                                    .bg(rgb(0x2a2a2a))
                                                    .p_3()
                                                    .flex_none()
                                                    .child(
                                                        svg()
                                                            .path(icon)
                                                            .size_5()
                                                            .text_color(rgb(0xe0e0e0)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_base()
                                                            .child(name),
                                                    )
                                                    .when(dirty > 0, |d| {
                                                        d.child(
                                                            div()
                                                                .mt_2()
                                                                .text_xs()
                                                                .text_color(rgb(0xeec47c))
                                                                .child(format!(
                                                                    "Правок в черновике · {dirty}"
                                                                )),
                                                        )
                                                    }),
                                            )
                                            .when(tab != Tab::Interface, |d| {
                                                d.child(muted(hint.to_owned()))
                                            })
                                            .when(tab == Tab::Interface, |d| {
                                                d.children(self.team_colors().map(|color| {
                                                    div().size_4().rounded_full().bg(rgb(color))
                                                }))
                                            })
                                            .child(
                                                svg()
                                                    .path("right")
                                                    .size_5()
                                                    .text_color(rgb(0xaaaaaa)),
                                            )
                                            .on_click(cx.listener(move |editor, _, _, cx| {
                                                if ready {
                                                    editor.navigate(tab, cx)
                                                }
                                            })),
                                    )
                            }),
                    ),
            )
    }
}

fn panel() -> Div {
    div()
        .flex_none()
        .rounded_lg()
        .bg(rgb(0x151515))
        .px_4()
        .pb_1()
}

fn title(name: &'static str, count: usize) -> Div {
    div()
        .py_3()
        .flex()
        .gap_2()
        .items_center()
        .child(crate::capture::heading("settings", name).text_base())
        .child(
            div()
                .text_xs()
                .rounded_md()
                .px_2()
                .py_1()
                .bg(rgb(0x262626))
                .text_color(rgb(0xbcbcbc))
                .child(count.to_string()),
        )
}

pub(super) fn help(id: &'static str, text: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size_5()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .hover(|d| d.bg(rgb(0x383838)))
        .child(svg().path("help").size_4().text_color(rgb(0xbcbcbc)))
        .tooltip(crate::controls::tip(text))
}

fn note(text: &'static str) -> Div {
    div().text_xs().text_color(rgb(0xaaaaaa)).pb_2().child(text)
}

pub(super) fn button(id: String, label: String, active: bool, enabled: bool) -> Stateful<Div> {
    let icon = match id.as_str() {
        "history-back" | "steam-back" | "steam-cancel" => Some("left"),
        "steam-rescan" | "transfer-refresh" => Some("refresh"),
        "save" | "launch-save" => Some("save"),
        "launch-game" | "new-run" => Some("play"),
        "launch-copy" => Some("copy"),
        "reset" | "launch-reset" | "video-restore" => Some("undo"),
        _ => None,
    };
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
        .when_some(icon, |d, path| {
            d.flex().gap_2().items_center().justify_center().child(
                svg().path(path).size_4().flex_none().text_color(if active {
                    black()
                } else {
                    rgb(0xcccccc).into()
                }),
            )
        })
        .child(label)
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_inputs(window, cx);
        self.sync_colors(window, cx);
        let compact = window.viewport_size().width < px(940.);
        if matches!(self.tab, Tab::Steam | Tab::Transfer) {
            return self.steam_page(cx);
        }
        if self.tab == Tab::Home {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .text_sm()
                .child(self.home(compact, cx));
        }
        let ready = self.input.is_none() && !self.busy;
        let video = self.tab == Tab::Video;
        let auto_count = self.session.count();
        let video_count = self.video.changes().len();
        let count = if video { video_count } else { auto_count };
        let can_reset = ready && count > 0;
        let can_save = can_reset && (video || self.session.can_save());
        let can_search = ready && (!video || count == 0);
        if count == 0 {
            self.filtered = false;
        }
        let (message, failed) = if video {
            self.video_status()
        } else {
            (self.message.as_str(), self.failed)
        };

        let preset = self.preset;
        let preview = video
            && !self.manual_video
            && !self.filtered
            && self.video.current().is_some_and(|f| f.config.is_ok());
        let differs = preview
            && self
                .video
                .preset_preview(preset)
                .any(|entry| entry.differs());
        let direct = preview && count == 0 && differs;
        let can_save = can_save || (ready && direct);
        let subtitle = if count > 0 {
            let section = if video {
                "Графика"
            } else if self.session.interface_count() == 0 {
                "Оптимизация"
            } else if self.session.interface_count() == count {
                "Интерфейс и игра"
            } else {
                "Оптимизация и интерфейс"
            };
            format!("{section} · Несохранённых правок: {count}")
        } else {
            match self.tab {
                Tab::Video if direct => format!("Графика · Выбран пресет «{}»", preset.name()),
                Tab::Video if preview => format!("Графика · {}", preset.name()),
                Tab::Video if self.manual_video => "Графика · Вручную".into(),
                Tab::Video => "Графика".into(),
                Tab::Interface => "Интерфейс и игра".into(),
                _ => format!("Оптимизация · {}", self.session.optimization().label()),
            }
        };
        let footer = if video {
            "Перед сохранением закройте Dota 2. Копия video.txt сохраняется рядом с оригиналом под именем video.txt.kadroskop.*.bak. Применение настроек проверьте в игре."
        } else {
            "Перед сохранением Кадроскоп создаёт резервную копию существующего autoexec.cfg. Применение настроек нужно проверить в игре."
        };
        let actions = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(
                div()
                    .when(compact, |d| d.w_full())
                    .when(!compact, |d| d.flex_1())
                    .child(
                        div()
                            .text_2xl()
                            .child(crate::sidebar::Section::Config.label()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .mt_1()
                            .text_color(rgb(if count > 0 { 0xeec47c } else { 0xaaaaaa }))
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .id("refresh")
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .p_2()
                    .bg(rgb(0x202020))
                    .when(can_search, |d| {
                        d.cursor_pointer().hover(|d| d.bg(rgb(0x333333)))
                    })
                    .when(!can_search, |d| d.opacity(0.45))
                    .tooltip(crate::controls::tip("Обновить настройки из файлов Dota 2"))
                    .child(svg().path("refresh").size_5().text_color(rgb(0xcccccc)))
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        if can_search {
                            if video {
                                editor.run_video(false, cx)
                            } else {
                                editor.run(false, cx)
                            }
                        }
                    })),
            )
            .when(count > 0, |row| {
                row.child(
                    button("reset".into(), "Отменить правки".into(), false, can_reset)
                        .px_3()
                        .on_click(cx.listener(move |editor, _, _, cx| {
                            if can_reset {
                                if video {
                                    editor.video.reset();
                                } else {
                                    editor.session.reset();
                                }
                                cx.notify();
                            }
                        })),
                )
            })
            .child(
                button("save".into(), "Сохранить".into(), true, can_save)
                    .tooltip(crate::controls::tip(footer))
                    .px_4()
                    .font_weight(FontWeight::MEDIUM)
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        if can_save {
                            if video {
                                if direct {
                                    editor.video.apply_preset(preset);
                                    editor.show_preset = false;
                                }
                                editor.run_video(true, cx)
                            } else {
                                editor.run(true, cx)
                            }
                        }
                    })),
            );
        let status = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .rounded_lg()
            .bg(rgb(0x151515))
            .px_4()
            .py_2()
            .when(compact, |d| d.flex_wrap())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .when(compact, |d| d.w_full())
                    .when(!compact, |d| d.flex_1())
                    .when(self.busy, |d| d.child(crate::skeleton(0.65, 16.)))
                    .when(!self.busy, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .size(px(7.))
                                .rounded_full()
                                .bg(rgb(if failed { 0xeec47c } else { 0x8ed6ad })),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .text_color(rgb(0xcccccc))
                                .child(message.to_owned()),
                        )
                    }),
            );
        let editable = SETTINGS
            .iter()
            .filter(|s| s.availability == Availability::Standard);

        let sections = [
            (Tab::Home, "Все настройки", 0),
            (Tab::Video, "Графика", video_count),
            (
                Tab::Editor,
                "Оптимизация",
                auto_count - self.session.interface_count(),
            ),
            (
                Tab::Interface,
                "Интерфейс и игра",
                self.session.interface_count(),
            ),
        ];
        let tabs = div()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .when(compact, |d| d.flex_col().items_start())
            .child(
                gpui_component::tab::TabBar::new("settings-tabs")
                    .pill()
                    .when(compact, |d| d.w_full())
                    .menu(compact || count > 0)
                    .when(!compact, |d| d.flex_1().min_w_0())
                    .selected_index(
                        sections
                            .iter()
                            .position(|(t, _, _)| *t == self.tab)
                            .unwrap_or_default(),
                    )
                    .children(sections.map(|(_, name, dirty)| {
                        gpui_component::tab::Tab::new()
                            .label(if dirty > 0 {
                                format!("{name} · {dirty}")
                            } else {
                                name.to_string()
                            })
                            .disabled(!ready)
                    }))
                    .on_click(cx.listener(move |editor, &ix: &usize, _, cx| {
                        if ready {
                            editor.navigate(sections[ix].0, cx);
                        }
                    })),
            )
            .when(count > 0, |d| {
                d.child(
                    button(
                        "filter-changes".into(),
                        if self.filtered {
                            "Показать всё".into()
                        } else {
                            format!("Только правки · {count}")
                        },
                        self.filtered,
                        ready,
                    )
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        if ready {
                            editor.filtered = !editor.filtered;
                            cx.notify();
                        }
                    })),
                )
            });
        let content = match self.tab {
            Tab::Home | Tab::Steam | Tab::Transfer => unreachable!(),
            Tab::Video => self.video_content(compact, cx),
            _ if self.filtered => panel()
                .child(title("Несохранённые изменения", count))
                .when(
                    domain::settings::TEAM_COLORS
                        .iter()
                        .any(|(k, _)| self.session.changed(k)),
                    |d| d.child(self.colors_panel(cx)),
                )
                .when(self.session.optimization_changed(), |d| {
                    d.child(self.optimization_panel(cx))
                })
                .when(self.session.effects_changed(), |d| {
                    d.child(self.effects_panel(cx))
                })
                .children(
                    SETTINGS
                        .iter()
                        .filter(|s| {
                            s.editable()
                                && self.session.changed(s.key)
                                && !domain::settings::TEAM_COLORS
                                    .iter()
                                    .any(|(k, _)| *k == s.key)
                        })
                        .map(|s| {
                            if s.availability == Availability::Command {
                                self.portrait_panel(cx).into_any_element()
                            } else {
                                self.row(s, compact, cx).into_any_element()
                            }
                        }),
                ),
            Tab::Editor | Tab::Interface => {
                let mut body=div().flex().flex_col().gap_3()
                    .child(div().flex().gap_3().items_center().flex_wrap()
                        .child(div().flex_1().flex().gap_2().items_center().text_xs().text_color(rgb(0xaaaaaa)).child("Как в игре").child(help("default-help","«Как в игре» удаляет команду Кадроскопа. Сохраните изменения и перезапустите Dota 2.")))
                        .child(button("show-keys".into(),if self.show_keys {"Скрыть команды"}else{"Показать команды"}.into(),false,true)
                            .on_click(cx.listener(|editor,_,_,cx|{editor.show_keys = !editor.show_keys;cx.notify();}))));
                body = if self.tab == Tab::Editor {
                    body.child(panel().child(self.optimization_panel(cx)))
                } else {
                    body.child(self.colors_panel(cx))
                        .child(panel().child(self.effects_panel(cx)))
                };
                for section in [
                    "Частота кадров",
                    "Камера и эффекты",
                    "Свет, кровь и останки",
                    "Управление и консоль",
                ] {
                    if (section == "Частота кадров") != (self.tab == Tab::Editor) {
                        continue;
                    }
                    let rows = editable.clone().filter(|s| {
                        let group = match s.key {
                            "fps_max" | "fps_max_ui" => "Частота кадров",
                            "dota_screen_shake"
                            | "dota_hud_reduced_flash"
                            | "dota_camera_deatheffect"
                            | "dota_health_bar_hurt_effect"
                            | "cl_ragdoll_limit" => "Камера и эффекты",
                            key if domain::settings::effect_override(key).is_some() => {
                                "Свет, кровь и останки"
                            }
                            _ => "Управление и консоль",
                        };
                        group == section
                    });
                    if section == "Свет, кровь и останки" && self.session.minimal_effects()
                    {
                        continue;
                    }
                    body = body.child(
                        panel()
                            .child(title(section, rows.clone().count()))
                            .children(rows.map(|s| self.row(s, compact, cx))),
                    );
                    if section == "Частота кадров" {
                        body = body.child(self.portrait_panel(cx));
                    }
                }
                body
            }
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_h_0()
            .text_sm()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(actions)
            .child(tabs)
            .when(
                self.busy || (!message.is_empty() && (failed || count == 0)),
                |d| d.child(status),
            )
            .child(
                div()
                    .id(SharedString::from(format!(
                        "settings-{:?}-{}-{}",
                        self.tab,
                        self.filtered,
                        video && self.manual_video
                    )))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content),
            )
    }
}
