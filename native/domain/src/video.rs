//! Dota's flat KeyValues video.txt. Keep byte ranges so edits preserve the rest of the file.
use std::{collections::BTreeMap, ops::Range};

pub type Changes = BTreeMap<&'static str, String>;
pub type Choices = &'static [(&'static str, &'static str)];
const SWITCH: Choices = &[("Вкл", "1"), ("Выкл", "0")];
const SCALE: Choices = &[
    ("60%", "0.6"),
    ("75%", "0.75"),
    ("85%", "0.85"),
    ("90%", "0.9"),
    ("99%", "0.99"),
    ("100%", "1"),
];
const TEXTURES: Choices = &[("Низкое", "2"), ("Среднее", "1"), ("Высокое", "0")];
const EFFECTS: Choices = &[("Низкое", "4"), ("Среднее", "2"), ("Высокое", "0")];
const SHADOWS: Choices = &[
    ("Выкл", "0"),
    ("Средние", "1"),
    ("Высокие", "2"),
    ("Ультра", "3"),
];
const GRASS: Choices = &[
    ("Выкл", "0"),
    ("Низкое", "1"),
    ("Среднее", "2"),
    ("Высокое", "3"),
    ("Ультра", "4"),
];
const UPSCALE: Choices = &[("Выкл", "0"), ("FSR", "1"), ("FSR + резкость", "2")];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    Performance,
    Competitive,
    Comfort,
    Quality,
}

impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Self::Competitive => "Соревновательный",
            Self::Performance => "Максимальный FPS",
            Self::Comfort => "Комфортный",
            Self::Quality => "Максимальное качество",
        }
    }
    pub const ALL: [Self; 4] = [
        Self::Competitive,
        Self::Performance,
        Self::Comfort,
        Self::Quality,
    ];

    pub fn settings(self) -> impl Iterator<Item = (&'static OptionSpec, &'static str)> {
        OPTIONS.iter().filter_map(move |spec| {
            let [performance, competitive, comfort, quality] = spec.presets?;
            let value = match self {
                Self::Performance => performance,
                Self::Competitive => competitive,
                Self::Comfort => comfort,
                Self::Quality => quality,
            };
            Some((spec, value))
        })
    }
}

pub struct OptionSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub choices: Choices,
    presets: Option<[&'static str; 4]>,
}

