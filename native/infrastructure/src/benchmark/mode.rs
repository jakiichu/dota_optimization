use super::*;
use config::{SERIES_BACKUP, without_mode};

fn conflict() -> Error {
    Error::other(
        "autoexec.cfg изменён во время сравнения. Проверьте файл и копию autoexec.cfg.kadroskop-series.bak.",
    )
}

fn restore(path: &Path, original: &str, temporary: &str, lock: &fs::File) -> io::Result<()> {
    let now = video::read(path)?;
    if now != original {
        if now != temporary {
            return Err(conflict());
        }
        series::replace(path, temporary, original)?;
    }
    let backup = path.with_file_name(SERIES_BACKUP);
    if read_snapshot(&backup, lock)? != original {
        return Err(conflict());
    }
    fs::remove_file(backup)
}

pub(super) fn recover(path: &Path) -> io::Result<()> {
    let backup = path.with_file_name(SERIES_BACKUP);
    if !backup.try_exists()? {
        return Ok(());
    }
    let lock = fs::File::open(&backup)?;
    lock.try_lock()
        .map_err(|_| Error::other("Сравнение пресетов ещё выполняется."))?;
    let original = read_snapshot(&backup, &lock)?;
    let temporary = without_mode(&original)?.ok_or_else(conflict)?;
    restore(path, &original, &temporary, &lock)
}

pub(super) fn suspended<T>(
    path: &Path,
    run: impl FnOnce(&dyn Fn() -> io::Result<()>) -> io::Result<T>,
) -> io::Result<T> {
    let original = if path.try_exists()? {
        Some(video::read(path)?)
    } else {
        None
    };
    let temporary = without_mode(original.as_deref().unwrap_or_default())?;
    let expected = temporary.as_ref().or(original.as_ref());
    let check = || {
        if path.try_exists()? != expected.is_some()
            || (expected.is_some() && Some(&video::read(path)?) != expected)
        {
            return Err(conflict());
        }
        Ok(())
    };
    let (Some(original), Some(temporary)) = (&original, &temporary) else {
        return run(&check);
    };
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(original.as_bytes())?;
    tmp.as_file().sync_all()?;
    // The settings editor may read the original during a series.
    // Recovery still requires an exclusive lock.
    tmp.as_file().try_lock_shared().map_err(Error::other)?;
    let lock = tmp.persist_noclobber(path.with_file_name(SERIES_BACKUP))?;
    let result = series::replace(path, original, temporary).and_then(|_| run(&check));
    restore(path, original, temporary, &lock)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::settings::Optimization;

    fn sample() -> String {
        let mut text = String::from(
            "echo custom\r\n// BEGIN managed Dota settings\r\nfps_max 60\r\n// Kadroskop optimization v1 light\r\n",
        );
        for (key, value) in Optimization::Light.commands() {
            text.push_str(&format!("{key} {value}\r\n"));
        }
        text.push_str("// END managed Dota settings\r\necho tail");
        text
    }

    fn verify(original: &str) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("autoexec.cfg");
        let backup = path.with_file_name(SERIES_BACKUP);
        fs::write(&path, original).unwrap();
        for cancel in [false, true] {
            let result = suspended(&path, |check| {
                assert!(recover(&path).is_err());
                for i in 0..5 {
                    check()?;
                    let temporary = video::read(&path)?;
                    assert!(!temporary.contains("Kadroskop optimization"));
                    assert!(temporary.contains("fps_max 60"));
                    for line in original
                        .lines()
                        .take_while(|line| !line.contains("Kadroskop optimization"))
                    {
                        assert!(temporary.contains(line));
                    }
                    if cancel && i == 2 {
                        return Err(Error::other("cancel"));
                    }
                }
                Ok(())
            });
            assert_eq!(result.is_err(), cancel);
            assert_eq!(video::read(&path).unwrap(), original);
            assert!(!backup.exists());
        }
    }

    #[test]
    fn five_passes_and_cancel_restore_exact_config() {
        verify(&sample());
    }

    #[test]
    #[ignore = "requires local Dota with active mode and 60 FPS"]
    fn installed_config_copy() {
        verify(&video::read(&config::locate().unwrap()).unwrap());
    }

    #[test]
    fn recovery_preserves_external_edits() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("autoexec.cfg");
        let backup = path.with_file_name(SERIES_BACKUP);
        let original = sample();
        fs::write(&path, &original).unwrap();
        assert!(
            suspended(&path, |check| {
                fs::write(&path, "external")?;
                check()
            })
            .is_err()
        );
        assert!(recover(&path).is_err());
        assert_eq!(video::read(&path).unwrap(), "external");
        assert_eq!(video::read(&backup).unwrap(), original);
        fs::write(&path, without_mode(&original).unwrap().unwrap()).unwrap();
        recover(&path).unwrap();
        assert_eq!(video::read(&path).unwrap(), original);
        assert!(!backup.exists());
    }
    #[test]
    fn no_mode_needs_no_backup() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("autoexec.cfg");
        for text in [None, Some("echo custom")] {
            if let Some(t) = text {
                fs::write(&path, t).unwrap();
            }
            suspended(&path, |check| {
                assert!(!path.with_file_name(SERIES_BACKUP).exists());
                check()
            })
            .unwrap();
            assert_eq!(video::read(&path).ok().as_deref(), text);
        }
    }
}
