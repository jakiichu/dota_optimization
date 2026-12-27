use super::*;
use std::path::PathBuf;

const FILE: &str = "570/local/cfg/machine_convars.vcfg";
const SNAP: &str = "machine_convars.vcfg.kadroskop-fps.bak";

fn entry(text: &str) -> io::Result<Option<(&str, &str)>> {
    let mut found = None;
    for line in text.split_inclusive('\n') {
        let mut words = line.split_whitespace();
        if words.next() != Some("\"fps_max\"") {
            continue;
        }
        let value = words.next().unwrap_or_default();
        if found.is_some()
            || words.next().is_some()
            || value
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .and_then(|v| v.parse::<u32>().ok())
                .is_none()
        {
            return Err(Error::other(
                "Не удалось однозначно прочитать fps_max в machine_convars.vcfg.",
            ));
        }
        found = Some((line, value));
    }
    Ok(found)
}

fn restored(original: &str, now: &str) -> io::Result<String> {
    let before = entry(original)?;
    let current = entry(now)?;
    if before.map(|e| e.1) == current.map(|e| e.1) {
        return Ok(now.to_owned());
    }
    let Some((line, "\"0\"")) = current else {
        return Err(Error::other(
            "Лимит FPS изменился вне теста. Исходная копия сохранена рядом с machine_convars.vcfg.",
        ));
    };
    let replacement = before
        .map(|(_, v)| line.replacen("\"0\"", v, 1))
        .unwrap_or_default();
    Ok(now.replacen(line, &replacement, 1))
}

// Keep the lock across Steam startup, when Dota does not have a PID yet.
pub(super) struct Snapshot {
    path: PathBuf,
    lock: fs::File,
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        // Release immediately even if another thread has just forked a child.
        let _ = self.lock.unlock();
    }
}

pub(super) fn save(profile: &Path) -> io::Result<Snapshot> {
    let path = profile.join(FILE);
    let text = video::read(&path)
        .map_err(|e| Error::other(format!("Не удалось прочитать machine_convars.vcfg: {e}")))?;
    entry(&text)?;
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(text.as_bytes())?;
    tmp.as_file().sync_all()?;
    tmp.as_file().try_lock().map_err(Error::other)?;
    let lock = tmp.persist_noclobber(path.with_file_name(SNAP))?;
    Ok(Snapshot { path, lock })
}

impl Snapshot {
    fn open(path: PathBuf) -> io::Result<Self> {
        let lock = fs::File::open(path.with_file_name(SNAP))?;
        lock.try_lock()
            .map_err(|_| Error::other("Дождитесь завершения активного теста."))?;
        Ok(Self { path, lock })
    }
    pub(super) fn restore(self) -> io::Result<()> {
        let path = &self.path;
        if video::running()? {
            return Err(Error::other("Закройте Dota 2 для восстановления FPS."));
        }
        let backup = path.with_file_name(SNAP);
        let now = video::read(path)?;
        let next = restored(&read_snapshot(&backup, &self.lock)?, &now)?;
        if next != now {
            series::replace(path, &now, &next)?;
        }
        fs::remove_file(backup)
    }
}

pub(super) fn pending() -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for account in (crate::steam::STORE.scan)()? {
        let path = account.path.join(FILE);
        if path.with_file_name(SNAP).try_exists()? {
            paths.push(path);
        }
    }
    Ok(paths)
}

pub(super) fn recover() -> io::Result<()> {
    for path in pending()? {
        Snapshot::open(path)?.restore()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_waits_for_active_launch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "\"fps_max\" \"60\"\n").unwrap();
        let snapshot = save(dir.path()).unwrap();
        assert!(Snapshot::open(path.clone()).is_err());
        assert!(save(dir.path()).is_err());
        drop(snapshot);
        let recovered = Snapshot::open(path.clone()).unwrap();
        fs::write(&path, "\"fps_max\" \"0\"\n\"fps_max_ui\" \"30\"\n").unwrap();
        if !video::running().unwrap() {
            recovered.restore().unwrap();
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                "\"fps_max\" \"60\"\n\"fps_max_ui\" \"30\"\n"
            );
            assert!(!path.with_file_name(SNAP).exists());
        }
    }
    #[test]
    fn restores_only_game_cap() {
        let old = "\t\"fps_max\" \"60\"\r\n";
        let new = "\"fps_max_ui\" \"30\"\r\n\t\"fps_max\" \"0\"\r\n";
        assert_eq!(restored(old, new).unwrap(), new.replace("\"0\"", "\"60\""));
        assert_eq!(restored("", new).unwrap(), "\"fps_max_ui\" \"30\"\r\n");
        assert_eq!(restored(old, old).unwrap(), old);
        assert!(restored(old, &new.replace("\"0\"", "\"144\"")).is_err());
        assert!(entry(&old.repeat(2)).is_err());
    }
}
