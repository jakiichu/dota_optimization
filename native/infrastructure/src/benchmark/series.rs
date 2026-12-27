use super::*;
use application::video::VideoFile;
use domain::video::{Changes, Preset, VideoConfig};
use std::path::PathBuf;

const SNAP: &str = "video.txt.kadroskop-series.bak";
fn active() -> io::Result<VideoFile> {
    let mut files = (video::STORE.scan)()?;
    files.retain(|f| f.profile.as_ref().is_some_and(|p| p.recent));
    if files.len() != 1 {
        return Err(Error::other(
            "Не удалось однозначно определить последний профиль Steam. Войдите в Steam и проверьте настройки видео.",
        ));
    }
    Ok(files.remove(0))
}
fn pending() -> io::Result<Option<PathBuf>> {
    for file in (video::STORE.scan)()? {
        if file.path.with_file_name(SNAP).try_exists()? {
            return Ok(Some(file.path));
        }
    }
    Ok(None)
}
fn label(file: &VideoFile) -> String {
    match &file.profile {
        Some(profile) if !profile.name.is_empty() => format!("{} · {}", profile.name, file.label),
        _ => file.label.clone(),
    }
}

pub(super) fn status(p: &FrameProgress) {
    *p.profile.lock().unwrap() = active().map(|file| label(&file)).unwrap_or_default();
    p.recovery.store(matches!(pending(), Ok(Some(_))), Relaxed);
}

fn variant(base: &VideoConfig, preset: Preset) -> io::Result<VideoConfig> {
    let mut changes = Changes::new();
    for (spec, target) in preset.settings() {
        if let Some(old) = base.get(spec.key)
            && !spec.matches(old, target)
            && let Some(v) = spec.encode(old, target)
        {
            changes.insert(spec.key, v);
        }
    }
    if !preset
        .settings()
        .any(|(spec, _)| base.get(spec.key).is_some_and(|v| spec.supported(v)))
    {
        return Err(Error::other(
            "В video.txt нет поддерживаемых настроек пресета.",
        ));
    }
    base.edit(&changes).map_err(Error::other)
}

pub(super) fn replace(path: &Path, expected: &str, next: &str) -> io::Result<()> {
    if path.metadata()?.permissions().readonly() {
        return Err(Error::other("Файл настроек доступен только для чтения"));
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(next.as_bytes())?;
    tmp.as_file()
        .set_permissions(path.metadata()?.permissions())?;
    tmp.as_file().sync_all()?;
    if video::running()? || video::read(path)? != expected {
        return Err(Error::other(
            "Игра запущена или файл настроек изменился извне.",
        ));
    }
    tmp.persist(path)?;
    Ok(())
}
// Dota can clamp the quality preset's grass value on exit. Compare the
// complete serialized file so even a single unrelated change blocks restore.
fn matches_output(cfg: &VideoConfig, now: &str) -> bool {
    const GRASS: &str = "setting.r_grass_quality";
    cfg.original() == now
        || cfg.matches_shader_update(now)
        || (cfg.get(GRASS) == Some("4")
            && cfg
                .edit(&Changes::from([(GRASS, "2".into())]))
                .is_ok_and(|v| v.original() == now || v.matches_shader_update(now)))
}

fn rollback(path: &Path) -> io::Result<()> {
    let backup = path.with_file_name(SNAP);
    let base = VideoConfig::parse(video::read(&backup)?).map_err(Error::other)?;
    let now = video::read(path)?;
    if now != base.original() {
        if !Preset::ALL
            .into_iter()
            .any(|preset| variant(&base, preset).is_ok_and(|v| matches_output(&v, &now)))
        {
            return Err(Error::other(format!(
                "video.txt изменён извне. Исходная копия сохранена в {}",
                backup.display()
            )));
        }
        replace(path, &now, base.original())?;
    }
    fs::remove_file(backup)
}
pub(super) fn restore() -> io::Result<()> {
    if video::running()? {
        return Err(Error::other("Закройте Dota 2 для восстановления."));
    }
    if let Some(path) = pending()? {
        rollback(&path)?;
    }
    Ok(())
}
fn save_original(path: &Path, text: &str) -> io::Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    temp.write_all(text.as_bytes())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(path.with_file_name(SNAP))?;
    Ok(())
}
#[cfg(windows)]
pub(super) fn test_pid() -> Option<u32> {
    present::process(false)
}

#[cfg(target_os = "linux")]
pub(super) fn test_pid() -> Option<u32> {
    fs::read_dir("/proc").ok()?.flatten().find_map(|e| {
        let path = e.path();
        if fs::read_to_string(path.join("comm")).ok()?.trim() != "dota2" {
            return None;
        }
        let args = fs::read(path.join("cmdline")).ok()?;
        args.split(|b| *b == 0)
            .collect::<Vec<_>>()
            .windows(3)
            .any(|w| {
                w == [
                    b"+dota_launch_custom_game".as_slice(),
                    NAME.as_bytes(),
                    b"dota",
                ]
            })
            .then(|| e.file_name().to_str()?.parse().ok())
            .flatten()
    })
}

