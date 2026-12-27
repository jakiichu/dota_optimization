#[cfg(target_os = "linux")]
use crate::capture::mango;
#[cfg(any(target_os = "linux", test))]
use crate::capture::parse_times;
#[cfg(any(windows, test))]
mod present;
use crate::{config, video};
use application::{BenchAction as Action, FrameProgress};
use domain::Frames;
use std::{
    fs,
    io::{self, BufRead, BufReader, Error, Write},
    path::Path,
    sync::atomic::Ordering::Relaxed,
    thread::sleep,
    time::{Duration, Instant},
};

// On Windows an exclusive lock also blocks reads through a second handle.
fn read_snapshot(path: &Path, mut file: &fs::File) -> io::Result<String> {
    use std::io::{Read, Seek};
    video::validate(path)?;
    file.rewind()?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text)
}

mod limit;
mod mode;
mod series;
const NAME: &str = "kadroskop_5v5";
const FILES: [(&str, &[u8]); 2] = [
    (
        "addoninfo.txt",
        include_bytes!("../../benchmark/addoninfo.txt"),
    ),
    (
        "scripts/vscripts/addon_game_mode.lua",
        include_bytes!("../../benchmark/scripts/vscripts/addon_game_mode.lua"),
    ),
];

const V2: &[u8] = include_bytes!("../../benchmark/legacy/v2.lua");
const LEGACY: &[u8] = include_bytes!("../../benchmark/legacy/v1.lua");

fn installed(dir: &Path) -> io::Result<Option<bool>> {
    let conflict = || {
        Error::other(
            "Папка kadroskop_5v5 содержит другую версию или ручные изменения. Файлы оставлены на месте.",
        )
    };
    if dir.is_symlink() {
        return Err(conflict());
    }
    if !dir.try_exists()? {
        return Ok(None);
    }
    for (sub, count) in [("", 2), ("scripts", 1), ("scripts/vscripts", 1)] {
        let p = dir.join(sub);
        if p.is_symlink() || !p.is_dir() || fs::read_dir(p)?.count() != count {
            return Err(conflict());
        }
    }
    let mut current = true;
    for (name, data) in FILES {
        let p = dir.join(name);
        if p.is_symlink()
            || !p.is_file()
            || fs::metadata(&p)?.len() > data.len().max(LEGACY.len()).max(V2.len()) as u64
        {
            return Err(conflict());
        }
        let bytes = fs::read(p)?;
        if bytes != data {
            if name != FILES[1].0 || (bytes != LEGACY && bytes != V2) {
                return Err(conflict());
            }
            current = false;
        }
    }
    Ok(Some(current))
}
fn manage(dir: &Path, action: Action) -> io::Result<bool> {
    let version = installed(dir)?;
    let present = version.is_some();
    if version == Some(false) && matches!(action, Action::Install | Action::Run) {
        let path = dir.join(FILES[1].0);
        let tmp = tempfile::NamedTempFile::new_in(dir.parent().unwrap())?;
        fs::write(tmp.path(), FILES[1].1)?;
        if installed(dir)? != Some(false) {
            return Err(Error::other("Файлы карты изменились. Повторите проверку."));
        }
        tmp.persist(path)?;
    } else if action == Action::Install && !present {
        let tmp = tempfile::tempdir_in(dir.parent().unwrap())?;
        fs::create_dir_all(tmp.path().join("scripts/vscripts"))?;
        for (name, data) in FILES {
            fs::write(tmp.path().join(name), data)?;
        }
        fs::rename(tmp.path(), dir)?;
    } else if action == Action::Remove && present {
        for (name, _) in FILES {
            fs::remove_file(dir.join(name))?;
        }
        for sub in ["scripts/vscripts", "scripts", ""] {
            fs::remove_dir(dir.join(sub))?;
        }
    }
    Ok(installed(dir)?.is_some())
}
fn account() -> io::Result<application::steam::Account> {
    let mut users = (crate::steam::STORE.scan)()?
        .into_iter()
        .filter(|a| a.profile.recent);
    match (users.next(), users.next()) {
        (Some(user), None) => Ok(user),
        _ => Err(Error::other(
            "Войдите в Steam, чтобы определить аккаунт для теста.",
        )),
    }
}

#[cfg(windows)]
fn prepare(_: &FrameProgress) -> io::Result<std::path::PathBuf> {
    crate::capture::presentmon()?;
    Ok(account()?.path)
}

#[cfg(target_os = "linux")]
fn prepare(p: &FrameProgress) -> io::Result<std::path::PathBuf> {
    prepare_account(p, account()?, crate::steam::STORE.save_launch)
}

