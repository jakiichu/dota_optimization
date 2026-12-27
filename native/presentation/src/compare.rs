use crate::tables::{Cell, Grid};
use crate::{
    Section, Workspace,
    capture::heading,
    config::button,
    overview::{card, muted},
};
use gpui::{prelude::*, *};

fn row(name: &str, a: Option<f64>, b: Option<f64>, higher: Option<bool>) -> [Cell; 4] {
    let delta = a.zip(b).map(|(a, b)| b - a);
    let color = match (delta, higher) {
        (Some(d), Some(up)) if d.abs() >= 0.05 => {
            if (d > 0.) == up {
                0x8ed6ad
            } else {
                0xf09991
            }
        }
        _ => 0xcccccc,
    };
    let change = delta.map_or_else(
        || "—".into(),
        |d| {
            if d.abs() < 0.05 {
                "0.0".into()
            } else {
                format!("{d:+.1}")
            }
        },
    );
    [
        Cell::new(name),
        Cell::number(a).color(0xaaaaaa),
        Cell::number(b),
        Cell::new(change).color(color),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HistoryPage {
    List,
    Report(usize),
    Comparison,
}

impl Workspace {
    fn open_record(&mut self, frames: bool, index: usize, cx: &mut Context<Self>) {
        self.compare_frames = Some(frames);
        self.history_page = HistoryPage::Report(index);
        cx.notify();
    }
    pub(super) fn history_back(&mut self, cx: &mut Context<Self>) {
        self.history_page = HistoryPage::List;
        cx.notify();
    }

    fn delete_history(
        &mut self,
        target: Option<(bool, usize)>,
        counts: [usize; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.capture.update(cx, |capture, cx| {
            if [capture.loads.entries.len(), capture.reports.entries.len()] != counts {
                return Err("История изменилась. Выберите записи заново.".into());
            }
            cx.notify();
            if let Some((frames, i)) = target {
                capture.remove(frames, i).map(|_| "Запись удалена".into())
            } else {
                capture.clear_history().map(|_| "История очищена".into())
            }
        });
        self.history_page = HistoryPage::List;
        crate::feedback::notify(result, window, cx);
        cx.notify();
    }

    fn rename_dialog(&self, frames: bool, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_component::{
            WindowExt,
            dialog::DialogButtonProps,
            input::{Input, InputState},
        };
        let capture = self.capture.clone();
        let data = capture.read(cx);
        let runs = if frames { &data.reports } else { &data.loads };
        let Some(entry) = runs.entries.get(i) else {
            return;
        };
        let name = entry.info.name.clone();
        let title = format!("Переименовать запись №{}", i + 1);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Название записи")
                .default_value(name)
                .validate(|value, _| {
                    value.chars().count() <= 64 && !value.chars().any(char::is_control)
                })
        });
        let field = input.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let field = field.clone();
            let capture = capture.clone();
            dialog
                .confirm()
                .title(title.clone())
                .child(Input::new(&field).w(px(420.)).max_w_full())
                .child(muted(
                    "До 64 символов. Очистите поле, чтобы вернуть исходное название.",
                ))
                .button_props(
                    DialogButtonProps::default()
                        .ok_text("Сохранить")
                        .cancel_text("Отмена"),
                )
                .on_ok(move |_, window, cx| {
                    let name = field.read(cx).value().trim().to_owned();
                    let result = capture.update(cx, |v, cx| {
                        let result = v.rename(frames, i, name);
                        cx.notify();
                        result
                    });
                    if let Err(e) = result {
                        crate::feedback::notify(Err(e), window, cx);
                        return false;
                    }
                    true
                })
        });
        input.update(cx, |state, cx| state.focus(window, cx));
    }

    pub(super) fn compare(&self, compact: bool, cx: &Context<Self>) -> Div {
        let capture = self.capture.read(cx);
        let counts = [capture.loads.entries.len(), capture.reports.entries.len()];
        let frames = self
            .compare_frames
            .unwrap_or(counts[1] >= 2 || counts[0] == 0 && counts[1] > 0);
        let runs = if frames {
            &capture.reports
        } else {
            &capture.loads
        };
        if let HistoryPage::Report(i) = self.history_page {
            let page = div().flex().flex_col().gap_4().child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        button("history-back".into(), "К списку".into(), false, true)
                            .tooltip(crate::controls::tip("Вернуться в историю (Esc)"))
                            .on_click(cx.listener(|v, _, _, cx| v.history_back(cx))),
                    )
                    .child(muted(format!(
                        "{} · №{}",
                        if frames {
                            "Кадры"
                        } else {
                            "Нагрузка"
                        },
                        i + 1
                    ))),
            );
            let Some(entry) = runs.entries.get(i) else {
                return page.child(muted("Запись больше недоступна."));
            };
            return page
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::MEDIUM)
                                .child(entry.title().to_owned()),
                        )
                        .child(muted(entry.date.clone())),
                )
                .child(crate::capture::details(&entry.recording));
        }
        let comparing = self.history_page == HistoryPage::Comparison;
        let nav = button("new-run".into(), "К тестам".into(), true, true)
            .px_4()
            .on_click(cx.listener(|view, _, _, cx| view.select(Section::Capture, cx)));
        let switcher = gpui_component::tab::TabBar::new("history-tabs")
            .pill()
            .w(px(260.))
            .max_w_full()
            .selected_index(usize::from(frames))
            .children(
                ["Нагрузка", "Кадры"]
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| format!("{name} · {}", counts[i])),
            )
            .on_click(cx.listener(|view, &i: &usize, _, cx| {
                view.history_page = HistoryPage::List;
                view.compare_frames = Some(i == 1);
                cx.notify();
            }));
        let tabs = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .justify_between()
            .child(switcher)
            .when(runs.entries.len() >= 2, |d| {
                d.child(
                    button(
                        "compare-toggle".into(),
                        if comparing {
                            "К списку"
                        } else {
                            "Сравнить записи"
                        }
                        .into(),
                        comparing,
                        true,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.compare_frames = Some(frames);
                        v.history_page = if comparing {
                            HistoryPage::List
                        } else {
                            HistoryPage::Comparison
                        };
                        cx.notify();
                    })),
                )
            })
            .child(nav);
        let body = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(tabs)
            .when_some(capture.storage_error.clone(), |body, e| {
                body.child(muted(e))
            });
        if runs.entries.is_empty() {
            return body.child(
                card()
                    .child(heading("capture", "Здесь появятся результаты"))
                    .child(muted(if frames {
                        "Запишите кадры или откройте CSV в разделе «Тестирование»."
                    } else {
                        "Запишите нагрузку системы в разделе «Тестирование»."
                    })),
            );
        }
        if runs.entries.len() < 2 || !comparing {
            let history_title = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(heading("activity", "История записей"))
            .when(
                counts != [0, 0],
                |tabs| {
                    tabs.child(
                        button(
                            "clear-history".into(),
                            "Очистить всю историю".into(),
                            false,
                            true,
                        )
                        .on_click(cx.listener(move |_, _, window, cx| {
                            let accept=cx.listener(move |v,_,window,cx|v.delete_history(None,counts,window,cx));
                            crate::feedback::confirm(window,cx,"Очистить всю историю?",format!("Нагрузка — {} · Кадры — {}. Восстановить записи нельзя. Исходные CSV останутся на месте.",counts[0],counts[1]),"Удалить всё",accept);
                        })),
                    )
                },
            );
            let history = card()
            .child(history_title)
            .when(!runs.entries.is_empty(), |d| {
                d.child(Grid::new(
                    if frames {
                        "frames-history"
                    } else {
                        "load-history"
                    },
                    [
                        ("Запись", 175.),
                        ("Дата", 165.),
                        ("Длина", 84.),
                        (if frames { "FPS" } else { "Замеры" }, 85.),
                        ("Действия", 122.),
                    ],
                    runs.entries.iter().enumerate().rev().map(|(i, entry)| {
                        let name=entry.title().to_owned();
                        let open=||cx.listener(move |v, _: &ClickEvent, _, cx|v.open_record(frames,i,cx));
                        let actions = Cell::new("")
                                .action("eye","Открыть отчёт",open())
                                .action(
                                    "edit",
                                    "Переименовать",
                                    cx.listener(move |v, _, window, cx| {
                                        v.rename_dialog(frames,i,window,cx);
                                    }),
                                )
                                .action(
                                    "trash",
                                    "Удалить",
                                    cx.listener(move |_,_,window,cx|{
                                        let accept=cx.listener(move|v,_,window,cx|v.delete_history(Some((frames,i)),counts,window,cx));
                                        crate::feedback::confirm(window,cx,"Удалить запись?",format!("№{} · {}. Восстановить запись нельзя. Исходный CSV останется на месте.",i+1,name),"Удалить",accept);
                                    }),
                                );
                        let (duration, value) = match &entry.recording {
                            domain::Recording::Report { frames: f, .. } => {
                                (f.seconds, Cell::number(Some(f.fps)))
                            }
                            domain::Recording::Load(samples) => (
                                entry.info.duration.unwrap_or(samples.len() as f64),
                                Cell::new(samples.len().to_string()),
                            ),
                        };
                        [
                            Cell::new({
                                let title = entry.title();
                                let short = if entry.info.name.is_empty() {
                                    title
                                        .strip_prefix("Dota 2 · Тест v3 · Без лимита FPS · ")
                                        .or_else(|| {
                                            title.strip_prefix("Dota 2 · Тест v3 · Конфиг · ")
                                        })
                                        .unwrap_or(title)
                                } else {
                                    title
                                };
                                format!("№{} · {}", i + 1, short)
                            })
                            .hint(entry.title())
                            .on_row_click(open()),
                            Cell::new(&entry.date).color(0xbcbcbc),
                            Cell::new(format!("{duration:.1} с")),
                            value,
                            actions,
                        ]
                    }),
                ))
            });
            return body.child(history);
        }

        let mut picker = div()
            .flex()
            .flex_none()
            .gap_3()
            .when(compact, |d| d.flex_col());
        for (side, title) in ["До", "После"].into_iter().enumerate() {
            let index = runs.pair[side];
            let entry = runs.entries.get(index);
            let slot = card()
                .when(!compact, |panel| panel.flex_1().min_w_0())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_sm().text_color(rgb(0xbcbcbc)).child(title))
                        .child(
                            div()
                                .rounded_md()
                                .bg(rgb(0x252525))
                                .px_2()
                                .py_1()
                                .text_xs()
                                .child(if entry.is_some() {
                                    format!("№{}", index + 1)
                                } else {
                                    format!("0{}", side + 1)
                                }),
                        ),
                )
                .when_some(entry, |panel, item| {
                    panel
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::MEDIUM)
                                .child(item.title().to_string()),
                        )
                        .child(muted(item.details()))
                })
                .when(entry.is_none(), |panel| {
                    panel
                        .child(div().text_lg().font_weight(FontWeight::MEDIUM).child(
                            if side == 0 {
                                "Первый замер"
                            } else {
                                "Повторный замер"
                            },
                        ))
                        .child(muted(match (frames, side) {
                            (true, 0) => "Откройте CSV с исходными настройками игры.",
                            (true, _) => "Откройте CSV того же фрагмента после изменений.",
                            (false, 0) => "Запишите нагрузку в выбранной сцене игры.",
                            (false, _) => "Измените одну настройку и повторите ту же сцену.",
                        }))
                })
                .map(|panel| {
                    panel
                        .child(div().flex_grow())
                        .child(div().flex().flex_wrap().gap_1().children(
                            (0..runs.entries.len()).map(|i| {
                                button(
                                    format!("pick-{side}-{i}"),
                                    format!("№{}", i + 1),
                                    index == i,
                                    true,
                                )
                                .on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        view.capture.update(cx, |capture, cx| {
                                            let runs = if frames {
                                                &mut capture.reports
                                            } else {
                                                &mut capture.loads
                                            };
                                            runs.select(side, i);
                                            cx.notify();
                                        });
                                    },
                                ))
                            }),
                        ))
                });
            picker = picker.child(slot);
        }
        let body = body.child(picker);
        let [a, b] = runs.pair;
        let before = &runs.entries[a].summary;
        let after = &runs.entries[b].summary;
        let mut table = card().gap_4().child(
            div()
                .flex()
                .items_center()
                .flex_wrap()
                .gap_2()
                .justify_between()
                .child(heading(
                    "compare",
                    if frames {
                        "Плавность игры"
                    } else {
                        "Нагрузка системы"
                    },
                ))
                .child(
                    button("swap".into(), "Поменять местами".into(), false, true)
                        .px_3()
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.capture.update(cx, |capture, cx| {
                                let runs = if frames {
                                    &mut capture.reports
                                } else {
                                    &mut capture.loads
                                };
                                runs.pair.swap(0, 1);
                                cx.notify();
                            })
                        })),
                ),
        );
        let names: &[&str] = if frames {
            &["Средний FPS", "P99 кадра, мс", "Статтеры / мин"]
        } else {
            &[
                "CPU · среднее, %",
                "CPU · пик, %",
                "GPU · среднее, %",
                "GPU · пик, %",
                "ОЗУ · среднее, %",
                "ОЗУ · пик, %",
            ]
        };
        let mut metrics = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                row(
                    name,
                    before.values[i],
                    after.values[i],
                    frames.then_some(i == 0),
                )
            })
            .collect::<Vec<_>>();
        if frames {
            let low = |i: usize| match &runs.entries[i].recording {
                domain::Recording::Report { frames, .. } => frames.low_one,
                _ => None,
            };
            metrics.insert(1, row("1% Low, FPS", low(a), low(b), Some(true)));
        }
        table = table.child(Grid::new(
            "comparison-grid",
            [
                ("Показатель", 180.),
                ("До", 100.),
                ("После", 100.),
                ("Разница", 112.),
            ],
            metrics,
        ));
        table = table.child(muted(if frames && (before.values[2].is_none() || after.values[2].is_none()) {
            "В старых отчётах считались отдельные пики. Частота статтеров доступна для новых записей."
        } else if frames {
            "Для FPS лучше больше, для P99 и частоты статтеров — меньше."
        } else {
            "Разница в процентных пунктах. По одной нагрузке нельзя судить о плавности игры."
        }));
        body.child(table)
    }
}