pub(super) fn close_test() -> io::Result<()> {
    #[cfg(windows)]
    present::process(true);
    #[cfg(target_os = "linux")]
    if let Some(pid) = test_pid() {
        let dir = tempfile::tempdir()?;
        let script = dir.path().join("close.js");
        fs::write(
            &script,
            format!(
                "workspace.windowList().filter(w=>w.pid==={pid} && w.caption.startsWith('Dota 2')).forEach(w=>w.closeWindow());"
            ),
        )?;
        let name = format!("kadroskop_{pid}");
        let dbus = |args: &[&str]| {
            std::process::Command::new("qdbus6")
                .arg("org.kde.KWin")
                .args(args)
                .output()
        };
        if let Ok(out) = dbus(&[
            "/Scripting",
            "org.kde.kwin.Scripting.loadScript",
            script.to_str().unwrap_or_default(),
            &name,
        ]) && let Ok(id) = String::from_utf8_lossy(&out.stdout).trim().parse::<u32>()
        {
            let _ = dbus(&[&format!("/Scripting/Script{id}"), "org.kde.kwin.Script.run"]);
            sleep(Duration::from_millis(400));
            let _ = dbus(&["/Scripting", "org.kde.kwin.Scripting.unloadScript", &name]);
        }
    }
    for _ in 0..180 {
        if !video::running()? {
            return Ok(());
        }
        sleep(Duration::from_millis(500));
    }
    Err(Error::other(
        "Закройте тестовую Dota 2 и восстановите настройки.",
    ))
}

pub(super) fn compare_mode(
    p: &FrameProgress,
    selected: domain::settings::Optimization,
) -> io::Result<()> {
    use domain::settings::Optimization;
    if selected == Optimization::Off || video::running()? {
        return Err(Error::other(
            "Закройте Dota 2 и выберите режим оптимизации.",
        ));
    }
    restore()?;
    let file = active()?;
    if *p.profile.lock().unwrap() != label(&file) {
        return Err(Error::other(
            "Профиль Steam изменился. Подтвердите сравнение заново.",
        ));
    }
    let base = file.config.map_err(Error::other)?;
    let path = file.path;
    let cfg = config::locate()?;
    let version_path = cfg.parent().unwrap().parent().unwrap().join("steam.inf");
    let version = fs::read(&version_path)?;
    let manual = config::load()?.values().contains_key(Optimization::MODELS);
    prepare(p)?;
    let mut script = tempfile::Builder::new()
        .prefix("kadroskop_test_")
        .suffix(".cfg")
        .tempfile_in(cfg.parent().unwrap())?;
    for (key, value) in selected.commands_for(manual) {
        writeln!(script, "{key} {value}")?;
    }
    script.as_file().sync_all()?;
    let name = script.path().file_name().unwrap().to_str().unwrap();
    save_original(&path, base.original())?;
    let result = mode::suspended(&cfg, |check| {
        for (index, (label, extra)) in [("Без оптимизации", None), (selected.label(), Some(name))]
            .into_iter()
            .enumerate()
        {
            if index > 0 {
                sleep(Duration::from_secs(3));
            }
            if p.stop.load(Relaxed) {
                return Err(Error::other("Сравнение отменено."));
            }
            check()?;
            if active()?.path != path || video::read(&path)? != base.original() {
                return Err(Error::other("Изменился профиль или графика."));
            }
            p.pass.store(index + 1, Relaxed);
            let frames = execute_with_config(Action::Run, p, extra)?
                .ok_or_else(|| Error::other("Нет кадров"))?;
            if fs::read(&version_path)? != version {
                return Err(Error::other(
                    "Dota обновилась во время теста. Повторите сравнение.",
                ));
            }
            p.series.lock().unwrap().push((label.into(), frames));
        }
        Ok(())
    });
    if video::running()? {
        return Err(Error::other("Закройте Dota 2 и восстановите настройки."));
    }
    let now = video::read(&path)?;
    if now != base.original() {
        return Err(Error::other(
            "Во время сравнения изменился video.txt. Исходная копия сохранена.",
        ));
    }
    rollback(&path)?;
    result
}