#[cfg(target_os = "linux")]
fn prepare_account(
    p: &FrameProgress,
    user: application::steam::Account,
    save: impl FnOnce(&application::steam::Account, &str, bool) -> io::Result<String>,
) -> io::Result<std::path::PathBuf> {
    let flatpak = user
        .path
        .components()
        .any(|c| c.as_os_str() == "com.valvesoftware.Steam");
    let line = user.launch.as_ref().map_err(|e| Error::other(e.clone()))?;
    let prefix = application::steam::mango_prefix(flatpak);
    if line != &prefix && !line.starts_with(&format!("{prefix} ")) {
        let next=application::steam::mango_toggle(line,flatpak)
            .ok_or_else(||Error::other("В Steam задана своя команда запуска. Проверьте подключение MangoHud в «Параметры запуска Steam → Строка запуска»."))?;
        let id = format!("{} · {}", user.profile.name, user.label);
        let mut approved = p.setup_account.lock().unwrap();
        if approved.as_ref() != Some(&id) {
            *approved = Some(id);
            return Err(Error::other(
                "Для измерения FPS нужен установленный MangoHud. Кадроскоп добавит его в параметры Dota 2 и перезапустит Steam, если он открыт. Остальные параметры сохранятся.",
            ));
        }
        *approved = None;
        drop(approved);
        save(&user, &next, true)?;
    }
    *p.setup_account.lock().unwrap() = None;
    Ok(user.path)
}

pub fn benchmark(action: Action, p: &FrameProgress) -> Result<Option<Frames>, String> {
    let result = (|| {
        if matches!(
            action,
            Action::Run
                | Action::RunWithoutMode
                | Action::Compare
                | Action::CompareMode(_)
                | Action::Restore
                | Action::Status
        ) && !video::running()?
        {
            let mode_result = config::locate().and_then(|path| mode::recover(&path));
            limit::recover()?;
            mode_result?;
        }
        match action {
            Action::Run | Action::RunWithoutMode => {
                series::restore()?;
                let mode = config::load()?.optimization();
                let without = action == Action::RunWithoutMode;
                *p.test_mode.lock().unwrap() =
                    if without || mode == domain::settings::Optimization::Off {
                        "Без оптимизации"
                    } else {
                        mode.label()
                    }
                    .into();
                if without {
                    mode::suspended(&config::locate()?, |check| {
                        check()?;
                        execute(Action::Run, p)
                    })
                } else {
                    execute(Action::Run, p)
                }
            }
            Action::CompareMode(mode) => series::compare_mode(p, mode).map(|_| None),
            Action::Compare => series::run(p).map(|_| None),
            Action::Restore => series::restore().map(|_| None),
            _ => execute(action, p),
        }
    })();
    series::status(p);
    if limit::pending().is_ok_and(|paths| !paths.is_empty())
        || config::locate().is_ok_and(|path| path.with_file_name(config::SERIES_BACKUP).exists())
    {
        p.recovery.store(true, Relaxed);
    }
    result.map_err(|e| e.to_string())
}
fn execute(action: Action, p: &FrameProgress) -> io::Result<Option<Frames>> {
    execute_with_config(action, p, None)
}
fn execute_with_config(
    action: Action,
    p: &FrameProgress,
    extra: Option<&str>,
) -> io::Result<Option<Frames>> {
    let cfg = config::locate()?;
    let game = cfg.ancestors().nth(3).unwrap();
    let addons = game.join("dota_addons");
    if addons.is_symlink() || !addons.is_dir() {
        return Err(Error::other("Не найдена папка dota_addons"));
    }
    if action != Action::Status && video::running()? {
        return Err(Error::other("Сначала закройте Dota 2."));
    }
    let dir = addons.join(NAME);
    let present = manage(&dir, action)?;
    p.addon_present.store(present, Relaxed);
    p.stage.store(u32::from(present), Relaxed);
    if action != Action::Run {
        return Ok(None);
    }
    let profile = prepare(p)?;
    if !present {
        p.addon_present
            .store(manage(&dir, Action::Install)?, Relaxed);
    }
    let log = game.join("dota/console.log");
    if log.is_symlink() {
        return Err(Error::other("Журнал игры является ссылкой."));
    }
    if log.try_exists()? {
        let copy = tempfile::Builder::new()
            .prefix("console-before-kadroskop-")
            .tempfile_in(log.parent().unwrap())?;
        fs::rename(&log, copy.path())?;
        copy.keep()?;
    }
    let mut cmd = crate::steam::steam_launcher(Some(&profile))?();
    cmd.args(["-applaunch", "570", "-condebug", "+fps_max", "0"]);
    if let Some(name) = extra {
        cmd.args(["+exec", name]);
    }
    cmd.args(["+dota_launch_custom_game", NAME, "dota"]);
    if p.stop.load(Relaxed) {
        return Err(Error::other("Замер отменён."));
    }
    let cap = limit::save(&profile)?;
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            cap.restore()?;
            return Err(e);
        }
    };
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    p.measured_seconds.store(0, Relaxed);
    p.stage.store(2, Relaxed);
    let result = measure(&log, p, extra);
    p.stage.store(5, Relaxed);
    // Steam may still be starting the game when the user cancels.
    if result.is_err() && !log.exists() && p.stop.load(Relaxed) {
        let wait = Instant::now();
        while !log.exists() && wait.elapsed() < Duration::from_secs(30) {
            sleep(Duration::from_millis(250));
        }
    }
    if result.is_err() && !log.exists() && series::test_pid().is_none() {
        return Err(Error::other(
            "Запуск не подтверждён. Дождитесь запуска Steam, закройте Dota 2 и нажмите «Восстановить настройки».",
        ));
    }
    series::close_test()?;
    cap.restore()?;
    result
}

