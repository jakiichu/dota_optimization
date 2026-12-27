use domain::Preferences;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn directory() -> io::Result<PathBuf> {
    dirs::config_dir()
        .map(|p| p.join("Kadroskop"))
        .ok_or_else(|| io::Error::other("Не найдена папка настроек"))
}

pub fn load() -> io::Result<Preferences> {
    read(&directory()?)
}
pub fn save(p: &Preferences) -> io::Result<()> {
    write(&directory()?, p)
}

fn read(dir: &Path) -> io::Result<Preferences> {
    let bytes = match fs::read(dir.join("preferences.json")) {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Preferences::default()),
        Err(e) => return Err(e),
    };
    let mut p: Preferences = serde_json::from_slice(&bytes)?;
    if !matches!(p.duration, 30 | 60 | 120) {
        p.duration = Preferences::default().duration;
    }
    if !matches!(p.period, 30 | 60 | 120) {
        p.period = Preferences::default().period;
    }
    if p.shortcuts[0] == p.shortcuts[1] || !p.shortcuts.iter().all(|k| k.valid()) {
        p.shortcuts = Preferences::default().shortcuts;
    }
    Ok(p)
}

fn write(dir: &Path, p: &Preferences) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut tmp, p)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join("preferences.json"))
        .map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preferences_survive_restart_and_reset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let defaults = Preferences::default();
        assert_eq!(read(path).unwrap(), defaults);
        let custom = Preferences {
            start: domain::StartPage::Compare,
            compact: true,
            duration: 30,
            period: 60,
            close_to_tray: false,
            background_keys: true,
            shortcuts: [
                domain::Preferences::default().shortcuts[1],
                domain::Preferences::default().shortcuts[0],
            ],
        };
        write(path, &custom).unwrap();
        assert_eq!(read(path).unwrap(), custom);
        write(path, &defaults).unwrap();
        assert_eq!(read(path).unwrap(), defaults);
    }
    #[test]
    fn missing_and_invalid_ranges_use_defaults() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("preferences.json"),
            r#"{"period":0,"duration":13}"#,
        )
        .unwrap();
        assert_eq!(read(dir.path()).unwrap(), Preferences::default());
    }
}
