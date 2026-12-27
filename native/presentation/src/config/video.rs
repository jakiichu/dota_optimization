use super::{Editor, button, note, panel, title};
use crate::overview::{card, muted};
use domain::video::{OPTIONS, OptionSpec, Preset};
use gpui::{prelude::*, *};

impl Editor {
    pub(super) fn sync_video_preset(&mut self) {
        if let Some(preset) = self
            .video
            .current()
            .and_then(|f| f.config.as_ref().ok())
            .and_then(|cfg| cfg.matching_preset())
        {
            self.preset = preset;
        }
    }

    pub(super) fn run_video(&mut self, save: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        let mut video = self.video.clone();
        let task = cx.background_executor().spawn(async move {
            let result = if save { video.save() } else { video.refresh() };
            (video, result)
        });
        cx.spawn(async move |view, cx| {
            let (video, result) = task.await;
            let _ = view.update(cx, |editor, cx| {
                editor.video = video;
                if result.is_ok() {
                    editor.sync_video_preset();
                }
                editor.busy = false;
                editor.video_error = None;
                if save {
                    cx.emit(crate::feedback::Notice(
                        result
                            .map(|_| "Графика сохранена. Проверьте результат в игре.".into())
                            .map_err(|e| e.to_string()),
                    ));
                } else {
                    editor.video_error = result.err().map(|e| e.to_string());
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn video_status(&self) -> (&str, bool) {
        if let Some(err) = &self.video_error {
            return (err, true);
        }
        if self.video.files().is_empty() {
            return ("Пока доступен только просмотр пресетов", true);
        }
        let Some(file) = self.video.current() else {
            return ("Выберите профиль Steam", false);
        };
        if let Err(err) = &file.config {
            return (err, true);
        }
        ("", false)
    }

    pub(super) fn video_content(&self, compact: bool, cx: &Context<Self>) -> Div {
        if self.video.files().is_empty() {
            if self.busy {
                return card()
                    .child(crate::skeleton(0.7, 18.))
                    .child(crate::skeleton(0.45, 14.));
            }
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    card()
                        .child(
                            crate::capture::heading("gpu", "Как включить редактирование")
                                .text_base(),
                        )
                        .child(muted(
                            "1. Запустите Dota 2 и примените настройки в меню «Видео».",
                        ))
                        .child(muted(
                            "2. Закройте игру и нажмите значок обновления вверху.",
                        )),
                )
                .child(self.preset_panel(compact, cx));
        }
        let current = self.video.current();
        let selectable = !self.busy && self.video.changes().is_empty();
        let mut body = div().flex().flex_col().gap_3();
        let source = panel().py_3().flex().flex_col().gap_2();
        let Some(file) = current else {
            return body.child(self.profile_picker(selectable));
        };
        let cfg = file.config.as_ref().ok();
        let resolution = cfg.and_then(|c| {
            Some(format!(
                "{} × {}",
                c.get("setting.defaultres")?,
                c.get("setting.defaultresheight")?
            ))
        });
        let account = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(self.profile_picker(selectable && self.video.files().len() > 1))
            .child(
                crate::controls::disclosure(
                    "video-account",
                    "Подробнее",
                    self.video_details,
                    !self.busy,
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.video_details = !v.video_details;
                    cx.notify();
                })),
            )
            .when_some(resolution, |d, r| d.child(muted(r)))
            .child(div().flex_1())
            .when(self.video.can_restore(), |d| {
                d.child(
                    button(
                        "video-restore".into(),
                        "Вернуть прежние значения".into(),
                        false,
                        selectable,
                    )
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        if selectable {
                            editor.video.restore_draft();
                            editor.filtered = true;
                            cx.notify();
                        }
                    })),
                )
            });
        let account = div().flex().flex_col().gap_2().child(account).when(
            !self.video.changes().is_empty() && self.video.files().len() > 1,
            |d| d.child(note("Сохраните или отмените правки перед сменой профиля.")),
        );
        body = body.child(crate::controls::fold(
            self.video_details,
            account,
            source
                .when_some(file.profile.as_ref(), |d, p| {
                    d.child(super::steam::profile_card(p, true))
                })
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x999999))
                        .child(file.path.display().to_string()),
                ),
        ));
        let Some(cfg) = cfg else {
            return body;
        };
        if !self.manual_video
            && !self.filtered
            && matches!(cfg.get("setting.useadvanced"), Some("0" | "false"))
        {
            body = body.child(
                note("Пресет включит расширенные настройки Dota 2.").text_color(rgb(0xeec47c)),
            );
        }
        let enabled = !self.busy;
        if !self.filtered {
            body = body.child(crate::controls::group(
                "graphics",
                &[(false, "Пресеты"), (true, "Вручную")],
                self.manual_video,
                enabled,
                cx.listener(|editor, &manual, _, cx| {
                    editor.manual_video = manual;
                    cx.notify();
                }),
            ));
            if !self.manual_video {
                return body.child(self.preset_panel(compact, cx));
            }
        } else {
            body = body.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(muted("Слева — в файле, справа — после сохранения."))
                    .when(self.video.can_undo_preset(), |d| {
                        d.child(
                            button(
                                "cancel-staged".into(),
                                "Отменить пресет".into(),
                                false,
                                enabled,
                            )
                            .on_click(cx.listener(
                                move |editor, _, _, cx| {
                                    if enabled {
                                        editor.video.undo_preset();
                                        cx.notify();
                                    }
                                },
                            )),
                        )
                    }),
            );
        }
        let mut found = false;
        for group in [
            "Изображение и плавность",
            "Свет и тени",
            "Окружение и анимация",
        ] {
            let rows = OPTIONS
                .iter()
                .filter(|s| video_group(s.key) == group)
                .filter_map(|s| Some((s, cfg.get(s.key)?)))
                .filter(|(s, _)| !self.filtered || self.video.changes().contains_key(s.key));
            let count = rows.clone().count();
            if count > 0 {
                found = true;
                body = body.child(
                    panel()
                        .child(title(group, count))
                        .children(rows.map(|(spec, old)| self.video_row(spec, old, compact, cx))),
                );
            }
        }
        if !found {
            return body.child(card().child(muted("В файле нет знакомых параметров. Включите расширенные настройки графики в игре и повторите поиск.")));
        }
        body
    }

    fn video_row(
        &self,
        spec: &'static OptionSpec,
        old: &str,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let key = spec.key;
        let changed = self.video.changes().get(key);
        let current = changed.map_or(old, String::as_str);
        let enabled = !self.busy;
        let stacked = compact || spec.choices.len() > 2;
        let mut row = div()
            .flex()
            .py_3()
            .gap_2()
            .border_t_1()
            .border_color(rgb(0x292929))
            .when(stacked, |d| d.flex_col())
            .when(!stacked, |d| d.items_center())
            .child(
                div()
                    .min_w_0()
                    .when(!stacked, |d| d.flex_1())
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().font_weight(FontWeight::MEDIUM).child(spec.label))
                    .child(super::help(key, video_hint(key))),
            );
        if !spec.supported(old) {
            return row.child(muted(format!("Только чтение · {old}")));
        }
        let fsr = key == "setting.r_dota_fsr_upsample";
        if fsr && !self.video.fsr_available() {
            row = row.child(muted("Для FSR нужны поддерживаемые настройки рендеринга."));
        } else if fsr
            && current != "0"
            && (self
                .video
                .value(super::inputs::SCALE)
                .and_then(|v| v.parse::<f64>().ok())
                == Some(1.)
                || matches!(self.video.value("setting.useadvanced"), Some("0" | "false")))
        {
            row = row.child(muted(
                "FSR неактивен. Выберите режим FSR, чтобы настроить рендеринг.",
            ));
        }
        let choices = if key == super::inputs::SCALE {
            self.slider(key, spec.display(current), enabled)
        } else {
            div()
                .flex()
                .flex_none()
                .gap_1()
                .when(stacked, |d| d.w_full().flex_wrap())
                .items_center()
                .when(
                    !spec.choices.iter().any(|(_, v)| spec.matches(current, v)),
                    |d| d.child(muted(spec.display(current))),
                )
                .children(spec.choices.iter().map(|&(label, value)| {
                    let enabled = enabled && (!fsr || value == "0" || self.video.fsr_available());
                    button(
                        format!("video-{key}-{value}"),
                        label.into(),
                        spec.matches(current, value),
                        enabled,
                    )
                    .px_3()
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        if enabled {
                            editor.video.set(spec, value);
                            cx.notify();
                        }
                    }))
                }))
        };
        row = row.child(choices);
        div().child(row).when_some(changed, |d, new| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .pb_3()
                    .child(div().text_xs().text_color(rgb(0xeec47c)).child(format!(
                        "{} → {}",
                        spec.display(old),
                        spec.display(new)
                    )))
                    .child(
                        button(
                            format!("video-undo-{key}"),
                            "Отменить".into(),
                            false,
                            enabled,
                        )
                        .on_click(cx.listener(move |editor, _, _, cx| {
                            if enabled {
                                editor.video.undo(key);
                                cx.notify();
                            }
                        })),
                    ),
            )
        })
    }
}

