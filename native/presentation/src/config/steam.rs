use super::{Editor, Tab, button};
use crate::overview::{card, muted};
use application::steam::*;
use gpui::{prelude::*, *};

pub(super) fn profile_card(profile: &Profile, active: bool) -> Div {
    let name = if profile.name.is_empty() {
        "Игрок Steam"
    } else {
        &profile.name
    };
    let initials: String = name
        .split_whitespace()
        .filter_map(|s| s.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    let fallback = move || {
        div()
            .size_10()
            .rounded_lg()
            .bg(rgb(0x375850))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(0xd3ffef))
            .child(initials.clone())
            .into_any_element()
    };
    let avatar = if let Some(path) = &profile.avatar {
        img(path.clone())
            .size_10()
            .rounded_lg()
            .with_fallback(fallback)
            .into_any_element()
    } else {
        fallback()
    };
    div()
        .flex()
        .items_center()
        .gap_3()
        .w(px(248.))
        .max_w_full()
        .p_3()
        .rounded_lg()
        .border_1()
        .bg(rgb(if active { 0x18312b } else { 0x202020 }))
        .border_color(rgb(if active { 0x509a84 } else { 0x303030 }))
        .child(div().flex_none().child(avatar))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(name.to_owned()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0xb3b6ba))
                        .child(format!("ID {}", profile.steam_id)),
                )
                .when(profile.recent, |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x91ddc1))
                            .child("Последний вход"),
                    )
                }),
        )
}
pub(super) enum Action {
    Scan,
    SaveLaunch(bool),
    Play,
    Preview,
    Apply,
}
pub(super) struct State {
    pub(super) store: Store,
    pub loaded: bool,
    running: bool,
    show_line: bool,
    launching: bool,
    accounts: Vec<Account>,
    from: usize,
    to: Option<usize>,
    line: String,
    files: Vec<usize>,
    preview: Option<Preview>,
}
impl State {
    pub fn new(store: Store) -> Self {
        Self {
            store,
            loaded: false,
            running: false,
            show_line: false,
            launching: false,
            accounts: vec![],
            from: 0,
            to: None,
            line: String::new(),
            files: vec![],
            preview: None,
        }
    }
    fn select(&mut self, i: usize) {
        self.from = i;
        self.to = None;
        self.files.clear();
        self.line = self
            .accounts
            .get(i)
            .and_then(|a| a.launch.as_ref().ok())
            .cloned()
            .unwrap_or_default();
        self.invalidate();
    }
    fn invalidate(&mut self) {
        self.preview = None;
    }
    pub fn dirty(&self) -> bool {
        self.accounts
            .get(self.from)
            .and_then(|a| a.launch.as_ref().ok())
            .is_some_and(|s| s != &self.line)
    }
}
impl Editor {
    fn active_steam_state(&mut self) -> &mut State {
        if self.tab == Tab::Transfer {
            &mut self.transfer
        } else {
            &mut self.steam
        }
    }
    pub(super) fn steam_action(&mut self, action: Action, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let copying = self.tab == Tab::Transfer;
        let s = if copying {
            &mut self.transfer
        } else {
            &mut self.steam
        };
        let dirty = s.dirty();
        let exit = s.running;
        s.launching = matches!(action, Action::Play);
        let store = s.store;
        let from = s.accounts.get(s.from).cloned();
        let to = s.to.and_then(|i| s.accounts.get(i)).cloned();
        let files = s.files.clone();
        let line = s.line.clone();
        let plan = s.preview.take();
        self.busy = true;
        let job = cx.background_executor().spawn(async move {
            let result = match action {
                Action::Scan => (store.scan)().map(|list| (Some(list), None, String::new())),
                Action::Play => {
                    (store.play)(from.as_ref().unwrap(), dirty.then_some(line.as_str()), exit)
                        .map(|msg| (None, None, msg))
                }
                Action::SaveLaunch(exit) => {
                    (store.save_launch)(from.as_ref().unwrap(), &line, exit)
                        .map(|msg| (None, None, format!("Параметры запуска сохранены. {msg}")))
                }
                Action::Preview => {
                    (store.transfer)(from.as_ref().unwrap(), to.as_ref().unwrap(), &files)
                        .map(|p| (None, Some(p), String::new()))
                }
                Action::Apply => plan.unwrap().apply().map(|msg| (None, None, msg)),
            };
            (result, !copying && (store.running)().unwrap_or(false))
        });
        cx.spawn(async move |view, cx| {
            let (result, running) = job.await;
            let _ = view.update(cx, |editor, cx| {
                editor.busy = false;
                let s = if copying {
                    &mut editor.transfer
                } else {
                    &mut editor.steam
                };
                s.launching = false;
                s.loaded = true;
                s.running = running;
                match result {
                    Err(e) => cx.emit(crate::feedback::Notice(Err(e.to_string()))),
                    Ok((list, preview, msg)) => {
                        if let Some(list) = list {
                            s.accounts = list;
                            s.select(0);
                        } else if preview.is_none() {
                            if !copying {
                                s.accounts[s.from].launch = Ok(s.line.clone());
                            } else {
                                let target = s.to.unwrap();
                                for i in &s.files {
                                    if !s.accounts[target].files.contains(i) {
                                        s.accounts[target].files.push(*i);
                                    }
                                }
                                s.files.clear();
                            }
                        }
                        s.preview = preview;
                        if !msg.is_empty() {
                            cx.emit(crate::feedback::Notice(Ok(msg)));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn steam_page(&self, cx: &Context<Self>) -> Div {
        let copying = self.tab == Tab::Transfer;
        let s = if copying { &self.transfer } else { &self.steam };
        let ready = !self.busy;
        let refresh = ready && !s.dirty();
        let dirty = !copying && s.dirty();
        let exit = s.running;
        let save = ready && dirty;
        let top = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(
                button("steam-back".into(), "Все настройки".into(), false, ready).on_click(
                    cx.listener(move |v, _, _, cx| {
                        if ready {
                            v.active_steam_state().invalidate();
                            v.navigate(Tab::Home, cx)
                        }
                    }),
                ),
            )
            .child(
                button(
                    "steam-rescan".into(),
                    if copying {
                        "Обновить аккаунты"
                    } else {
                        "Обновить"
                    }
                    .into(),
                    false,
                    refresh,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    if refresh {
                        v.steam_action(Action::Scan, cx)
                    }
                })),
            )
            .when(!copying, |d| {
                d.child(div().flex_1())
                    .when(dirty, |d| {
                        d.child(
                            button(
                                "launch-reset".into(),
                                "Отменить правки".into(),
                                false,
                                ready,
                            )
                            .on_click(cx.listener(
                                move |v, _, _, cx| {
                                    if ready {
                                        v.steam.select(v.steam.from);
                                        cx.notify();
                                    }
                                },
                            )),
                        )
                    })
                    .child(
                        button(
                            "launch-save".into(),
                            if dirty && !ready {
                                if exit {
                                    "Перезапускаем Steam…"
                                } else {
                                    "Сохраняем…"
                                }
                            } else if exit {
                                "Сохранить и перезапустить Steam"
                            } else {
                                "Сохранить в Steam"
                            }
                            .into(),
                            save,
                            save,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if save {
                                v.steam_action(Action::SaveLaunch(exit), cx)
                            }
                        })),
                    )
            });
        let mut body = div().flex().flex_col().gap_3();
        if self.busy {
            body = body.child(crate::controls::waiting(if s.launching {
                "Запускаем Dota 2…"
            } else {
                "Проверяем файлы…"
            }));
        }

        let pick = |target: bool| {
            div().flex().flex_wrap().gap_2().children(
                s.accounts
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !target || *i != s.from)
                    .map(|(i, a)| {
                        let enabled = ready && (target || !s.dirty());
                        profile_card(
                            &a.profile,
                            if target { s.to == Some(i) } else { s.from == i },
                        )
                        .id(SharedString::from(format!("account-{target}-{i}")))
                        .when(enabled, |d| {
                            d.cursor_pointer().hover(|h| h.border_color(rgb(0x91ddc1)))
                        })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if enabled {
                                if target {
                                    v.transfer.to = Some(i);
                                    v.active_steam_state().invalidate();
                                } else if v.active_steam_state().from != i {
                                    v.active_steam_state().select(i);
                                }
                                cx.notify();
                            }
                        }))
                    }),
            )
        };
        if let Some(a) = s.accounts.get(s.from) {
            if !copying {
                body = body.child(card().child(muted("Аккаунт Steam")).child(pick(false)));
            } else {
                let route = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(profile_card(&a.profile, false))
                    .child(svg().path("right").size_5().text_color(rgb(0x88d9bd)))
                    .child(match s.to.and_then(|i| s.accounts.get(i)) {
                        Some(t) => profile_card(&t.profile, true),
                        None => div().p_3().child(muted("Выберите получателя")),
                    });
                body=body.child(card()
                    .child(crate::capture::heading("compare",if s.preview.is_some(){"Направление переноса"}else{"1. Выберите аккаунты"}))
                    .when(s.preview.is_some() || s.accounts.len()<2,|d|d.child(route))
                    .when(s.preview.is_none() && s.accounts.len()>1,|d|d
                        .child(muted("Откуда копировать")).child(pick(false))
                        .child(muted("Куда перенести")).child(pick(true)))
                    .child(muted("Исходный аккаунт останется без изменений. У получателя заменятся только выбранные файлы с отличиями.")));
            }
            if let Some(plan) = &s.preview {
                let summary = plan.summary();
                body=body.child(card()
                    .child(crate::capture::heading("settings","3. Проверьте перенос"))
                    .children(summary.lines().enumerate().map(|(i,line)|{
                        let color = if line.starts_with("Заменить") {0xeec47c} else if line.starts_with("Создать"){0x88d9bd}else{0xeeeeee};
                        div().when(i==0,|d|d.text_lg()).text_color(rgb(color)).child(line.to_owned())
                    }))
                    .child(muted("Закройте Dota 2 и полностью выйдите из Steam. Перед записью создадим резервную копию. Steam Cloud может предложить выбор версии."))
                    .child(div().flex().flex_wrap().gap_2()
                        .child(button("steam-apply".into(),"Перенести настройки".into(),true,ready).on_click(cx.listener(move|v,_,_,cx|if ready{v.steam_action(Action::Apply,cx)})))
                        .child(button("steam-cancel".into(),"Назад".into(),false,ready).on_click(cx.listener(move|v,_,_,cx|if ready{v.active_steam_state().invalidate();cx.notify();})))));
            } else if copying {
                if s.accounts.len() < 2 {
                    body=body.child(card().bg(rgb(0x172320))
                        .child(div().text_base().child("Найден один аккаунт Steam"))
                        .child(muted("Чтобы второй аккаунт появился в списке, выполните три шага на этом компьютере."))
                        .children(["Войдите в Steam под вторым аккаунтом.","Запустите Dota 2 и дождитесь главного меню.","Закройте игру и нажмите «Обновить аккаунты»."].into_iter().enumerate().map(|(i,line)|
                            div().flex().items_center().gap_3()
                                .child(div().text_color(rgb(0x88d9bd)).child(format!("0{}",i+1)))
                                .child(line)))
                        .child(div().flex().child(button("transfer-refresh".into(),"Обновить аккаунты".into(),true,ready)
                            .on_click(cx.listener(move|v,_,_,cx|if ready{v.steam_action(Action::Scan,cx)})))));
                }
                let target = s.to.and_then(|i| s.accounts.get(i));
                let enabled = ready && target.is_some();
                let all = !a.files.is_empty() && s.files.len() == a.files.len();
                let blocked = !self.video.changes().is_empty();
                let can = enabled && !blocked && !s.files.is_empty();
                body=body.child(card()
                    .child(crate::capture::heading("settings",if s.accounts.len()<2 {"Что доступно для переноса"}else{"2. Что перенести"}))
                    .when(a.files.is_empty(),|d|d.child(muted("У исходного аккаунта нет доступных файлов. Запустите Dota 2 под этим аккаунтом и обновите список.")))
                    .when(!a.files.is_empty() && target.is_none(),|d|d.child(muted("Выбор файлов станет доступен после выбора получателя.")))
                    .when(target.is_some() && !a.files.is_empty(),|d|d.child(div().flex().items_center().justify_between()
                        .child(muted(format!("Выбрано {} из {}",s.files.len(),a.files.len())))
                        .child(button("transfer-all".into(),if all {"Снять выбор"}else{"Выбрать всё"}.into(),false,ready)
                            .on_click(cx.listener(move|v,_,_,cx|if ready{
                                let state=&mut v.transfer;
                                state.files=if all {vec![]}else{state.accounts[state.from].files.clone()};
                                state.invalidate();cx.notify();
                            })))))
                    .children(a.files.iter().map(|&i|{
                        let checked=s.files.contains(&i);
                        div().id(SharedString::from(format!("copy-file-{i}"))).flex().items_center().gap_3().p_3().rounded_md()
                            .bg(rgb(if checked{0x1a332b}else{0x202020}))
                            .when(enabled,|d|d.cursor_pointer().hover(|h|h.bg(rgb(if checked{0x234238}else{0x292929}))))
                            .when(target.is_some(),|d|d.child(svg().path(if checked{"checked"}else{"unchecked"}).size_4().text_color(rgb(if checked{0x88d9bd}else{0xaaaaaa}))))
                            .child(div().flex_1().min_w_0().child(FILES[i].0))
                            .when_some(target,|d,t|d.child(muted(if t.files.contains(&i){"Уже есть"}else{"Новый файл"})))
                            .on_click(cx.listener(move|v,_,_,cx|if enabled{
                                if checked{v.transfer.files.retain(|n|*n!=i);}else{v.transfer.files.push(i);}
                                v.transfer.invalidate();cx.notify();
                            }))
                    }))
                    .when(target.is_some(),|d|d.child(muted(if blocked{"Сначала сохраните или отмените правки графики."}else{"На следующем шаге покажем только отличия. До подтверждения файлы не изменятся."}))
                        .child(div().flex().child(self.preview_button(can,cx)))));
            } else if let Ok(original) = &a.launch {
                let dirty = s.dirty();
                let args = tokens(&s.line);
                let wrapper = args.contains(&"%command%");
                #[cfg(target_os = "linux")]
                let flatpak = a
                    .path
                    .components()
                    .any(|c| c.as_os_str() == "com.valvesoftware.Steam");
                #[cfg(target_os = "linux")]
                let next_mango = mango_toggle(&s.line, flatpak);
                #[cfg(target_os = "linux")]
                let mango = wrapper && next_mango.is_some();
                #[cfg(target_os = "linux")]
                let wrapper = wrapper && !mango;
                let enabled = ready && !wrapper;
                let copy = s.line.clone();
                let display = |line: &str| {
                    if line.is_empty() {
                        "Без дополнительных параметров".to_owned()
                    } else {
                        line.to_owned()
                    }
                };
                let group = |title: &'static str, hint: &'static str, flags: &[&'static str]| {
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .font_weight(FontWeight::MEDIUM)
                                .child(title)
                                .child(super::help(title, hint)),
                        )
                        .children(flags.iter().copied().map(|flag| {
                            let active = args.iter().any(|a| a.eq_ignore_ascii_case(flag));
                            let label = FLAGS.iter().find(|(k, _)| *k == flag).unwrap().1;
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .py_1()
                                .child(div().flex_1().min_w_0().child(label))
                                .child(muted(flag))
                                .child(
                                    crate::controls::toggle(
                                        SharedString::from(format!("launch-{flag}")),
                                        active,
                                        enabled,
                                    )
                                    .on_click(cx.listener(
                                        move |v, _, _, cx| {
                                            if enabled {
                                                v.steam.line = toggle(&v.steam.line, flag);
                                                v.steam.invalidate();
                                                cx.notify();
                                            }
                                        },
                                    )),
                                )
                        }))
                };
                let graphics: &[&str] =
                    if cfg!(windows) || args.iter().any(|a| a.eq_ignore_ascii_case("-dx11")) {
                        &["-vulkan", "-dx11"]
                    } else {
                        &["-vulkan"]
                    };
                let details = analysis(&s.line);
                let play_label = if !dirty {
                    "Запустить Dota 2"
                } else {
                    "Сохранить и запустить Dota 2"
                };
                body = body.child(card().child(crate::controls::fold(s.show_line,div().flex().flex_col().gap_3()
                    .child(div().flex().flex_wrap().gap_2().items_center().justify_between()
                        .child(button("launch-game".into(),play_label.into(),true,ready)
                            .on_click(cx.listener(move|v,_,_,cx|if ready {v.steam_action(Action::Play,cx)})))
                        .child(crate::controls::disclosure("launch-details","Строка запуска",s.show_line,ready)
                            .on_click(cx.listener(move|v,_,_,cx|if ready{v.steam.show_line= !v.steam.show_line;cx.notify();}))))
                    .child(muted(if dirty && exit {"Steam перезапустится для сохранения параметров. Затем откроется игра."}
                        else if dirty {"Параметры сохранятся перед запуском игры."}
                        else {"Steam откроет игру с сохранёнными параметрами."}))
                    .when(!a.profile.recent,|d|d.child(muted("Игра откроется в текущем аккаунте Steam. Выбор профиля здесь не переключает аккаунт.").text_color(rgb(0xeec47c))))
                    .when(wrapper,|d|d.child(muted("Нестандартную строку запуска можно изменить в свойствах игры в Steam.")))
                    ,div().flex().flex_col().gap_2().rounded_md().p_3().bg(rgb(0x0d0d0d))
                        .child(muted(format!("В Steam сейчас · {}",display(original))))
                        .when(dirty,|d|d.child(format!("После сохранения · {}",display(&s.line))))
                        .when(!s.line.is_empty(),|d|d.child(div().flex().child(button("launch-copy".into(),"Скопировать строку".into(),false,ready)
                            .on_click(cx.listener(move|_,_,window,cx|if ready{cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));crate::feedback::notify(Ok("Строка скопирована".into()),window,cx);}))))))));
                #[cfg(target_os = "linux")]
                if s.show_line
                    && let Some(line) = next_mango
                {
                    body=body.child(card()
                        .child(div().flex().flex_wrap().gap_2().items_center().justify_between()
                            .child(div().text_base().child("Покадровая запись · MangoHud"))
                            .child(button("mango-toggle".into(),if mango{"Выключить"}else{"Включить"}.into(),mango,ready)
                                .on_click(cx.listener(move|v,_,_,cx|if ready{
                                    v.steam.line=line.clone();v.steam.invalidate();cx.notify();
                                }))))
                        .child(muted("Позволяет измерить FPS и найти подвисания в игре. Требуется установленный MangoHud.")));
                }
                body = body
                    .child(card()
                        .child(group("При запуске","Заставку и консоль можно настраивать независимо.", &["-novid","-console"]))
                        .child(group("Режим экрана","Выбор одного режима отключит другой. Выключите оба, чтобы оставить выбор за игрой.", &["-windowed","-fullscreen"]))
                        .child(group("Графический API",if graphics.len()==1 {"Если Vulkan выключен здесь, игра сама выбирает API."} else {"Выберите один API или выключите оба параметра для автоматического выбора."},graphics)))
                    .when(!details.is_empty(), |d| d.child(card()
                        .child(div().text_base().child(if dirty {"Разбор новых параметров запуска"} else {"Разбор параметров запуска"}))
                        .children(details.into_iter().map(|line| {
                            let warning = line.starts_with("Конфликт") || line.starts_with("Повтор");
                            div().text_color(rgb(if warning {0xeec47c} else {0xaaaaaa})).child(line)
                        }))));
            } else if let Err(e) = &a.launch {
                body = body.child(muted(e.clone()));
            }
        } else if ready {
            body = body.child(muted(
                if copying {"Локальные аккаунты не найдены. Войдите в Steam на этом ПК и нажмите «Обновить аккаунты»."} else {"Профили Steam не найдены. Войдите в Steam и нажмите «Обновить»."},
            ));
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .text_sm()
            .child(div().text_2xl().child(if copying {
                "Перенос настроек"
            } else {
                "Параметры запуска Steam"
            }))
            .child(top)
            .child(
                div()
                    .id(if copying {
                        "transfer-scroll"
                    } else {
                        "steam-scroll"
                    })
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
    }
    fn preview_button(&self, can: bool, cx: &Context<Self>) -> Stateful<Div> {
        button(
            "steam-preview".into(),
            "Проверить изменения".into(),
            true,
            can,
        )
        .on_click(cx.listener(move |v, _, _, cx| {
            if can {
                v.steam_action(Action::Preview, cx)
            }
        }))
    }
}
