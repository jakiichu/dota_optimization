mod catalog;
mod optimization;
pub use optimization::{Optimization, TEAM_COLORS};
mod guide;
pub const MINIMAL_EFFECTS: &[(&str, &str)] = &[
    ("dota_disable_particle_lights", "1"),
    ("violence_ablood", "0"),
    ("violence_agibs", "0"),
    ("violence_hblood", "0"),
    ("violence_hgibs", "0"),
];

pub fn effect_override(key: &str) -> Option<&'static str> {
    MINIMAL_EFFECTS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}
pub use catalog::{GROUPS, SETTINGS};
use std::collections::BTreeMap;
pub type Draft = BTreeMap<&'static str, Option<String>>;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Toggle,
    Number,
    Color,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Standard,
    Developer,
    Missing,
    Command,
}

pub struct Setting {
    pub availability: Availability,
    pub group: usize,
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
}
impl Setting {
    const fn new(
        group: usize,
        key: &'static str,
        label: &'static str,
        kind: Kind,
        availability: Availability,
    ) -> Self {
        Self {
            group,
            key,
            label,
            kind,
            availability,
        }
    }
    pub fn toggle_value(&self, enabled: bool) -> &'static str {
        let inverted = self.key == "dota_disable_particle_lights";
        if enabled != inverted { "1" } else { "0" }
    }

    pub fn editable(&self) -> bool {
        self.availability == Availability::Standard
            || self.key == "map_enable_portrait_worlds"
            || TEAM_COLORS.iter().any(|(key, _)| *key == self.key)
    }
    pub fn parse_input(&self, raw: &str) -> Option<String> {
        if !self.editable() {
            return None;
        }
        self.parse(raw).filter(|v| self.accepts(v))
    }

    pub fn parse(&self, raw: &str) -> Option<String> {
        match self.kind {
            Kind::Toggle if matches!(raw, "0" | "1") => Some(raw.into()),
            Kind::Color => {
                let rgb = raw
                    .split_ascii_whitespace()
                    .map(str::parse::<u8>)
                    .collect::<Result<Vec<_>, _>>()
                    .ok()?;
                (rgb.len() == 3).then(|| format!("{} {} {}", rgb[0], rgb[1], rgb[2]))
            }
            Kind::Number if matches!(self.key, "fps_max" | "fps_max_ui" | "cl_ragdoll_limit") => {
                Some(raw.parse::<u16>().ok()?.to_string())
            }
            Kind::Number if raw.parse::<f64>().is_ok_and(f64::is_finite) => Some(raw.into()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GROUPS;
    use super::SETTINGS;
    #[test]
    fn catalog_has_unique_keys_and_valid_groups() {
        let mut keys = std::collections::HashSet::new();
        for setting in SETTINGS {
            assert!(keys.insert(setting.key));
            assert!(setting.group < GROUPS.len());
            if setting.kind != super::Kind::Toggle {
                let guide = setting.guide().expect("missing input guide");
                for (_, v) in guide.choices {
                    assert!(setting.parse(v).is_some() && setting.accepts(v));
                }
            }
        }
    }

    #[test]
    fn audit_limits_edits_to_standard_variables_and_menu_scenes() {
        use super::Availability::*;
        for (status, count) in [(Standard, 15), (Developer, 52), (Missing, 11), (Command, 1)] {
            assert_eq!(
                SETTINGS.iter().filter(|s| s.availability == status).count(),
                count
            );
        }
        for setting in SETTINGS {
            assert_eq!(
                setting.parse_input("1").is_some(),
                setting.availability == Standard
                    || matches!(
                        setting.key,
                        "map_enable_portrait_worlds" | "dota_unit_use_player_color"
                    ),
                "{}",
                setting.key
            );
        }
    }

    #[test]
    fn particle_light_switch_matches_its_positive_label() {
        let get = |key: &str| SETTINGS.iter().find(|s| s.key == key).unwrap();
        assert_eq!(get("dota_disable_particle_lights").toggle_value(true), "0");
        assert_eq!(get("dota_disable_particle_lights").toggle_value(false), "1");
        assert_eq!(get("con_enable").toggle_value(true), "1");
    }

    #[test]
    fn validates_numbers_and_colors() {
        let parse =
            |key: &str, value: &str| SETTINGS.iter().find(|s| s.key == key).unwrap().parse(value);
        assert!(parse("fps_max", "-1").is_none());
        assert!(parse("sc_shadow_depth_bias", "0.25").is_some());
        assert!(parse("sc_shadow_depth_bias", "NaN").is_none());
        assert!(parse("dota_enemy_color", "255 12 0").is_some());
        assert!(parse("dota_enemy_color", "256 12 0").is_none());
        assert!(parse("dota_enemy_color", "0 0 0;quit").is_none());
    }
}
