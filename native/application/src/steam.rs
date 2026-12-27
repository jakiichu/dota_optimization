use std::{io, path::PathBuf, sync::Arc};

pub const FILES: &[(&str, &str)] = &[
    ("Графика", "local/cfg/video.txt"),
    ("Настройки игры", "remote/user_convars.vcfg"),
    ("Привязки клавиш", "remote/user_keys.vcfg"),
    ("Раскладка Dota", "remote/cfg/dotakeys_personal.lst"),
    ("Сетка героев", "remote/cfg/hero_grid_config.json"),
    ("Группы управления", "remote/scripts/control_groups.txt"),
    (
        "Настройки магазина",
        "remote/scripts/item_suggest_preference.txt",
    ),
    ("Фильтры арсенала", "remote/cfg/dota_armory_filters.txt"),
];

#[derive(Clone, Default)]
pub struct Profile {
    pub name: String,
    pub steam_id: String,
    pub avatar: Option<PathBuf>,
    pub recent: bool,
}

#[derive(Clone)]
pub struct Account {
    pub profile: Profile,
    pub path: PathBuf,
    pub label: String,
    pub launch: Result<String, String>,
    pub files: Vec<usize>,
}
pub trait Plan: Send + Sync {
    fn summary(&self) -> String;
    fn apply(&self) -> io::Result<String>;
}
pub type Preview = Arc<dyn Plan>;
#[derive(Clone, Copy)]
pub struct Store {
    pub scan: fn() -> io::Result<Vec<Account>>,
    pub running: fn() -> io::Result<bool>,
    pub play: fn(&Account, Option<&str>, bool) -> io::Result<String>,
    pub save_launch: fn(&Account, &str, bool) -> io::Result<String>,
    pub transfer: fn(&Account, &Account, &[usize]) -> io::Result<Preview>,
}

pub const FLAGS: &[(&str, &str)] = &[
    ("-novid", "Пропустить вступительный ролик"),
    ("-console", "Открывать консоль при запуске"),
    ("-vulkan", "Использовать Vulkan"),
    ("-dx11", "Использовать DirectX 11 на Windows"),
    ("-windowed", "Оконный режим"),
    ("-fullscreen", "Полноэкранный режим"),
];

pub fn tokens(line: &str) -> Vec<&str> {
    let mut quoted = false;
    let mut escaped = false;
    line.split(|c: char| {
        if escaped {
            escaped = false;
            return false;
        }
        if c == '\\' {
            escaped = true;
            return false;
        }
        if c == '"' {
            quoted = !quoted;
        }
        !quoted && c.is_whitespace()
    })
    .filter(|s| !s.is_empty())
    .collect()
}

pub fn toggle(line: &str, flag: &str) -> String {
    let mut args = tokens(line);
    let remove = args.iter().any(|a| a.eq_ignore_ascii_case(flag));
    let opposite = match flag {
        "-dx11" => "-vulkan",
        "-vulkan" => "-dx11",
        "-windowed" => "-fullscreen",
        "-fullscreen" => "-windowed",
        _ => "",
    };
    args.retain(|a| !a.eq_ignore_ascii_case(flag) && (remove || !a.eq_ignore_ascii_case(opposite)));
    if !remove {
        args.push(flag);
    }
    args.join(" ")
}

pub fn analysis(line: &str) -> Vec<String> {
    let args = tokens(line);
    let mut result = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for arg in &args {
        let key = arg.to_ascii_lowercase();
        if !key.starts_with(['-', '+']) {
            continue;
        }
        if !seen.insert(key.clone()) {
            result.push(format!("Повтор · {arg}"));
            continue;
        }
        let explanation = match key.as_str() {
            "-high" => "Высокий приоритет процесса. Сравните плавность с этим флагом и без него.",
            "-threads" => "Ручное число потоков. Проверьте автоматический выбор движка.",
            "+fps_max" | "+fps_max_ui" => "Проверьте, нет ли другого лимита в «Оптимизация».",
            "-autoconfig" => "Может сбрасывать ваши видеонастройки при запуске.",
            "-noborder" => "Убирает рамку окна.",
            "+exec" => "Загружает дополнительный конфиг.",
            _ => FLAGS
                .iter()
                .find(|(k, _)| *k == key)
                .map_or("Назначение не проверено. Параметр сохранится.", |(_, v)| *v),
        };
        result.push(format!("{arg} · {explanation}"));
    }
    for (a, b) in [("-dx11", "-vulkan"), ("-windowed", "-fullscreen")] {
        if seen.contains(a) && seen.contains(b) {
            result.push(format!("Конфликт · {a} и {b}"));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flags_respect_quotes_and_duplicates() {
        let line = r#"-language "a -novid b" -NOVId -novid"#;
        assert_eq!(toggle(line, "-novid"), r#"-language "a -novid b""#);
        assert_eq!(toggle("-dx11 -high", "-vulkan"), "-high -vulkan");
        assert_eq!(toggle("", "-novid"), "-novid");
        assert!(
            analysis("-dx11 -vulkan")
                .iter()
                .any(|s| s.contains("Конфликт"))
        );
    }
}

#[cfg(target_os = "linux")]
pub fn mango_prefix(flatpak: bool) -> String {
    let base = if flatpak {
        ".var/app/com.valvesoftware.Steam/data"
    } else {
        ".local/share"
    };
    format!(
        "MANGOHUD=1 MANGOHUD_CONFIG=no_display,log_interval=0,log_duration=180,control=kadroskop-%p,output_folder=\"$HOME/{base}/kadroskop\" %command%"
    )
}
#[cfg(target_os = "linux")]
pub fn mango_toggle(line: &str, flatpak: bool) -> Option<String> {
    let prefix = mango_prefix(flatpak);
    if line == prefix {
        return Some(String::new());
    }
    if let Some(args) = line.strip_prefix(&format!("{prefix} ")) {
        return Some(args.to_owned());
    }
    if line.contains("%command%")
        || line.contains("MANGOHUD")
        || line.contains([';', '&', '|', '$', '`', '<', '>', '\\', '\n', '\r'])
    {
        return None;
    }
    Some(if line.is_empty() {
        prefix
    } else {
        format!("{prefix} {line}")
    })
}
#[cfg(target_os = "linux")]
#[test]
fn mango_preserves_flags() {
    for flatpak in [true, false] {
        let wrapped = mango_toggle("-novid", flatpak).unwrap();
        assert_eq!(
            mango_toggle(&toggle(&wrapped, "-console"), flatpak).unwrap(),
            "-novid -console"
        );
        assert_eq!(
            mango_toggle(&mango_toggle("", flatpak).unwrap(), flatpak).unwrap(),
            ""
        );
        assert!(mango_toggle("gamemoderun %command%", flatpak).is_none());
    }
}