impl OptionSpec {
    const fn new(
        key: &'static str,
        label: &'static str,
        choices: Choices,
        presets: Option<[&'static str; 4]>,
    ) -> Self {
        Self {
            key,
            label,
            choices,
            presets,
        }
    }

    pub fn matches(&self, raw: &str, choice: &str) -> bool {
        if self.key == "setting.mat_viewportscale" {
            return raw
                .parse::<f64>()
                .is_ok_and(|scale| choice.parse() == Ok(scale));
        }
        raw == choice
            || (self.choices == SWITCH && matches!((raw, choice), ("true", "1") | ("false", "0")))
    }

    pub fn supported(&self, raw: &str) -> bool {
        if self.key == "setting.mat_viewportscale" {
            return raw.parse::<f64>().is_ok_and(|n| n > 0. && n <= 1.);
        }
        self.choices.iter().any(|(_, v)| self.matches(raw, v))
    }

    pub fn display(&self, raw: &str) -> String {
        if let Some((label, _)) = self.choices.iter().find(|(_, v)| self.matches(raw, v)) {
            return label.to_string();
        }
        if self.key == "setting.mat_viewportscale" && self.supported(raw) {
            return format!("{:.1}%", raw.parse::<f64>().unwrap() * 100.);
        }
        raw.to_owned()
    }

    pub fn encode(&self, original: &str, value: &str) -> Option<String> {
        if !self.supported(original) || !self.supported(value) {
            return None;
        }
        if matches!(original, "true" | "false") {
            return Some(self.matches(value, "1").to_string());
        }
        if self.choices == SWITCH {
            return Some(if self.matches(value, "1") { "1" } else { "0" }.into());
        }
        Some(value.into())
    }
}

// Preset columns: performance, competitive, comfort, quality. Leave scaling method and sync to the player.
#[rustfmt::skip]
pub const OPTIONS: &[OptionSpec] = &[
    OptionSpec::new("setting.mat_viewportscale", "Качество рендеринга", SCALE, Some(["0.75", "0.99", "1", "1"])),
    OptionSpec::new("setting.r_texture_stream_mip_bias", "Качество текстур", TEXTURES, Some(["2", "0", "0", "0"])),
    OptionSpec::new("setting.cl_globallight_shadow_mode", "Тени", SHADOWS, Some(["0", "0", "1", "3"])),
    OptionSpec::new("setting.useadvanced", "Расширенные настройки", SWITCH, Some(["1", "1", "1", "1"])),
    OptionSpec::new("setting.r_dota_fxaa", "Сглаживание FXAA", SWITCH, Some(["0", "1", "1", "1"])),
    OptionSpec::new("setting.r_dota_fsr_upsample", "FidelityFX Super Resolution", UPSCALE, None),
    OptionSpec::new("setting.mat_vsync", "Вертикальная синхронизация", SWITCH, None),
    OptionSpec::new("setting.cl_particle_fallback_base", "Качество эффектов", EFFECTS, Some(["4", "4", "2", "0"])),
    OptionSpec::new("setting.r_grass_quality", "Качество травы", GRASS, Some(["0", "0", "0", "4"])),
    OptionSpec::new("setting.r_ssao", "Контактные тени SSAO", SWITCH, Some(["0", "0", "0", "1"])),
    OptionSpec::new("setting.r_deferred_height_fog", "Объёмный туман", SWITCH, Some(["0", "0", "0", "1"])),
    OptionSpec::new("setting.r_deferred_specular", "Блики на поверхностях", SWITCH, Some(["0", "0", "0", "1"])),
    OptionSpec::new("setting.r_deferred_specular_bloom", "Свечение бликов", SWITCH, Some(["0", "0", "0", "1"])),
    OptionSpec::new("setting.r_dota_normal_maps", "Рельеф текстур", SWITCH, Some(["0", "0", "1", "1"])),
    OptionSpec::new("setting.dota_cheap_water", "Упрощённая вода", SWITCH, Some(["1", "1", "1", "0"])),
    OptionSpec::new("setting.dota_ambient_creatures", "Животные на карте", SWITCH, Some(["0", "0", "0", "1"])),
    OptionSpec::new("setting.dota_ambient_cloth", "Колыхание ткани", SWITCH, Some(["0", "0", "0", "1"])),
    OptionSpec::new("setting.r_dota_allow_wind_on_trees", "Ветер в деревьях", SWITCH, Some(["0", "0", "0", "1"])),
    OptionSpec::new("setting.dota_portrait_animate", "Анимация портрета", SWITCH, Some(["0", "0", "0", "1"])),
];

#[derive(Clone, Debug)]
pub struct VideoConfig {
    original: String,
    fields: BTreeMap<String, Range<usize>>,
}

const INVALID: &str = "Не удалось разобрать структуру video.txt";

use crate::keyvalues::{quoted, skip};
impl VideoConfig {
    pub fn parse(original: String) -> Result<Self, &'static str> {
        let (header, rest) = quoted(original.trim_start_matches('\u{feff}'))?;
        if !matches!(
            header.to_ascii_lowercase().as_str(),
            "video.cfg" | "config" | "videoconfig"
        ) {
            return Err("Неизвестный формат video.txt");
        }
        let mut rest = skip(rest).strip_prefix('{').ok_or(INVALID)?;
        let mut fields = BTreeMap::new();
        loop {
            if let Some(tail) = skip(rest).strip_prefix('}') {
                if !skip(tail).is_empty() {
                    return Err(INVALID);
                }
                break;
            }
            let (key, tail) = quoted(rest)?;
            let (value, tail) = quoted(tail)?;
            let end = original.len() - tail.len() - 1;
            let key = key.to_ascii_lowercase();
            if fields.insert(key.clone(), end - value.len()..end).is_some()
                && OPTIONS.iter().any(|s| s.key == key)
            {
                return Err("В video.txt есть повторяющиеся видеонастройки. Проверьте файл.");
            }
            rest = tail;
        }
        Ok(Self { original, fields })
    }

