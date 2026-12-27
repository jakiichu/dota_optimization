use crate::config::{locate, steam_roots};
use application::video::{VideoFile, VideoStore};
use domain::video::{Changes, VideoConfig};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const STORE: VideoStore = VideoStore { scan, save };

fn scan() -> io::Result<Vec<VideoFile>> {
    let profiles = discover(steam_roots())?;
    if profiles.is_empty()
        && let Ok(cfg) = locate()
    {
        let path = cfg.with_file_name("video.txt");
        if path.try_exists()? {
            return Ok(vec![open(path, "Папка игры · общий файл".into())]);
        }
    }
    Ok(profiles)
}

fn discover(roots: Vec<PathBuf>) -> io::Result<Vec<VideoFile>> {
    let mut files = BTreeMap::new();
    for root in roots {
        if !root.try_exists()? {
            continue;
        }
        let users = root.canonicalize()?.join("userdata");
        if !users.try_exists()? {
            continue;
        }
        for entry in fs::read_dir(users)? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().into_owned();
            if !id.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let path = entry.path().join("570/local/cfg/video.txt");
            if path.try_exists()? {
                files.insert(
                    path,
                    (format!("Steam · {id}"), crate::steam::profile(&root, &id)),
                );
            }
        }
    }
    Ok(files
        .into_iter()
        .map(|(path, (label, profile))| VideoFile {
            profile: Some(profile),
            ..open(path, label)
        })
        .collect())
}

fn open(path: PathBuf, label: String) -> VideoFile {
    let config = read(&path)
        .and_then(|s| VideoConfig::parse(s).map_err(io::Error::other))
        .map_err(|e| e.to_string());
    VideoFile {
        profile: None,
        label,
        path,
        config,
    }
}

pub(super) fn read(path: &Path) -> io::Result<String> {
    validate(path)?;
    fs::read_to_string(path)
}

pub(super) fn validate(path: &Path) -> io::Result<()> {
    for component in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        let meta = component.symlink_metadata()?;
        #[cfg(windows)]
        let link = {
            use std::os::windows::fs::MetadataExt;
            meta.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let link = meta.is_symlink();
        if link {
            return Err(io::Error::other("Путь к video.txt содержит ссылку"));
        }
        if component == path && (!meta.is_file() || meta.len() > 1024 * 1024) {
            return Err(io::Error::other(
                "Ожидался обычный video.txt размером до 1 МБ",
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(super) fn running() -> io::Result<bool> {
    use std::{os::windows::process::CommandExt, process::Command};
    let result = Command::new("tasklist.exe")
        .args(["/FI", "IMAGENAME eq dota2.exe", "/FO", "CSV", "/NH"])
        .creation_flags(0x08000000)
        .output()?;
    if !result.status.success() {
        return Err(io::Error::other("Не удалось проверить запуск Dota 2"));
    }
    Ok(String::from_utf8_lossy(&result.stdout)
        .to_ascii_lowercase()
        .contains("\"dota2.exe\""))
}

#[cfg(not(windows))]
pub(super) fn running() -> io::Result<bool> {
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().parse::<u32>().is_ok()
            && let Ok(name) = fs::read_to_string(entry.path().join("comm"))
            && matches!(
                name.trim().to_ascii_lowercase().as_str(),
                "dota2" | "dota2.exe" | "dota2_x64"
            )
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn save(file: &VideoFile, changes: &Changes) -> io::Result<VideoConfig> {
    if running()? {
        return Err(io::Error::other("Закройте Dota 2 и повторите сохранение"));
    }
    #[cfg(any(target_os = "linux", windows))]
    if file
        .path
        .with_file_name("video.txt.kadroskop-series.bak")
        .try_exists()?
    {
        return Err(io::Error::other(
            "Завершите сравнение пресетов или восстановите графику в разделе «Тестирование».",
        ));
    }
    write(file, changes)
}

fn write(file: &VideoFile, changes: &Changes) -> io::Result<VideoConfig> {
    let path = &file.path;
    let cfg = file
        .config
        .as_ref()
        .map_err(|e| io::Error::other(e.clone()))?;
    let next = cfg.edit(changes).map_err(io::Error::other)?;
    let check = || -> io::Result<()> {
        if read(path)? != cfg.original() {
            return Err(io::Error::other(
                "video.txt изменён извне. Отмените правки и повторите поиск.",
            ));
        }
        Ok(())
    };
    check()?;
    let permissions = path.metadata()?.permissions();
    if permissions.readonly() {
        return Err(io::Error::other("video.txt доступен только для чтения"));
    }
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("Нет папки video.txt"))?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(next.original().as_bytes())?;
    temp.as_file().set_permissions(permissions)?;
    temp.as_file().sync_all()?;
    let mut backup = tempfile::Builder::new()
        .prefix("video.txt.kadroskop.")
        .suffix(".bak")
        .tempfile_in(dir)?;
    backup.write_all(cfg.original().as_bytes())?;
    backup.as_file().sync_all()?;
    check()?;
    backup.keep()?;
    temp.persist(path)?;
    if read(path)? != next.original() {
        return Err(io::Error::other(
            "После записи video.txt изменился. Проверьте файл и резервную копию.",
        ));
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    const ORIGINAL: &str =
        "\"video.cfg\"\r\n{\r\n  \"setting.mat_vsync\" \"0\"\r\n  \"VendorID\" \"100\"\r\n}\r\n";
    fn setup(root: &Path, id: &str) -> PathBuf {
        let path = root
            .join("userdata")
            .join(id)
            .join("570/local/cfg/video.txt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, ORIGINAL).unwrap();
        path
    }
    fn edits() -> Changes {
        Changes::from([("setting.mat_vsync", "1".into())])
    }

    #[test]
    fn deduplicates_profiles_and_writes_only_selected_file_with_backup() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let first = setup(root, "111");
        let second = setup(root, "222");
        setup(root, "not-a-profile");
        let files = discover(vec![root.into(), root.into()]).unwrap();
        assert_eq!(files.len(), 2);
        let saved = write(&files[1], &edits()).unwrap();
        assert_eq!(fs::read_to_string(first).unwrap(), ORIGINAL);
        assert_eq!(
            fs::read_to_string(&second).unwrap(),
            ORIGINAL.replace("\"0\"", "\"1\"")
        );
        assert_eq!(saved.get("setting.mat_vsync"), Some("1"));
        assert!(
            fs::read_dir(second.parent().unwrap())
                .unwrap()
                .flatten()
                .any(|e| e.file_name().to_string_lossy().ends_with(".bak")
                    && fs::read_to_string(e.path()).unwrap() == ORIGINAL)
        );
    }

    #[test]
    fn refuses_changed_deleted_and_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = setup(dir.path(), "111");
        let file = open(path.clone(), "test".into());
        fs::write(&path, "changed").unwrap();
        assert!(write(&file, &edits()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "changed");
        assert!(open(path.clone(), "test".into()).config.is_err());
        fs::remove_file(&path).unwrap();
        assert!(write(&file, &edits()).is_err());
        assert!(!path.exists());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlinked_profile() {
        let dir = tempfile::tempdir().unwrap();
        let path = setup(dir.path(), "111");
        let users = dir.path().join("userdata");
        std::os::unix::fs::symlink(users.join("111"), users.join("222")).unwrap();
        let files = discover(vec![dir.path().into()]).unwrap();
        assert!(files[1].config.is_err());
        assert!(write(&files[1], &edits()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), ORIGINAL);
    }
}