pub(super) fn run(p: &FrameProgress) -> io::Result<()> {
    if pending()?.is_some() {
        return Err(Error::other("Сначала восстановите графику прошлой серии."));
    }
    if video::running()? {
        return Err(Error::other("Закройте Dota 2 и войдите в Steam."));
    }
    let file = active()?;
    if *p.profile.lock().unwrap() != label(&file) {
        return Err(Error::other(
            "Профиль Steam изменился. Проверьте аккаунт и подтвердите серию заново.",
        ));
    }
    let base = file.config.map_err(Error::other)?;
    let path = file.path;
    *p.tested.lock().unwrap() = Some(application::video::TestedVideo {
        path: path.clone(),
        original: base.original().to_owned(),
        preset: base.matching_preset(),
    });
    let variants = Preset::ALL
        .into_iter()
        .map(|preset| Ok((preset.name(), variant(&base, preset)?)))
        .collect::<io::Result<Vec<_>>>()?;
    prepare(p)?;
    let autoexec = config::locate()?;
    save_original(&path, base.original())?;
    let mut expected = base.original().to_owned();
    let result = mode::suspended(&autoexec, |check| {
        for (i, (name, cfg)) in std::iter::once(("Исходные", base.clone()))
            .chain(variants)
            .enumerate()
        {
            p.pass.store(i + 1, Relaxed);
            if p.stop.load(Relaxed) {
                return Err(Error::other("Серия отменена."));
            }
            if active()?.path != path {
                return Err(Error::other("Аккаунт Steam изменился."));
            }
            check()?;
            replace(&path, base.original(), cfg.original())?;
            expected = cfg.original().to_owned();
            let result = execute(Action::Run, p);

            let output = video::read(&path)?;
            if !matches_output(&cfg, &output) {
                return Err(Error::other("Во время теста изменились настройки графики."));
            }
            replace(&path, &output, base.original())?;
            expected = base.original().to_owned();
            let frames = result?.ok_or_else(|| Error::other("Нет кадров"))?;
            p.series.lock().unwrap().push((name.into(), frames));
            if i < Preset::ALL.len() {
                sleep(Duration::from_secs(3));
            }
        }
        Ok(())
    });
    if video::running()? {
        return Err(Error::other(
            "Закройте Dota 2 и нажмите «Восстановить настройки».",
        ));
    }
    let current = video::read(&path)?;
    if current != expected && current != base.original() {
        return Err(Error::other(format!(
            "Настройки изменились извне. Исходная копия сохранена в {}",
            path.with_file_name(SNAP).display()
        )));
    }
    rollback(&path)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    const ORIGINAL: &str = r#""video.cfg" { "setting.mat_viewportscale" "1" "VendorID" "42" }"#;

    #[test]
    fn comfort_accepts_only_the_observed_shader_change() {
        let text = r#""video.cfg" { "setting.shaderquality" "0" "setting.r_dota_normal_maps" "true" "setting.cl_particle_fallback_base" "2" "setting.cl_globallight_shadow_mode" "1" "VendorID" "42" }"#;
        let cfg = VideoConfig::parse(text.into()).unwrap();
        let now = text.replace(r#""0""#, r#""1""#);
        assert!(matches_output(&cfg, &now));
        assert!(!matches_output(&cfg, &now.replace("42", "43")));
    }
    #[test]
    fn quality_accepts_combined_grass_and_shader_update_only() {
        let text = r#""video.cfg" { "setting.shaderquality" "0" "setting.r_dota_normal_maps" "true" "setting.cl_particle_fallback_base" "0" "setting.cl_globallight_shadow_mode" "3" "setting.r_grass_quality" "4" "VendorID" "42" }"#;
        let cfg = VideoConfig::parse(text.into()).unwrap();
        let now = text
            .replace(
                r#""setting.shaderquality" "0""#,
                r#""setting.shaderquality" "1""#,
            )
            .replace(r#""4""#, r#""2""#);
        assert!(matches_output(&cfg, &now));
        assert!(!matches_output(&cfg, &now.replace("42", "43")));
    }
    #[test]
    fn only_known_grass_normalization_is_accepted() {
        let source = ORIGINAL.replace("mat_viewportscale", "r_grass_quality");
        let base = VideoConfig::parse(source.clone()).unwrap();
        let quality = variant(&base, Preset::Quality).unwrap();
        let normalized = source.replace(r#""1""#, r#""2""#);
        assert!(matches_output(&quality, &normalized));
        assert!(!matches_output(&quality, &normalized.replace("42", "43")));
        assert!(!matches_output(&quality, &source));
    }

    #[test]
    fn variants_are_independent_and_preserve_unmanaged_keys() {
        let base = VideoConfig::parse(ORIGINAL.into()).unwrap();
        for (preset, scale) in Preset::ALL.into_iter().zip(["0.99", "0.75", "1", "1"]) {
            let result = variant(&base, preset).unwrap();
            assert_eq!(
                result.original(),
                ORIGINAL.replace("\"1\"", &format!("\"{scale}\""))
            );
        }
        let unsupported = VideoConfig::parse(ORIGINAL.replace("viewportscale", "unknown")).unwrap();
        assert!(variant(&unsupported, Preset::Performance).is_err());
    }

    #[test]
    fn recovery_never_overwrites_a_new_edit_or_an_existing_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("video.txt");
        save_original(&path, ORIGINAL).unwrap();
        assert!(save_original(&path, "other").is_err());
        let manual = ORIGINAL.replace("42", "43");
        fs::write(&path, &manual).unwrap();
        assert!(rollback(&path).is_err());
        assert_eq!(video::read(&path).unwrap(), manual);
        assert_eq!(video::read(&dir.path().join(SNAP)).unwrap(), ORIGINAL);
        fs::write(&path, ORIGINAL).unwrap();
        rollback(&path).unwrap();
        assert!(!dir.path().join(SNAP).exists());
    }
}
