use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

use application::Document;
use domain::settings::{Draft, SETTINGS};
use std::sync::Arc;

const START: &str = "// BEGIN managed Dota settings";
const END: &str = "// END managed Dota settings";

#[derive(Clone)]
pub struct Config {
    path: PathBuf,
    original: Option<String>,
    pub values: Draft,
}

fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(not(windows))]
fn steam_roots() -> Vec<PathBuf> {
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
fn steam_roots() -> Vec<PathBuf> {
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

fn locate() -> io::Result<PathBuf> {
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
    fn save(&self, changes: Draft) -> io::Result<Arc<dyn Document>> {
        if locate()? != self.path {
            return Err(io::Error::other("Путь к игре изменился. Повторите поиск"));
        }
        Ok(Arc::new(self.clone().write(changes)?))
    }
}
impl Config {
    fn open(path: PathBuf) -> io::Result<Self> {
        let original = read(&path)?;
        let (_, block, _) = split(original.as_deref().unwrap_or_default())?;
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
        Ok(Self {
            path,
            original,
            values,
        })
    }

    fn write(mut self, changes: Draft) -> io::Result<Self> {
        let dir = self.path.parent().unwrap();
        if self.path.is_symlink() || read(&self.path)? != self.original {
            return Err(io::Error::other(
                "Файл изменён или является ссылкой. Повторите поиск",
            ));
        }
        self.values.extend(changes);
        let text = self.original.as_deref().unwrap_or_default();
        let (before, _, after) = split(text)?;
        let mut output = before.to_owned();
        if !output.is_empty() && !output.ends_with('\n') {
            output.push('\n')
        }
        output.push_str(START);
        for (key, value) in &self.values {
            if let Some(v) = value {
                if v.contains(' ') {
                    output.push_str(&format!("\n{key} \"{v}\""))
                } else {
                    output.push_str(&format!("\n{key} {v}"))
                }
            }
        }
        output.push('\n');
        output.push_str(END);
        output.push_str(if text.contains(END) { after } else { "\n" });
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
