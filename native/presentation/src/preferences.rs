use crate::{
    Section, Workspace,
    capture::heading,
    config::button,
    overview::{card, muted},
};
use domain::{Preferences, StartPage};
use gpui::{prelude::*, *};

impl From<StartPage> for Section {
    fn from(page: StartPage) -> Self {
        match page {
            StartPage::Overview => Self::Audit,
            StartPage::Capture => Self::Capture,
            StartPage::Monitor => Self::Audit,
            StartPage::Config => Self::Config,
            StartPage::Compare => Self::Compare,
        }
    }
}

fn row(label: &'static str, controls: Div) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3()
        .border_t_1()
        .border_color(rgb(0x282828))
        .pt_3()
        .child(div().text_sm().child(label))
        .child(controls)
}

impl Workspace {
    pub(super) fn update_login(&mut self, change: Option<bool>) {
        match (self.autostart)(change) {
            Ok(enabled) => {
                self.login_enabled = Some(enabled);
                self.login_error = None;
            }
            Err(error) => {
                self.login_enabled = (self.autostart)(None).ok();
                self.login_error = Some(format!("Автозапуск: {error}"));
            }
        }
    }

    pub(super) fn change_preferences(
        &mut self,
        change: impl FnOnce(&mut Preferences),
        cx: &mut Context<Self>,
    ) {
        let old = self.preferences;
        let mut next = old;
        change(&mut next);
        self.preference_error = (self.save_preferences)(&next)
            .err()
            .map(|e| format!("Настройки действуют до закрытия окна. Ошибка сохранения: {e}"));
        if old.compact != next.compact {
            self.sidebar_motion = Some(crate::sidebar::Motion::start(
                self.sidebar_motion.as_ref(),
                next.compact,
            ));
        }
        self.preferences = next;
        self.binding = None;
        self.binding_error = None;
        if old.shortcuts != next.shortcuts {
            self.capture.update(cx, |capture, cx| {
                capture.shortcuts = next.shortcuts;
                cx.notify();
            });
        }
        if old.duration != next.duration {
            self.capture.update(cx, |capture, cx| {
                capture.set_duration(next.duration);
                cx.notify();
            });
        }
        if old.period != next.period {
            self.monitor.update(cx, |monitor, cx| {
                monitor.period = next.period;
                cx.notify();
            });
        }
        cx.notify();
    }

