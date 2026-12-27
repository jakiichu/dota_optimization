use std::io;

#[cfg(target_os = "linux")]
pub fn configure(change: Option<bool>) -> io::Result<bool> {
    let dir = dirs::config_dir()
        .ok_or_else(|| io::Error::other("Не найдена папка настроек"))?
        .join("autostart");
    desktop(&dir, &std::env::current_exe()?, change)
}

#[cfg(target_os = "linux")]
fn desktop(dir: &std::path::Path, exe: &std::path::Path, change: Option<bool>) -> io::Result<bool> {
    use std::{fs, io::Write};
    let path = dir.join("kadroskop.desktop");
    let existing = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let marker = "X-Kadroskop-Managed=true";
    if existing
        .as_ref()
        .is_some_and(|s| !s.lines().any(|line| line == marker))
    {
        return Err(io::Error::other(
            "Файл kadroskop.desktop создан вне приложения. Проверьте системный автозапуск.",
        ));
    }
    match change {
        None => Ok(existing.is_some_and(|s| !s.lines().any(|line| line.trim() == "Hidden=true"))),
        Some(false) => {
            if existing.is_some() {
                fs::remove_file(path)?;
            }
            Ok(false)
        }
        Some(true) => {
            let raw = exe
                .to_str()
                .filter(|v| !v.contains(['\n', '\r']))
                .ok_or_else(|| io::Error::other("Недопустимый путь к приложению"))?;
            let mut quoted = String::new();
            for c in raw.chars() {
                match c {
                    '\\' | '"' | '$' | '\u{60}' => quoted.push('\\'),
                    '%' => quoted.push('%'),
                    _ => (),
                }
                quoted.push(c);
            }
            let escaped = quoted.replace('\\', "\\\\");
            fs::create_dir_all(dir)?;
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            writeln!(
                file,
                "[Desktop Entry]\nType=Application\nName=Кадроскоп\nExec=\"{escaped}\" --autostart\nTerminal=false\n{marker}"
            )?;
            file.persist(path).map_err(|e| e.error)?;
            Ok(true)
        }
    }
}

#[cfg(windows)]
pub fn configure(change: Option<bool>) -> io::Result<bool> {
    use winreg::{RegKey, enums::*};
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "Kadroskop";
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if change == Some(true) {
        let (key, _) = user.create_subkey(RUN)?;
        let exe = std::env::current_exe()?;
        key.set_value(NAME, &format!("\"{}\" --autostart", exe.display()))?;
        return Ok(true);
    }
    let access = if change.is_some() {
        KEY_SET_VALUE
    } else {
        KEY_QUERY_VALUE
    };
    let result = user
        .open_subkey_with_flags(RUN, access)
        .and_then(|key| match change {
            Some(false) => key.delete_value(NAME).map(|_| false),
            _ => key.get_raw_value(NAME).map(|_| true),
        });
    match result {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        result => result,
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn configure(_: Option<bool>) -> io::Result<bool> {
    Err(io::Error::other("Автозапуск недоступен на этой платформе"))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[test]
    fn desktop_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("autostart");
        let exe = tmp.path().join("Мои программы/100%/kadroskop");
        let set = |change| desktop(&dir, &exe, change).unwrap();
        assert!(!set(None));
        assert!(set(Some(true)));
        assert!(set(None));
        let path = dir.join("kadroskop.desktop");
        let file = std::fs::read_to_string(&path).unwrap();
        assert!(file.contains("Мои программы/100%%/kadroskop\""));
        assert!(
            file.lines()
                .any(|line| line.starts_with("Exec=") && line.ends_with("\" --autostart"))
        );
        if let Ok(status) = std::process::Command::new("desktop-file-validate")
            .arg(&path)
            .status()
        {
            assert!(status.success());
        }
        std::fs::write(&path, format!("{file}Hidden=true\n")).unwrap();
        assert!(!set(None));
        assert!(set(Some(true)));
        assert!(!set(Some(false)));
        assert!(!path.exists());
        std::fs::write(&path, "external").unwrap();
        assert!(desktop(&dir, &exe, Some(false)).is_err());
        assert_eq!(std::fs::read_to_string(path).unwrap(), "external");
    }
}