// Scene boundaries in addon_game_mode.lua. Only END confirms the last second.
fn scene_seconds(stage: u32, elapsed: u64) -> Option<u32> {
    let (offset, duration) = match stage {
        4 => (0, 8),
        7 => (8, 8),
        8 => (16, 8),
        9 => (24, 20),
        _ => return None,
    };
    Some(offset + elapsed.min(duration - 1) as u32)
}

fn measure(log: &Path, p: &FrameProgress, extra: Option<&str>) -> io::Result<Option<Frames>> {
    let mut reader = None;
    let mut line = Vec::new();
    let marker = extra.map(|name| format!("[InputService] execing {name}"));
    let mut loaded = marker.is_none();
    let mut next = |expected: &str, limit: u64| -> io::Result<()> {
        let mut start = Instant::now();
        loop {
            if p.stop.load(Relaxed) {
                return Err(Error::other("Замер отменён. Лимит FPS восстановлен."));
            }
            if let Some(seconds) = scene_seconds(p.stage.load(Relaxed), start.elapsed().as_secs()) {
                p.measured_seconds.store(seconds, Relaxed);
            }
            // Let Steam finish its Vulkan shader cache before timing the map load.
            let timeout = if reader.is_none() { 900 } else { limit };
            if start.elapsed().as_secs() >= timeout {
                return Err(Error::other(format!(
                    "Нет метки {expected}. Проверьте запуск Dota 2 и журнал console.log."
                )));
            }
            if reader.is_none() && log.is_file() {
                reader = Some(BufReader::new(fs::File::open(log)?));
                start = Instant::now();
                p.stage.store(6, Relaxed);
            }
            if let Some(r) = reader.as_mut()
                && r.read_until(b'\n', &mut line)? > 0
            {
                if line.ends_with(b"\n") {
                    let text = String::from_utf8_lossy(&line);
                    if marker
                        .as_ref()
                        .is_some_and(|s| text.trim_end().ends_with(s))
                    {
                        loaded = true;
                    }
                    if let Some((_, marker)) = text.split_once("[VScript] KAD5_") {
                        let marker = marker.trim();
                        if marker == expected {
                            if !loaded {
                                return Err(Error::other("Dota не подтвердила загрузку конфига."));
                            }
                            line.clear();
                            return Ok(());
                        }
                        if !marker.starts_with("CAST") {
                            return Err(Error::other(format!(
                                "Сценарий не завершён корректно · {marker}"
                            )));
                        }
                    }
                    line.clear();
                }
            } else {
                sleep(Duration::from_millis(20));
            }
        }
    };
    next("WARM", 150)?;
    p.stage.store(3, Relaxed);
    #[cfg(windows)]
    let mut recorder = present::Recorder::start()?;
    #[cfg(target_os = "linux")]
    let (mut socket, dir) = mango::connect()?;
    #[cfg(target_os = "linux")]
    let old = mango::logs(&dir)?;
    #[cfg(target_os = "linux")]
    socket.write_all(b":logging=1;")?;
    let result = (|| {
        next("BEGIN", 30)?;
        #[cfg(target_os = "linux")]
        let file = mango::logs(&dir)?
            .into_iter()
            .find(|f| !old.contains(f))
            .ok_or_else(|| Error::other("MangoHud не создал CSV во время прогрева."))?;
        #[cfg(target_os = "linux")]
        let mut bounds = Vec::new();
        #[cfg(target_os = "linux")]
        let mut mark = || -> io::Result<()> {
            bounds.push(fs::metadata(&file)?.len() as usize);
            Ok(())
        };
        #[cfg(windows)]
        let mut mark = || recorder.mark();
        mark()?;
        p.stage.store(4, Relaxed);
        for (marker, stage) in [("FOREST", 7), ("FIGHT", 8), ("EFFECTS", 9)] {
            next("PAUSE", 30)?;
            mark()?;
            p.measured_seconds
                .store(scene_seconds(stage, 0).unwrap(), Relaxed);
            p.stage.store(10, Relaxed);
            next(marker, 30)?;
            mark()?;
            p.stage.store(stage, Relaxed);
        }
        next("END 10", 60)?;
        p.measured_seconds.store(44, Relaxed);
        mark()?;
        #[cfg(windows)]
        {
            recorder.finish()
        }
        #[cfg(target_os = "linux")]
        {
            Ok::<_, io::Error>((file, bounds))
        }
    })();
    #[cfg(target_os = "linux")]
    let result = {
        let stop = socket.write_all(b":logging=0;");
        let (file, bounds) = result?;
        stop?;
        analyze_stages(&fs::read(file)?, &bounds)
    };
    result.map(Some)
}

