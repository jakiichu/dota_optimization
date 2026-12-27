use super::{Kind, Setting};

// https://github.com/SteamDatabase/GameTracking-Dota2/blob/master/DumpSource2/convars.txt
// Defaults describe the engine, not the user's saved video settings.
pub struct Guide {
    pub hint: &'static str,
    pub choices: &'static [(&'static str, &'static str)],
}

impl Setting {
    pub fn guide(&self) -> Option<Guide> {
        let hint = match self.key {
            "fps_max_ui" => "Начните с 60 FPS. Попробуйте 30, если хотите снизить нагрузку в меню.",
            "cl_ragdoll_limit" => {
                "Экспериментально. 0 — без физических тел, 20 — значение из списка движка. Влияние на Dota 2 не проверено."
            }
            "dota_hud_reduced_flash" => "Включите, чтобы уменьшить вспышки в игровых эффектах.",
            "dota_screen_shake" => "Выключите, чтобы камера не тряслась во время боя.",
            "dota_camera_deatheffect" => "Визуальный эффект при гибели вашего героя.",
            "dota_health_bar_hurt_effect" => "Анимация потери здоровья на полоске героя.",
            "dota_selection_groups" => "Объединяет выделенных юнитов в группы.",
            "r_draw_selected_ring" => "Показывает круг под выбранным юнитом.",
            "con_enable" => "Разрешает открывать консоль для ввода команд.",
            "fps_max" => {
                "Лимит FPS в матче. Во время теста на карте Кадроскоп временно снимает его. «Как в игре» удаляет команду, но Dota может запомнить ограничение."
            }
            "r_grass_quality" => "От 0 (без травы) до 4 (ультра). Среднее качество — 2.",
            "r_texturefilteringquality" => {
                "0 — билинейная, 1 — трилинейная. Уровни 2–5 делают текстуры под углом чётче."
            }
            "r_decal_cullsize" => {
                "Команда отсутствует в текущем списке Dota. Диапазон неизвестен, лучше оставить «Как в игре»."
            }
            "r_character_decal_resolution" => {
                "Минимум 256 пикселей. При 512 следы на моделях менее чёткие, чем при стандартных 1024."
            }
            "cl_globallight_shadow_mode" => {
                "Номер режима. В движке задано 2. Для проверки нагрузки можно сравнить с 0."
            }
            "lb_shadow_texture_height_override" | "lb_shadow_texture_width_override" => {
                "Размер в пикселях, например 1024 или 2048. Значение −1 оставляет выбор движку."
            }
            "lb_dynamic_shadow_resolution_base" => {
                "От 128 до 2048 пикселей. Базовое значение 1024. Меньше — мягче края теней."
            }
            "lb_dynamic_shadow_resolution_delay" => {
                "От 0,1 до 3. По умолчанию 0,85. Чем больше число, тем реже меняется размер карты теней."
            }
            "r_dota_spotlight_shadows_resolution" => {
                "Разрешение в пикселях. По умолчанию 256. Для более чётких теней можно сравнить с 512."
            }
            "sc_shadow_depth_bias" => {
                "Смещение при расчёте теней. Базовое значение 256. Слишком большое смещение отделяет тень от объекта."
            }
            "r_dota_shadow_ambient_light" => {
                "Коэффициент фонового освещения в тени. Базовое значение 1,5."
            }
            "cl_particle_fallback_base" => {
                "Базовый уровень упрощения эффектов под нагрузкой. По умолчанию 0, для сравнения можно попробовать 4."
            }
            "cl_particle_fallback_multiplier" => {
                "Множитель упрощения эффектов под нагрузкой. Базовое значение 0. Пример для сравнения — 4."
            }
            "cl_particle_sim_fallback_base_multiplier" => {
                "По умолчанию 5. Чем больше число, тем сильнее упрощаются эффекты при превышении порога."
            }
            "cl_particle_sim_fallback_threshold_ms" => {
                "Порог в миллисекундах. При 4 мс упрощение начнётся раньше, чем при стандартных 6 мс."
            }
            "r_particle_max_detail_level" => {
                "Целое от 0 до 3. Чем меньше число, тем проще эффекты. По умолчанию 3."
            }
            "r_particle_max_texture_layers" => {
                "Количество слоёв текстур. Базовое значение −1. Точные границы не опубликованы."
            }
            "sc_clutter_density_full_size" => {
                "Порог размера на экране, при котором объекты видны с полной плотностью. По умолчанию 0,0075."
            }
            "r_aoproxy_cull_dist" => {
                "Дальность отсечения в размерах объекта. По умолчанию 12. При 6 затенение исчезает ближе к камере."
            }
            "r_aoproxy_min_dist" => {
                "Ближняя граница затенения. Базовое значение 3. Точный диапазон неизвестен."
            }
            _ if self.kind == Kind::Color => {
                "Красный, зелёный, синий — по 0–255 через пробел. Например, 0 255 0 даёт зелёный."
            }
            _ => return None,
        };
        let choices: &[(&str, &str)] = match self.key {
            "r_grass_quality" => &[
                ("Выкл", "0"),
                ("Низкое", "1"),
                ("Среднее", "2"),
                ("Высокое", "3"),
                ("Ультра", "4"),
            ],
            "r_texturefilteringquality" => &[
                ("Билинейная", "0"),
                ("Трилинейная", "1"),
                ("2×", "2"),
                ("4×", "3"),
                ("8×", "4"),
                ("16×", "5"),
            ],
            "r_particle_max_detail_level" => &[("0", "0"), ("1", "1"), ("2", "2"), ("3", "3")],
            _ => &[],
        };
        Some(Guide { hint, choices })
    }

    pub fn accepts(&self, value: &str) -> bool {
        if let Some(guide) = self.guide()
            && !guide.choices.is_empty()
        {
            return guide.choices.iter().any(|(_, v)| *v == value);
        }
        match self.key {
            "r_character_decal_resolution" => value.parse::<u32>().is_ok_and(|v| v >= 256),
            "lb_dynamic_shadow_resolution_base" => value
                .parse::<u32>()
                .is_ok_and(|v| (128..=2048).contains(&v)),
            "lb_dynamic_shadow_resolution_delay" => {
                value.parse::<f64>().is_ok_and(|v| (0.1..=3.).contains(&v))
            }
            _ => true,
        }
    }
}
