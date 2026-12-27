use application::RecordingStore;
use domain::{Recording, RecordingInfo};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const STORE: RecordingStore = RecordingStore {
    delete: |path| delete(&directory()?, path),
    load: || load(&directory()?),
    save: |entry, info| save(&directory()?, entry, info),
    rename: |path, name| rename(&directory()?, path, name),
};

fn directory() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .map(|p| p.join("Kadroskop/recordings/v1"))
        .ok_or_else(|| io::Error::other("Не найдена папка данных пользователя"))
}

fn save(dir: &Path, entry: &Recording, info: &RecordingInfo) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, &(entry, info))?;
    tmp.as_file().sync_all()?;
    let suffix = tmp.path().file_name().unwrap().to_string_lossy();
    let path = dir.join(format!("{timestamp:032}-{suffix}.json"));
    tmp.persist_noclobber(&path).map_err(|e| e.error)?;
    Ok(path)
}

fn decode(bytes: &[u8]) -> serde_json::Result<(Recording, RecordingInfo)> {
    serde_json::from_slice(bytes)
        .or_else(|_| serde_json::from_slice(bytes).map(|r| (r, RecordingInfo::default())))
}

fn rename(dir: &Path, path: &Path, name: &str) -> io::Result<()> {
    if path.parent() != Some(dir) || path.extension().is_none_or(|s| s != "json") {
        return Err(io::Error::other("Файл вне истории записей"));
    }
    let (entry, mut info) = decode(&fs::read(path)?)?;
    info.name = name.to_owned();
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, &(entry, info))?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn delete(dir: &Path, path: &Path) -> io::Result<()> {
    if path.parent() != Some(dir) || path.extension().is_none_or(|s| s != "json") {
        return Err(io::Error::other("Файл вне истории записей"));
    }
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn load(dir: &Path) -> io::Result<application::Archive> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((vec![], 0)),
        Err(e) => return Err(e),
    };
    let mut skipped = 0;
    let mut paths = Vec::new();
    for entry in entries {
        match entry {
            Ok(e) if e.path().extension().is_some_and(|s| s == "json") => paths.push(e.path()),
            Err(_) => skipped += 1,
            _ => (),
        }
    }
    paths.sort_unstable();
    let mut records = vec![];
    for path in paths {
        let record = fs::read(&path).ok().and_then(|bytes| decode(&bytes).ok());
        match record {
            Some((Recording::Load(samples), info))
                if application::Run::load(&samples).is_some() =>
            {
                records.push((path, Recording::Load(samples), info))
            }
            Some((Recording::Report { source, frames }, info))
                if frames.seconds > 0. && frames.count >= 19 && !frames.peaks.is_empty() =>
            {
                records.push((path, Recording::Report { source, frames }, info))
            }
            _ => skipped += 1,
        }
    }
    Ok((records, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{Frames, Sample};
    #[test]
    fn restores_both_kinds_and_skips_damaged_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("archive");
        assert!(load(&dir).unwrap().0.is_empty());
        save(
            &dir,
            &Recording::Load(vec![Sample {
                cpu: Some(42.),
                ..Default::default()
            }]),
            &RecordingInfo {
                name: String::new(),
                duration: Some(1.25),
            },
        )
        .unwrap();
        save(
            &dir,
            &Recording::Report {
                source: "игра.csv".into(),
                frames: Frames::analyze(vec![10.; 100]).unwrap(),
            },
            &RecordingInfo::default(),
        )
        .unwrap();
        fs::write(dir.join("broken.json"), "{").unwrap();
        fs::write(dir.join(".partial"), "").unwrap();
        let (items, skipped) = load(&dir).unwrap();
        assert_eq!((items.len(), skipped), (2, 1));
        assert!(matches!(&items[0].1,Recording::Load(samples) if samples[0].cpu==Some(42.)));
        assert!(
            matches!(&items[1].1,Recording::Report{source,frames} if source=="игра.csv" && frames.fps==100.)
        );

        rename(&dir, &items[0].0, "До настройки").unwrap();
        let (updated, _) = load(&dir).unwrap();
        assert_eq!(updated[0].2.name, "До настройки");
        assert_eq!(updated[0].2.duration, Some(1.25));
        fs::write(&items[1].0, serde_json::to_vec(&items[1].1).unwrap()).unwrap();
        assert_eq!(load(&dir).unwrap().0.len(), 2);
        delete(&dir, &items[0].0).unwrap();
        let (remaining, _) = load(&dir).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].0, items[1].0);
        assert!(delete(&dir, &tmp.path().join("outside.json")).is_err());
    }
}
