mod catalog;
mod guide;
pub use catalog::{GROUPS, SETTINGS};
use std::collections::BTreeMap;
pub type Draft = BTreeMap<&'static str, Option<String>>;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Toggle,
    Number,
    Color,
}
pub struct Setting {
    pub group: usize,
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
}
impl Setting {
    const fn new(group: usize, key: &'static str, label: &'static str, kind: Kind) -> Self {
        Self {
            group,
            key,
            label,
            kind,
        }
    }
    pub fn parse_input(&self, raw: &str) -> Option<String> {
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
            Kind::Number if self.key == "fps_max" => Some(raw.parse::<u16>().ok()?.to_string()),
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