#[cfg(any(target_os = "linux", test))]
fn analyze_stages(bytes: &[u8], bounds: &[usize]) -> io::Result<Frames> {
    if bounds.len() != 8 || bounds.windows(2).any(|p| p[0] >= p[1]) {
        return Err(Error::other("Не все этапы записаны"));
    }
    let segments = bounds
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| window(bytes, pair[0], pair[1]))
        .collect::<io::Result<Vec<_>>>()?;
    analyze_segments(segments)
}

fn analyze_segments(segments: Vec<Vec<f64>>) -> io::Result<Frames> {
    if segments.len() != 4 {
        return Err(Error::other("Не все этапы записаны"));
    }
    let mut times = Vec::new();
    let mut stages = Vec::new();
    let mut worst: Option<(f64, f64)> = None;
    let mut seconds = 0.;
    for (name, segment) in ["Линия", "Лес", "Бой 5×5", "Массовые способности"]
        .into_iter()
        .zip(segments)
    {
        times.extend_from_slice(&segment);
        let stage = Frames::analyze(segment).map_err(Error::other)?;
        let expected = if stages.len() == 3 { 20. } else { 8. };
        if !(expected * 0.8..=expected * 1.35).contains(&stage.seconds) {
            return Err(Error::other(format!(
                "Этап «{name}» записан некорректно. Повторите тест."
            )));
        }
        if let Some((at, ms)) = stage.worst
            && worst.is_none_or(|(_, peak)| ms > peak)
        {
            worst = Some((seconds + at, ms));
        }
        seconds += stage.seconds;
        stages.push((name.into(), stage));
    }
    // Percentiles use all measured frames. Local medians must never span a scene cut.
    let mut frames = Frames::analyze(times).map_err(Error::other)?;
    frames.stutters = stages.iter().map(|(_, stage)| stage.stutters).sum();
    frames.worst = worst;
    frames.stages = stages;
    if frames.seconds < 40.0 || frames.seconds > 55.0 {
        return Err(Error::other(
            "Длительность записи не соответствует сценарию. Повторите тест.",
        ));
    }
    Ok(frames)
}

// Keep only complete intervals. The first frame after BEGIN straddles the boundary.
#[cfg(any(target_os = "linux", test))]
fn window(bytes: &[u8], from: usize, to: usize) -> io::Result<Vec<f64>> {
    let invalid = || Error::other("Неполный журнал MangoHud");
    let warm = bytes.get(..from).ok_or_else(invalid)?;
    let header = warm
        .split_inclusive(|b| *b == b'\n')
        .find(|s| s.starts_with(b"fps,frametime,"))
        .ok_or_else(invalid)?;
    let rows = bytes.get(from..to).ok_or_else(invalid)?;
    let start = rows.iter().position(|b| *b == b'\n').ok_or_else(invalid)? + 1;
    let end = rows.iter().rposition(|b| *b == b'\n').ok_or_else(invalid)? + 1;
    parse_times([header, &rows[start..end]].concat().as_slice()).map_err(Error::other)
}

