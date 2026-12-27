use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

use application::Document;
use domain::settings::TEAM_COLORS;
use domain::settings::{Draft, Optimization, SETTINGS};
use std::sync::Arc;

const START: &str = "// BEGIN managed Dota settings";
const END: &str = "// END managed Dota settings";

const MODE_PREFIX: &str = "// Kadroskop optimization";
fn mode_block(mode: Optimization, eol: &str, manual_models: bool, version: u8) -> String {
    let id = match mode {
        Optimization::Off => return String::new(),
        Optimization::Light => "light",
        Optimization::Aggressive if manual_models => "aggressive-manual-models",
        Optimization::Aggressive => "aggressive",
    };
    let mut block = format!("{MODE_PREFIX} v{version} {id}{eol}");
    if version == 1 && mode == Optimization::Aggressive {
        for (key, value) in TEAM_COLORS {
            block.push_str(&format!("{key} {value}{eol}"));
        }
    }
    for (key, value) in mode.legacy_commands() {
        if (manual_models && key == Optimization::MODELS)
            || (version == 3 && mode.override_for(key).is_none())
        {
            continue;
        }
        block.push_str(&format!("{key} {value}{eol}"));
    }
    block
}

fn separate_mode(block: &str) -> io::Result<(&str, Optimization, bool)> {
    if !block.contains(MODE_PREFIX) {
        return Ok((block, Optimization::Off, false));
    }
    for (mode, manual_models, version) in [
        (Optimization::Light, false, 1),
        (Optimization::Aggressive, false, 3),
        (Optimization::Aggressive, true, 3),
        (Optimization::Aggressive, false, 2),
        (Optimization::Aggressive, true, 2),
        (Optimization::Aggressive, false, 1),
        (Optimization::Aggressive, true, 1),
    ] {
        for eol in ["\n", "\r\n"] {
            if let Some(base) = block.strip_suffix(&mode_block(mode, eol, manual_models, version))
                && base.ends_with('\n')
                && !base.contains(MODE_PREFIX)
            {
                return Ok((base, mode, version == 1 && mode == Optimization::Aggressive));
            }
        }
    }
    Err(io::Error::other(
        "Блок оптимизации изменён вручную. Проверьте autoexec.cfg.",
    ))
}

#[cfg(any(target_os = "linux", windows))]
pub(super) const SERIES_BACKUP: &str = "autoexec.cfg.kadroskop-series.bak";

#[cfg(any(target_os = "linux", windows))]
pub(super) fn without_mode(text: &str) -> io::Result<Option<String>> {
    let (before, block, after) = split(text)?;
    let (manual, mode, _) = separate_mode(block)?;
    if mode == Optimization::Off {
        return Ok(None);
    }
    Ok(Some(format!("{before}{START}{manual}{END}{after}")))
}

const MARKER: &str = "// Kadroskop minimal effects";
fn effects_block(eol: &str) -> String {
    let mut result = format!("{MARKER}{eol}");
    for (key, value) in domain::settings::MINIMAL_EFFECTS {
        result.push_str(&format!("{key} {value}{eol}"));
    }
    result
}

fn separate_effects(block: &str) -> io::Result<(&str, bool)> {
    if !block.contains(MARKER) {
        return Ok((block, false));
    }
    for eol in ["\n", "\r\n"] {
        if let Some(base) = block.strip_suffix(&effects_block(eol))
            && base.ends_with('\n')
            && !base.contains(MARKER)
        {
            return Ok((base, true));
        }
    }
    Err(io::Error::other(
        "Блок «Минимум эффектов» изменён вручную. Проверьте autoexec.cfg.",
    ))
}

#[derive(Clone)]
pub struct Config {
    path: PathBuf,
    original: Option<String>,
    pub values: Draft,
    minimal: bool,
    mode: Optimization,
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(not(windows))]
pub(super) fn steam_roots() -> Vec<PathBuf> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return vec![];
    };
    [
        ".local/share/Steam",
        ".steam/steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ]
    .iter()
    .map(|dir| home.join(dir))
    .collect()
}

#[cfg(windows)]
pub(super) fn steam_roots() -> Vec<PathBuf> {
    use std::{os::windows::process::CommandExt, process::Command};
    let mut roots = Vec::new();
    if let Ok(out) = Command::new("reg.exe")
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
        .creation_flags(0x08000000)
        .output()
        && let Some((_, path)) = String::from_utf8_lossy(&out.stdout).split_once("REG_SZ")
    {
        roots.push(PathBuf::from(path.trim()));
    }
    roots.extend(
        ["ProgramFiles(x86)", "ProgramFiles"]
            .into_iter()
            .filter_map(env::var_os)
            .map(|p| PathBuf::from(p).join("Steam")),
    );
    roots
}