    pub fn matching_preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|preset| {
            preset.settings().all(|(spec, target)| {
                if spec.key == "setting.useadvanced" && self.get(spec.key).is_none() {
                    return true;
                }
                self.get(spec.key)
                    .is_some_and(|value| spec.matches(value, target))
            })
        })
    }

    pub fn original(&self) -> &str {
        &self.original
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .get(key)
            .map(|range| &self.original[range.clone()])
    }

    // Dota raises shaderquality when a preset enables normal maps.
    pub fn matches_shader_update(&self, now: &str) -> bool {
        let key = "setting.shaderquality";
        if self.get(key) != Some("0")
            || !matches!(
                (
                    self.get("setting.cl_globallight_shadow_mode"),
                    self.get("setting.cl_particle_fallback_base")
                ),
                (Some("1"), Some("2")) | (Some("3"), Some("0"))
            )
            || !matches!(self.get("setting.r_dota_normal_maps"), Some("true" | "1"))
        {
            return false;
        }
        let mut expected = self.original.clone();
        expected.replace_range(self.fields[key].clone(), "1");
        expected == now
    }

    pub fn edit(&self, changes: &Changes) -> Result<Self, &'static str> {
        let mut edits = Vec::new();
        for (&key, value) in changes {
            let spec = OPTIONS
                .iter()
                .find(|s| s.key == key)
                .ok_or("Недоступная настройка")?;
            let old = self.get(key).ok_or("В файле нет такой настройки")?;
            let encoded = spec.encode(old, value).ok_or("Недопустимое значение")?;
            edits.push((self.fields[key].clone(), encoded));
        }
        edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
        let mut next = self.original.clone();
        for (range, value) in edits {
            next.replace_range(range, &value);
        }
        Self::parse(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matching_preset_requires_all_settings() {
        for preset in Preset::ALL {
            let entries = preset
                .settings()
                .map(|(spec, value)| format!(r#""{}" "{}""#, spec.key, value))
                .collect::<Vec<_>>()
                .join(" ");
            let cfg = VideoConfig::parse(format!(r#""video.cfg" {{ {entries} }}"#)).unwrap();
            assert_eq!(cfg.matching_preset(), Some(preset));
            let partial =
                VideoConfig::parse(cfg.original().replace("setting.r_ssao", "unknown")).unwrap();
            assert_eq!(partial.matching_preset(), None);
        }
    }

    #[test]
    fn presets_use_editor_choices_and_leave_sync_and_upscaling_alone() {
        for (preset, scale, textures, shadows, fxaa, effects, water) in [
            (Preset::Performance, "0.75", "2", "0", "0", "4", "1"),
            (Preset::Competitive, "0.99", "0", "0", "1", "4", "1"),
            (Preset::Comfort, "1", "0", "1", "1", "2", "1"),
            (Preset::Quality, "1", "0", "3", "1", "0", "0"),
        ] {
            let mut keys = BTreeMap::new();
            for (spec, value) in preset.settings() {
                assert!(
                    spec.choices.iter().any(|&(_, v)| v == value),
                    "{}",
                    spec.key
                );
                assert!(keys.insert(spec.key, value).is_none());
            }
            assert_eq!(keys.len(), 17);
            assert_eq!(keys["setting.useadvanced"], "1");
            assert_eq!(keys["setting.r_texture_stream_mip_bias"], textures);
            assert_eq!(keys["setting.cl_globallight_shadow_mode"], shadows);
            assert_eq!(keys["setting.r_dota_fxaa"], fxaa);
            assert_eq!(keys["setting.cl_particle_fallback_base"], effects);
            assert_eq!(keys["setting.mat_viewportscale"], scale);
            assert_eq!(keys["setting.dota_cheap_water"], water);
            assert!(!keys.contains_key("setting.mat_vsync"));
            assert!(!keys.contains_key("setting.r_dota_fsr_upsample"));
        }
    }

    #[test]
    fn patches_only_known_values_and_preserves_format() {
        let source = "\u{feff}\"video.cfg\"\r\n{\r\n // тест\r\n \"setting.r_ssao\"\t\"true\" // true\r\n \"Unknown\" \"a\\\"b\"\r\n \"setting.mat_viewportscale\" \"0.982456\"\r\n \"setting.mat_vsync\" \"1\"\r\n}";
        let cfg = VideoConfig::parse(source.into()).unwrap();
        let new = cfg
            .edit(&Changes::from([
                ("setting.r_ssao", "0".into()),
                ("setting.mat_viewportscale", "0.85".into()),
                ("setting.mat_vsync", "0".into()),
            ]))
            .unwrap();
        assert_eq!(
            new.original(),
            source
                .replace("\"true\"", "\"false\"")
                .replace("0.982456", "0.85")
                .replace("\"1\"", "\"0\"")
        );
        assert_eq!(new.get("setting.r_ssao"), Some("false"));
    }

    #[test]
    fn every_choice_round_trips_in_its_original_format() {
        let mut keys = std::collections::BTreeSet::new();
        for spec in OPTIONS {
            assert!(keys.insert(spec.key));
            let original = if spec.choices == SWITCH {
                "false"
            } else {
                spec.choices[0].1
            };
            let cfg =
                VideoConfig::parse(format!(r#""video.cfg" {{ "{}" "{original}" }}"#, spec.key))
                    .unwrap();
            for &(label, choice) in spec.choices {
                let next = cfg
                    .edit(&Changes::from([(spec.key, choice.to_owned())]))
                    .unwrap();
                let raw = next.get(spec.key).unwrap();
                assert!(spec.matches(raw, choice), "{}", spec.key);
                assert_eq!(spec.display(raw), label);
                if spec.choices == SWITCH {
                    assert!(matches!(raw, "true" | "false"));
                }
                let restored = next
                    .edit(&Changes::from([(spec.key, original.to_owned())]))
                    .unwrap();
                assert_eq!(restored.original(), cfg.original());
            }
        }
    }

    #[test]
    fn invalid_or_ambiguous_documents_are_rejected() {
        for s in [
            r#""video.cfg" { "setting.mat_vsync" "1" "SETTING.MAT_VSYNC" "0" }"#,
            r#""config" { "a" "2" "#,
            r#""config" { "other" { "setting.r_ssao" "0" } }"#,
            r#""other" {}"#,
            r#""config" {} x"#,
        ] {
            assert!(VideoConfig::parse(s.into()).is_err());
        }
    }

    #[test]
    fn edits_never_insert_keys_or_overwrite_unrecognized_values() {
        let cfg = VideoConfig::parse(r#""video.cfg" { "setting.mat_vsync" "2" "setting.mat_viewportscale" "1.000000" "VendorID" "42" }"#.into()).unwrap();
        for (key, value) in [
            ("setting.mat_vsync", "0"),
            ("setting.r_ssao", "0"),
            ("vendorid", "1"),
            ("setting.mat_viewportscale", "1.1"),
            ("setting.mat_viewportscale", "NaN"),
            ("setting.mat_viewportscale", "0.5\""),
        ] {
            assert!(cfg.edit(&Changes::from([(key, value.into())])).is_err());
        }
        assert!(OPTIONS[0].matches("1.000000", "1"));
    }
}