    fn choices<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        choices: &[(T, &'static str)],
        selected: T,
        set: fn(&mut Preferences, T),
        cx: &Context<Self>,
    ) -> Div {
        crate::controls::group(
            id,
            choices,
            selected,
            true,
            cx.listener(move |view, &value, _, cx| view.change_preferences(|p| set(p, value), cx)),
        )
    }

    pub(super) fn preferences_panel(&self, cx: &Context<Self>) -> Div {
        let p = self.preferences;
        let times = [(30, "30 сек"), (60, "1 мин"), (120, "2 мин")];
        let startup = card()
            .child(heading("panel", "Интерфейс"))
            .child(row(
                "Автозапуск в трей при входе в систему",
                div().flex().child(
                    crate::controls::toggle("login", self.login_enabled == Some(true), true)
                        .on_click(cx.listener(|view, &value, _, cx| {
                            view.update_login(Some(value));
                            cx.notify();
                        })),
                ),
            ))
            .when_some(self.login_error.clone(), |panel, error| {
                panel.child(div().text_sm().text_color(rgb(0xffac99)).child(error))
            })
            .child(row(
                "При запуске",
                self.choices(
                    "start",
                    &[
                        (StartPage::Overview, "Главная"),
                        (StartPage::Config, "Настройки Dota"),
                        (StartPage::Capture, "Тестирование"),
                        (StartPage::Compare, "История"),
                    ],
                    if p.start == StartPage::Monitor {
                        StartPage::Overview
                    } else {
                        p.start
                    },
                    |p, v| p.start = v,
                    cx,
                ),
            ))
            .child(row(
                "При нажатии на крестик",
                self.choices(
                    "close",
                    &[(true, "В трей"), (false, "Выйти")],
                    p.close_to_tray,
                    |p, v| p.close_to_tray = v,
                    cx,
                ),
            ))
            .when(self.tray.is_none() && p.close_to_tray, |panel| {
                panel.child(muted("Трей недоступен. Крестик завершит приложение."))
            })
            .child(row(
                "Боковая панель",
                self.choices(
                    "sidebar",
                    &[(false, "Полная"), (true, "Компактная")],
                    p.compact,
                    |p, v| p.compact = v,
                    cx,
                ),
            ));
        let record=card().child(heading("activity","Запись и мониторинг"))
            .child(row("Длительность записи",self.choices("duration",&times,p.duration,|p,v|p.duration=v,cx)))
            .child(row("Период графиков",self.choices("period",&[(30,"30 сек"),(60,"1 мин"),(120,"2 мин")],p.period,|p,v|p.period=v,cx)))
            .child(muted("Это значения по умолчанию. В разделах их можно временно изменить. Текущая запись сохранит свою длительность."));
        let keys=card().child(heading("keyboard","Горячие клавиши"))
            .child(muted("Нажмите на сочетание и введите новое. Esc отменяет назначение."))
            .children(["Начать запись нагрузки","Остановить запись"].into_iter().enumerate().map(|(i,name)|{
                let waiting=self.binding==Some(i);
                row(name,div().flex().child(button(format!("bind-{i}"),if waiting {"Нажмите клавиши…".into()}else{String::new()},waiting,true).px_3().when(!waiting,|b|b.child(crate::hotkeys::kbd(p.shortcuts[i])).bg(gpui::transparent_black()).p_1())
                    .on_click(cx.listener(move |view,_,_,cx|{
                        view.binding=if waiting {None}else{Some(i)};
                        view.binding_error=None;
                        cx.notify();
                    }))))
            }))
            .when_some(self.binding_error.clone(),|panel,msg|panel.child(div().text_sm().text_color(rgb(0xffac99)).child(msg)))
            .child(row("Включать в фоне при запуске",div().flex().child(crate::controls::toggle("keys",p.background_keys,true).on_click(cx.listener(|v,&value,_,cx|v.change_preferences(|p|p.background_keys=value,cx))))))
            .child(muted(if cfg!(target_os="linux") {"В окне изменения действуют сразу. Фоновые сочетания подтверждает система. В KDE их можно изменить в разделе «Клавиатура → Комбинации клавиш»."}else{"В окне изменения действуют сразу. Уже включённые фоновые клавиши обновятся после перезапуска."}))
            .when(p.shortcuts!=Preferences::default().shortcuts,|panel|panel.child(div().flex().child(button("reset-keys".into(),"Вернуть стандартные сочетания".into(),false,true)
                .on_click(cx.listener(|view,_,_,cx|view.change_preferences(|p|p.shortcuts=Preferences::default().shortcuts,cx))))));
        #[cfg(target_os = "linux")]
        let keys = keys.when(
            std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|v| v.contains("KDE")),
            |panel| {
                panel.child(
                    div().flex().child(
                        button(
                            "kde-keys".into(),
                            "Фоновые сочетания KDE  ↗".into(),
                            false,
                            true,
                        )
                        .on_click(cx.listener(|view, _, _, cx| {
                            match std::process::Command::new("systemsettings")
                                .arg("kcm_keys")
                                .spawn()
                            {
                                Ok(mut child) => {
                                    std::thread::spawn(move || {
                                        let _ = child.wait();
                                    });
                                }
                                Err(e) => {
                                    view.binding_error =
                                        Some(format!("Не удалось открыть настройки KDE: {e}"));
                                    cx.notify();
                                }
                            }
                        })),
                    ),
                )
            },
        );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(muted("Изменения сохраняются автоматически"))
                    .child(
                        button("reset-app".into(), "Вернуть исходные".into(), false, true)
                            .px_3()
                            .on_click(cx.listener(|_,_,window,cx| {
                                let accept=cx.listener(|view,_,window,cx|{
                                    if view.login_enabled==Some(true) {view.update_login(Some(false));}
                                    view.change_preferences(|p| *p=Preferences::default(),cx);
                                    if view.preference_error.is_none() && view.login_error.is_none(){
                                        crate::feedback::notify(Ok("Настройки приложения сброшены".into()),window,cx);
                                    }
                                });
                                crate::feedback::confirm(window,cx,"Сбросить настройки приложения?","Сочетания клавиш и параметры приложения вернутся к исходным. Автозапуск отключится. Настройки Dota и история сохранятся.".into(),"Сбросить",accept);
                            })),
                    ),
            )
            .when_some(self.preference_error.clone(), |body, e| {
                body.child(div().text_sm().text_color(rgb(0xffac99)).child(e))
            })
            .child(startup)
            .child(record)
            .child(keys)
            .map(|body| {
                #[cfg(any(target_os = "linux", windows))]
                let body = body.child(self.capture.read(cx).addon_settings(self.capture.clone()));
                body
            })
    }
}