fn library_path(line: &str) -> Option<PathBuf> {
    let path = line
        .trim()
        .strip_prefix(r#""path""#)?
        .trim()
        .strip_prefix('"')?
        .strip_suffix('"')?;
    Some(PathBuf::from(path.replace(r"\\", r"\")))
}

fn libraries() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for root in steam_roots() {
        if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            paths.extend(text.lines().filter_map(library_path));
        }
        paths.push(root);
    }
    paths
}

pub(super) fn locate() -> io::Result<PathBuf> {
    if let Some(root) = env::var_os("DOTA_DIR") {
        let cfg = PathBuf::from(root).join("game/dota/cfg");
        if cfg.is_dir() {
            return Ok(cfg.join("autoexec.cfg"));
        }
        return Err(io::Error::other("Проверьте путь DOTA_DIR"));
    }
    let mut found = false;
    for root in libraries() {
        let apps = root.join("steamapps");
        let Ok(manifest) = fs::read_to_string(apps.join("appmanifest_570.acf")) else {
            continue;
        };
        found = true;
        let ready = manifest.lines().any(|line| {
            line.trim()
                .strip_prefix("\"StateFlags\"")
                .is_some_and(|v| v.trim() == "\"4\"")
        });
        let cfg = apps.join("common/dota 2 beta/game/dota/cfg");
        if ready && cfg.is_dir() {
            return Ok(cfg.join("autoexec.cfg"));
        }
    }
    Err(io::Error::other(if found {
        "Steam ещё не завершил установку или обновление Dota 2"
    } else {
        "Dota 2 не найдена в библиотеках Steam"
    }))
}

fn split(text: &str) -> io::Result<(&str, &str, &str)> {
    if !text.contains(START) && !text.contains(END) {
        return Ok((text, "", ""));
    }
    let error = || io::Error::other("Проверьте границы блока настроек в autoexec.cfg");
    let (before, rest) = text.split_once(START).ok_or_else(error)?;
    let (block, after) = rest.split_once(END).ok_or_else(error)?;
    if text.matches(START).count() != 1
        || text.matches(END).count() != 1
        || (!before.is_empty() && !before.ends_with('\n'))
        || !block.starts_with(['\r', '\n'])
        || !block.ends_with('\n')
    {
        return Err(error());
    }
    Ok((before, block, after))
}

pub fn load() -> io::Result<Arc<dyn Document>> {
    Ok(Arc::new(Config::open(locate()?)?))
}

impl Document for Config {
    fn values(&self) -> &Draft {
        &self.values
    }
    fn minimal_effects(&self) -> bool {
        self.minimal
    }
    fn optimization(&self) -> Optimization {
        self.mode
    }
    fn save(
        &self,
        changes: Draft,
        minimal: bool,
        mode: Optimization,
    ) -> io::Result<Arc<dyn Document>> {
        if locate()? != self.path {
            return Err(io::Error::other("Путь к игре изменился. Повторите поиск"));
        }
        Ok(Arc::new(self.clone().write_mode(changes, minimal, mode)?))
    }
}
impl Config {
    fn open(path: PathBuf) -> io::Result<Self> {
        let original = read(&path)?;
        // Show the saved mode even while the benchmark is using a temporary file.
        #[cfg(any(target_os = "linux", windows))]
        let original = match read(&path.with_file_name(SERIES_BACKUP))? {
            Some(saved) if original.is_some() && without_mode(&saved)? == original => Some(saved),
            _ => original,
        };
        let (_, block, _) = split(original.as_deref().unwrap_or_default())?;
        let (block, mode, legacy) = separate_mode(block)?;
        let (block, minimal) = separate_effects(block)?;
        let mut values = Draft::new();
        for line in block.lines().filter(|l| !l.trim().is_empty()) {
            let Some((key, value)) = line.split_once(' ') else {
                return Err(io::Error::other("Неизвестная строка в блоке настроек"));
            };
            let Some(setting) = SETTINGS.iter().find(|s| s.key == key) else {
                return Err(io::Error::other("Неизвестная настройка в блоке"));
            };
            let value = value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(value);
            let value = setting
                .parse(value)
                .ok_or_else(|| io::Error::other("Некорректное значение в блоке настроек"))?;
            values.insert(setting.key, Some(value));
        }
        if legacy {
            for &(key, value) in TEAM_COLORS {
                values.insert(key, Some(value.into()));
            }
        }
        Ok(Self {
            path,
            original,
            values,
            minimal,
            mode,
        })
    }

    #[cfg(test)]
    fn write(self, changes: Draft) -> io::Result<Self> {
        let minimal = self.minimal;
        self.write_with_effects(changes, minimal)
    }
    #[cfg(test)]
    fn write_with_effects(self, changes: Draft, minimal: bool) -> io::Result<Self> {
        let mode = self.mode;
        self.write_mode(changes, minimal, mode)
    }
    fn write_mode(self, mut changes: Draft, minimal: bool, mode: Optimization) -> io::Result<Self> {
        #[cfg(any(target_os = "linux", windows))]
        if self.path.with_file_name(SERIES_BACKUP).try_exists()? {
            return Err(io::Error::other(
                "Дождитесь завершения сравнения или восстановите настройки в разделе тестирования.",
            ));
        }
        let dir = self.path.parent().unwrap();
        if self.path.is_symlink() || read(&self.path)? != self.original {
            return Err(io::Error::other(
                "Файл изменён или является ссылкой. Повторите поиск",
            ));
        }
        let text = self.original.as_deref().unwrap_or_default();
        let (before, block, after) = split(text)?;
        let (block, _, legacy) = separate_mode(block)?;
        if legacy {
            for &(key, value) in TEAM_COLORS {
                changes.entry(key).or_insert_with(|| Some(value.into()));
            }
        }
        let (block, _) = separate_effects(block)?;
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut output = before.to_owned();
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str(eol);
        }
        output.push_str(START);
        if block.is_empty() {
            output.push_str(eol);
        }
        // Keep untouched assignments verbatim, including duplicates and quoted legacy values.
        for line in block.split_inclusive('\n') {
            if !line
                .split_once(' ')
                .is_some_and(|(key, _)| changes.contains_key(key))
            {
                output.push_str(line);
            }
        }
        let manual_models = changes
            .get(Optimization::MODELS)
            .or_else(|| self.values.get(Optimization::MODELS))
            .is_some_and(Option::is_some);
        for (key, value) in changes {
            let setting = SETTINGS
                .iter()
                .find(|s| s.key == key)
                .ok_or_else(|| io::Error::other("Неизвестная настройка"))?;
            if let Some(raw) = value {
                let value = setting
                    .parse_input(&raw)
                    .ok_or_else(|| io::Error::other(format!("Нельзя записать значение {key}")))?;
                output.push_str(&format!("{key} {value}{eol}"));
            }
        }
        if minimal {
            output.push_str(&effects_block(eol));
        }
        output.push_str(&mode_block(
            mode,
            eol,
            manual_models,
            if mode == Optimization::Light { 1 } else { 3 },
        ));
        output.push_str(END);
        output.push_str(if block.is_empty() { eol } else { after });
        let mut next = NamedTempFile::new_in(dir)?;
        next.write_all(output.as_bytes())?;
        if self.original.is_some() {
            let mut backup = tempfile::Builder::new()
                .prefix("autoexec.cfg.")
                .suffix(".bak")
                .tempfile_in(dir)?;
            backup.write_all(text.as_bytes())?;
            backup.keep()?;
            next.as_file()
                .set_permissions(fs::metadata(&self.path)?.permissions())?;
            next.persist(&self.path)?;
        } else {
            next.persist_noclobber(&self.path)?;
        }
        Self::open(self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_custom_commands_and_backs_up_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let original = "bind x jump\r\nfps_max 90";
        fs::write(&path, original).unwrap();
        let cfg = Config::open(path.clone())
            .unwrap()
            .write(Draft::from([("fps_max", Some("144".into()))]))
            .unwrap();
        assert_eq!(cfg.values["fps_max"], Some("144".into()));
        assert!(
            fs::read_dir(dir.path())
                .unwrap()
                .flatten()
                .any(|e| fs::read_to_string(e.path()).unwrap() == original)
        );
        cfg.write(Draft::from([("fps_max", None)])).unwrap();
        let text = fs::read_to_string(path).unwrap();
        assert!(text.starts_with(original));
        assert!(!text.contains("144"));
    }
    #[test]
    fn preserves_legacy_assignments_until_explicit_removal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let original = format!(
            "r_ssao 1\r\n{START}\r\nr_ssao \"1\"\r\ndota_enemy_color \"001 2 3\"\r\nr_ssao 0\r\nr_dynamiclighting 0\r\nmap_enable_portrait_worlds 1\r\n{END}\r\nbind x jump"
        );
        fs::write(&path, &original).unwrap();
        let cfg = Config::open(path.clone()).unwrap();
        for key in ["r_ssao", "r_dynamiclighting"] {
            assert!(
                cfg.clone()
                    .write(Draft::from([(key, Some("1".into()))]))
                    .is_err()
            );
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        let cfg = cfg
            .write(Draft::from([("fps_max", Some("144".into()))]))
            .unwrap();
        let expected = original.replace(END, &format!("fps_max 144\r\n{END}"));
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        cfg.write(Draft::from([("r_ssao", None)])).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            expected
                .replace("r_ssao \"1\"\r\n", "")
                .replace("r_ssao 0\r\n", "")
        );
    }

    #[test]
    fn menu_scenes_toggle_and_reset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let key = "map_enable_portrait_worlds";
        let mut cfg = Config::open(path.clone()).unwrap();
        for value in [Some("0"), Some("1"), None] {
            cfg = cfg
                .write(Draft::from([(key, value.map(String::from))]))
                .unwrap();
            assert_eq!(cfg.values.get(key).and_then(|v| v.as_deref()), value);
            assert_eq!(
                fs::read_to_string(&path).unwrap().matches(key).count(),
                usize::from(value.is_some())
            );
        }
    }

    #[test]
    fn legacy_colors_migrate_and_reset_independently() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let old = mode_block(Optimization::Aggressive, "\r\n", false, 1);
        fs::write(&path, format!("{START}\r\nfps_max 60\r\n{old}{END}\r\n")).unwrap();
        let cfg = Config::open(path.clone()).unwrap();
        assert_eq!(cfg.values["dota_enemy_color"].as_deref(), Some("255 0 255"));
        let cfg = cfg
            .write_mode(Draft::new(), false, Optimization::Light)
            .unwrap();
        assert_eq!(
            cfg.values["dota_friendly_color"].as_deref(),
            Some("0 255 255")
        );
        let cfg = cfg
            .write_mode(
                Draft::from([("dota_enemy_color", Some("255 100 80".into()))]),
                false,
                Optimization::Aggressive,
            )
            .unwrap();
        assert_eq!(
            cfg.values["dota_enemy_color"].as_deref(),
            Some("255 100 80")
        );
        assert_eq!(
            fs::read_to_string(&path)
                .unwrap()
                .matches("dota_enemy_color")
                .count(),
            1
        );
        let cfg = cfg
            .write(TEAM_COLORS.iter().map(|&(k, _)| (k, None)).collect())
            .unwrap();
        assert_eq!(cfg.mode, Optimization::Aggressive);
        assert!(fs::read_to_string(&path).unwrap().contains("fps_max 60"));
        for &(key, _) in TEAM_COLORS {
            assert!(!fs::read_to_string(&path).unwrap().contains(key));
        }
    }
    #[test]
    fn v2_upgrade_keeps_manual_interface_choices() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let old = mode_block(Optimization::Aggressive, "\n", false, 2);
        fs::write(
            &path,
            format!("{START}\nr_draw_selected_ring 1\n{old}{END}\n"),
        )
        .unwrap();
        let cfg = Config::open(path.clone()).unwrap();
        cfg.write(Draft::from([("fps_max", Some("120".into()))]))
            .unwrap();
        let text = fs::read_to_string(path).unwrap();
        assert!(text.contains("v3 aggressive"));
        assert!(text.contains("r_draw_selected_ring 1"));
        assert!(!text.contains("r_draw_selected_ring 0"));
        assert!(!text.contains("violence_hblood"));
        assert!(!text.contains("con_enable"));
    }
    #[test]
    fn aggressive_allows_explicit_models_and_restores_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let mut cfg = Config::open(path.clone())
            .unwrap()
            .write_mode(Draft::new(), false, Optimization::Aggressive)
            .unwrap();
        let key = Optimization::MODELS;
        for value in [Some("1"), Some("0"), Some("1"), None] {
            cfg = cfg
                .write(Draft::from([(key, value.map(String::from))]))
                .unwrap();
            assert_eq!(cfg.mode, Optimization::Aggressive);
            assert_eq!(cfg.values.get(key).and_then(|v| v.as_deref()), value);
            let text = fs::read_to_string(&path).unwrap();
            assert_eq!(text.matches(key).count(), 1);
            assert!(text.contains(&format!("{key} {}", value.unwrap_or("0"))));
            assert!(text.contains("cl_particle_fallback_base 4"));
        }
    }

    #[test]
    fn modes_switch_without_losing_manual_settings_or_existing_effects() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let text = format!(
            "echo start\r\n{START}\r\nfps_max 60\r\nr_draw_selected_ring 1\r\n{END}\r\necho end"
        );
        fs::write(&path, &text).unwrap();
        let cfg = Config::open(path.clone())
            .unwrap()
            .write_mode(Draft::new(), true, Optimization::Aggressive)
            .unwrap();
        assert_eq!(cfg.mode, Optimization::Aggressive);
        assert!(cfg.minimal);
        assert_eq!(cfg.values["r_draw_selected_ring"].as_deref(), Some("1"));
        let full = fs::read_to_string(&path).unwrap();
        assert!(full.contains("map_enable_portrait_worlds 0\r\n"));
        let cfg = cfg
            .write_mode(Draft::new(), true, Optimization::Light)
            .unwrap();
        assert_eq!(cfg.mode, Optimization::Light);
        let light = fs::read_to_string(&path).unwrap();
        assert!(!light.contains("map_enable_portrait_worlds"));
        assert_eq!(light.matches("r_ssao 0").count(), 1);
        cfg.write_mode(Draft::new(), false, Optimization::Off)
            .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        fs::write(&path, full.replace("r_ssao 0", "r_ssao 1")).unwrap();
        assert!(Config::open(path).is_err());
    }
    #[test]
    fn effects_roundtrip_preserves_manual_values_and_detects_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let text = format!(
            "bind x jump\r\n{START}\r\nviolence_hblood \"1\"\r\nfps_max 144\r\n{END}\r\necho ok"
        );
        fs::write(&path, &text).unwrap();
        let cfg = Config::open(path.clone())
            .unwrap()
            .write_with_effects(Draft::new(), true)
            .unwrap();
        assert!(cfg.minimal);
        assert_eq!(cfg.values["violence_hblood"].as_deref(), Some("1"));
        let enabled = fs::read_to_string(&path).unwrap();
        assert!(enabled.contains("dota_disable_particle_lights 1\r\n"));
        cfg.write_with_effects(Draft::new(), false).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        fs::write(
            &path,
            enabled.replace("violence_agibs 0", "violence_agibs 1"),
        )
        .unwrap();
        assert!(Config::open(path).is_err());
    }
    #[test]
    fn menu_and_camera_are_independent_of_match_fps_and_effects_block() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let changes = Draft::from([
            ("fps_max", Some("144".into())),
            ("fps_max_ui", Some("60".into())),
            ("dota_screen_shake", Some("0".into())),
            ("dota_hud_reduced_flash", Some("1".into())),
            ("cl_ragdoll_limit", Some("0".into())),
            ("dota_camera_deatheffect", Some("0".into())),
            ("dota_health_bar_hurt_effect", Some("0".into())),
        ]);
        let cfg = Config::open(path)
            .unwrap()
            .write_with_effects(changes.clone(), true)
            .unwrap();
        assert_eq!(cfg.values, changes);
        assert!(
            cfg.clone()
                .write(Draft::from([("fps_max_ui", Some("-1".into()))]))
                .is_err()
        );
        let cfg = cfg
            .write_with_effects(Draft::from([("fps_max_ui", None)]), false)
            .unwrap();
        assert_eq!(cfg.values["fps_max"].as_deref(), Some("144"));
        assert!(!cfg.values.contains_key("fps_max_ui"));
        assert_eq!(cfg.values["dota_screen_shake"].as_deref(), Some("0"));
    }
    #[test]
    fn steam_paths() {
        assert_eq!(
            library_path(r#""path" "D:\\Steam Library""#),
            Some(PathBuf::from(r"D:\Steam Library"))
        );
        assert_eq!(
            library_path(r#""path" "/mnt/Steam Library""#),
            Some(PathBuf::from("/mnt/Steam Library"))
        );
    }
    #[test]
    fn rejects_external_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autoexec.cfg");
        let cfg = Config::open(path.clone()).unwrap();
        fs::write(&path, "custom").unwrap();
        assert!(cfg.write(Draft::new()).is_err());
    }
}