impl Editor {
    fn preset_panel(&self, compact: bool, cx: &Context<Self>) -> Div {
        let preview: Vec<_> = self.video.preset_preview(self.preset).collect();
        let available = preview.iter().filter(|e| e.current.is_some()).count();
        let different = preview.iter().filter(|e| e.differs()).count();
        let replaced = preview
            .iter()
            .filter(|e| e.differs() && self.video.changes().contains_key(e.spec.key))
            .count();
        let has_file = self.video.current().is_some();
        let enabled = !self.busy;
        let preset = self.preset;
        let saved = self
            .video
            .current()
            .and_then(|f| f.config.as_ref().ok())
            .and_then(|c| c.matching_preset());
        let compare = crate::controls::disclosure(
            "preset-details",
            if has_file {
                "Сравнить настройки"
            } else {
                "Состав пресета"
            },
            self.show_preset,
            true,
        )
        .on_click(cx.listener(|editor, _, _, cx| {
            editor.show_preset = !editor.show_preset;
            cx.notify();
        }));
        let cards = div()
            .flex()
            .flex_col()
            .gap_2()
            .children(Preset::ALL.chunks(2).map(|pair| {
                div()
                    .flex()
                    .gap_2()
                    .when(compact, |d| d.flex_col())
                    .children(pair.iter().copied().map(|item| {
                        let name = if saved == Some(item) {
                            format!("{} · В файле", item.name())
                        } else {
                            item.name().to_owned()
                        };
                        let hint = match item {
                            Preset::Competitive => "Рендер 99% · Текстуры на максимум",
                            Preset::Performance => "Рендер 75% · Минимум деталей",
                            Preset::Comfort => "Рендер 100% · Средние тени",
                            Preset::Quality => "Рендер 100% · Тени ультра",
                        };
                        let selected = item == preset;
                        div()
                            .id(SharedString::from(format!("preset-{item:?}"))).tooltip(crate::controls::tip(match item {
                Preset::Performance=>"Для слабых ПК. Убирает тени и траву, снижает чёткость картинки.",
                Preset::Competitive=>"Высокие текстуры и сглаживание FXAA. Тени и декоративные эффекты отключены, качество частиц минимальное.",
                Preset::Comfort=>"Высокие текстуры с рельефом и сглаживанием. Среднее качество теней и эффектов, без декоративных деталей.",
                Preset::Quality=>"Для детальной картинки. Включает высокое качество текстур и все эффекты пресета.",
            }))
                            .flex()
                            .min_w_0()
                            .gap_1()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .when(!compact, |d| d.flex_col().flex_1())
                            .when(compact, |d| d.flex_wrap().justify_between().items_center())
                            .bg(rgb(0x222222))
                            .when(selected, |d| d.bg(white()).text_color(black()))
                            .when(enabled, |d| d.cursor_pointer())
                            .when(enabled && !selected, |d| d.hover(|h| h.bg(rgb(0x303030))))
                            .child(div().font_weight(FontWeight::MEDIUM).child(name))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(if selected { 0x555555 } else { 0xaaaaaa }))
                                    .child(hint),
                            )
                            .on_click(cx.listener(move |editor, _, _, cx| {
                                if enabled {
                                    editor.preset = item;
                                    cx.notify();
                                }
                            }))
                    }))
            }));
        let summary = if !has_file {
            "Файл настроек не найден. Можно посмотреть состав каждого пресета.".into()
        } else if available == 0 {
            "В этом файле нет доступных параметров пресета".into()
        } else if different == 0 {
            "Совпадает с текущими настройками".into()
        } else if replaced > 0 {
            format!("Изменится {different} из {available}, из них {replaced} уже в черновике")
        } else {
            format!("Изменений · {different}")
        };
        let actions = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(
                div()
                    .min_w_0()
                    .when(compact, |d| d.w_full())
                    .when(!compact, |d| d.flex_1())
                    .text_xs()
                    .text_color(rgb(0xbcbcbc))
                    .child(summary),
            )
            .when(different > 0 && !self.video.changes().is_empty(), |d| {
                d.child(
                    button(
                        "stage-preset".into(),
                        "Пресет в черновик".into(),
                        false,
                        enabled,
                    )
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        if enabled {
                            editor.video.apply_preset(preset);
                            editor.show_preset = false;
                            editor.filtered = !editor.video.changes().is_empty();
                            cx.notify();
                        }
                    })),
                )
            })
            .child(compare)
            .when(self.video.can_undo_preset(), |d| {
                d.child(
                    button(
                        "undo-preset".into(),
                        "Отменить пресет".into(),
                        false,
                        enabled,
                    )
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        if enabled {
                            editor.video.undo_preset();
                            cx.notify();
                        }
                    })),
                )
            });
        panel()
            .py_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(cards)
            .child(crate::controls::fold(self.show_preset,div().flex().flex_col().gap_2().child(actions)
            .when(self.session.saved_optimization()!=domain::settings::Optimization::Off,|d|d.child(note("Активная оптимизация может изменить графику при запуске.").text_color(rgb(0xeec47c))))
            ,div().flex().flex_col().gap_2().when(has_file, |d|d.child(note("Слева — текущие значения с учётом черновика, справа — значения пресета. Золотым отмечены изменения.")))
                .child(div().children(preview.into_iter().map(|entry| {
                    let spec = entry.spec;
                    let target = spec.display(entry.target);
                    let value = match entry.current {
                        Some(current) if entry.differs() => {
                            format!("{} → {target}", spec.display(current))
                        }
                        None if has_file => "Недоступно".to_owned(),
                        _ => target,
                    };
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap_2()
                        .py_2()
                        .text_xs()
                        .border_t_1()
                        .border_color(rgb(0x292929))
                        .when(has_file && entry.current.is_none(), |d| d.opacity(0.55))
                        .child(spec.label)
                        .child(
                            div()
                                .text_color(rgb(if entry.differs() { 0xeec47c } else { 0xbcbcbc }))
                                .child(value),
                        )
                })))
                .child(note(
                    "VSync и способ масштабирования остаются без изменений.",
                ))
            ))
    }
}