#[cfg(test)]
mod tests {
    #[test]
    fn progress_excludes_loading_and_transitions() {
        for stage in [2, 3, 5, 6, 10] {
            assert_eq!(scene_seconds(stage, 5), None);
        }
        for (stage, offset) in [(4, 0), (7, 8), (8, 16), (9, 24)] {
            assert_eq!(scene_seconds(stage, 0), Some(offset));
        }
        assert_eq!(scene_seconds(9, 60), Some(43));
    }

    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn setup_preserves_flags_and_requires_confirmation_only_for_changes() {
        let user = |line: String| application::steam::Account {
            profile: Default::default(),
            path: "/com.valvesoftware.Steam/userdata/1".into(),
            label: "1".into(),
            launch: Ok(line),
            files: vec![],
        };
        let p = FrameProgress::default();
        let line = application::steam::mango_toggle("-novid", true).unwrap();
        assert!(prepare_account(&p, user("-novid".into()), |_, _, _| panic!()).is_err());
        prepare_account(&p, user("-novid".into()), |_, next, exit| {
            assert_eq!(next, line);
            assert!(exit);
            Ok(String::new())
        })
        .unwrap();
        prepare_account(&p, user(line), |_, _, _| panic!()).unwrap();
        assert!(
            prepare_account(&p, user("gamemoderun %command%".into()), |_, _, _| panic!()).is_err()
        );
        assert!(p.setup_account.lock().unwrap().is_none());
    }
    #[test]
    fn segments_follow_logged_boundaries() {
        let mut csv = String::from("fps,frametime,elapsed\n");
        let mut bounds = vec![];
        let mut ns = 0u64;
        for (ms, n) in [(10, 800), (20, 400), (40, 200), (50, 400)] {
            ns += 2_500_000_000;
            csv.push_str(&format!("0.4,2500,{ns}\n"));
            bounds.push(csv.len());
            for _ in 0..n {
                ns += ms * 1_000_000;
                csv.push_str(&format!("{},{ms},{ns}\n", 1000 / ms));
            }
            bounds.push(csv.len());
        }
        let frames = analyze_stages(csv.as_bytes(), &bounds).unwrap();
        assert_eq!(
            frames
                .stages
                .iter()
                .map(|(_, f)| f.fps.round() as u32)
                .collect::<Vec<_>>(),
            [100, 50, 25, 20]
        );
        assert_eq!(frames.count, 1796);
        assert_eq!(frames.stutters, 0);
        assert_eq!(frames.p99, 50.);
        assert_eq!(frames.low_one, Some(20.));
        assert_eq!(frames.worst, None);
        assert!((frames.seconds - 43.88).abs() < 0.001);
        bounds[1] = bounds[2];
        assert!(analyze_stages(csv.as_bytes(), &bounds).is_err());
    }
    #[test]
    fn upgrade_only_original_script() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(NAME);
        manage(&dir, Action::Install).unwrap();
        let path = dir.join(FILES[1].0);
        fs::write(&path, LEGACY).unwrap();
        assert!(manage(&dir, Action::Status).unwrap());
        assert_eq!(fs::read(&path).unwrap(), LEGACY);
        assert!(manage(&dir, Action::Run).unwrap());
        assert_eq!(fs::read(&path).unwrap(), FILES[1].1);
        fs::write(&path, b"custom").unwrap();
        assert!(manage(&dir, Action::Run).is_err());
        assert_eq!(fs::read(path).unwrap(), b"custom");
    }
    #[test]
    fn managed_files_only() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(NAME);
        assert!(manage(&dir, Action::Install).unwrap());
        assert!(!manage(&dir, Action::Remove).unwrap());
        manage(&dir, Action::Install).unwrap();
        fs::write(dir.join("addoninfo.txt"), "custom").unwrap();
        assert!(manage(&dir, Action::Remove).is_err());
        assert!(manage(&dir, Action::Install).is_err());
        assert_eq!(
            fs::read_to_string(dir.join("addoninfo.txt")).unwrap(),
            "custom"
        );
    }
    #[test]
    fn trims_warmup_and_tail() {
        let mut csv = String::from("fps,frametime,elapsed\n1,1000,1\n");
        let from = csv.len();
        for i in 1..=31 {
            csv.push_str(&format!("100,10,{}\n", i * 10000000));
        }
        let to = csv.len();
        csv.push_str("1,1000,1000000000\n");
        let report = Frames::analyze(window(csv.as_bytes(), from, to).unwrap()).unwrap();
        assert_eq!(report.count, 30);
        assert_eq!(report.fps, 100.);
    }
}