fn video_group(key: &str) -> &'static str {
    match key {
        "setting.useadvanced"
        | "setting.mat_viewportscale"
        | "setting.r_texture_stream_mip_bias"
        | "setting.r_dota_fxaa"
        | "setting.r_dota_fsr_upsample"
        | "setting.cl_particle_fallback_base"
        | "setting.mat_vsync" => "Изображение и плавность",
        "setting.cl_globallight_shadow_mode"
        | "setting.r_ssao"
        | "setting.r_deferred_height_fog"
        | "setting.r_deferred_specular"
        | "setting.r_deferred_specular_bloom" => "Свет и тени",
        _ => "Окружение и анимация",
    }
}

fn video_hint(key: &'static str) -> &'static str {
    match key {
        "setting.useadvanced" => "Позволяет применять отдельные параметры вместо общего ползунка.",
        "setting.cl_particle_fallback_base" => "Детализация частиц заклинаний и других эффектов.",
        "setting.mat_viewportscale" => "Меньше процентов — ниже детализация игровой сцены.",
        "setting.r_texture_stream_mip_bias" => "Чёткость поверхностей героев и карты.",
        "setting.r_dota_fxaa" => "Сглаживает края объектов, может слегка размыть картинку.",
        "setting.r_dota_fsr_upsample" => {
            "FSR увеличивает изображение до разрешения экрана. Включит расширенные настройки и снизит 100% до 99%. Меньший масштаб сохранится. Резкость добавляет фильтр RCAS."
        }
        "setting.mat_vsync" => "Уменьшает разрывы изображения, может добавить задержку.",
        "setting.cl_globallight_shadow_mode" => "Детализация теней от объектов.",
        "setting.r_ssao" => "Затемняет углы и места соприкосновения объектов.",
        "setting.r_deferred_height_fog" => "Добавляет дымку над ландшафтом.",
        "setting.r_deferred_specular" => "Отражения света на блестящих поверхностях.",
        "setting.r_deferred_specular_bloom" => "Мягкий ореол вокруг ярких бликов.",
        "setting.r_grass_quality" => "Количество и детализация травы на карте.",
        "setting.r_dota_normal_maps" => "Подчёркивает мелкие неровности на моделях.",
        "setting.dota_cheap_water" => "Включите, чтобы уменьшить детализацию воды.",
        "setting.dota_ambient_creatures" => "Показывает декоративных животных.",
        "setting.dota_ambient_cloth" => "Движение флагов и других тканей.",
        "setting.r_dota_allow_wind_on_trees" => "Анимация ветвей на карте.",
        "setting.dota_portrait_animate" => "Движение героя на портрете в интерфейсе.",
        _ => key,
    }
}

#[cfg(any(target_os = "linux", windows))]
impl Editor {
    pub(crate) fn begin_recommendation(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<application::video::VideoSession> {
        if self.busy || !self.video.changes().is_empty() {
            return None;
        }
        self.busy = true;
        cx.notify();
        Some(self.video.clone())
    }
    pub(crate) fn finish_recommendation(
        &mut self,
        saved: Option<application::video::VideoSession>,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        if let Some(video) = saved {
            self.video = video;
            self.video_error = None;
            self.filtered = false;
            self.sync_video_preset();
        }
        cx.notify();
    }
}
