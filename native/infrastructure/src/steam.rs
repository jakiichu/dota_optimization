use application::steam::{Account, FILES, Plan, Preview, Profile, Store};
use domain::keyvalues::{quoted, skip};
use std::{
    fs,
    io::{self, Error, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};
pub const STORE: Store = Store {
    scan,
    running: steam_running,
    save_launch,
    play,
    transfer,
};
const LOCAL: &str = "config/localconfig.vdf";

fn launch_range(text: &str) -> io::Result<(Range<usize>, bool)> {
    let route = [
        "UserLocalConfigStore",
        "Software",
        "Valve",
        "Steam",
        "apps",
        "570",
    ];
    let mut stack = Vec::<&str>::new();
    let mut rest = text.trim_start_matches('\u{feff}');
    let mut app = None;
    let mut options = None;
    loop {
        rest = skip(rest);
        if rest.is_empty() {
            break;
        }
        let inside = stack.len() == route.len()
            && stack
                .iter()
                .zip(route)
                .all(|(a, b)| a.eq_ignore_ascii_case(b));
        if let Some(tail) = rest.strip_prefix('}') {
            if inside && app.replace(text.len() - rest.len()).is_some() {
                return Err(Error::other("Повторная секция Dota 2"));
            }
            stack
                .pop()
                .ok_or_else(|| Error::other("Лишняя скобка в VDF"))?;
            rest = tail;
            continue;
        }
        let (key, tail) = quoted(rest).map_err(Error::other)?;
        if let Some(tail) = skip(tail).strip_prefix('{') {
            stack.push(key);
            rest = tail;
            continue;
        }
        let (v, tail) = quoted(tail).map_err(Error::other)?;
        if inside && key.eq_ignore_ascii_case("LaunchOptions") {
            let end = text.len() - tail.len() - 1;
            if options.replace(end - v.len()..end).is_some() {
                return Err(Error::other("Повторный LaunchOptions"));
            }
        }
        rest = tail;
    }
    if !stack.is_empty() {
        return Err(Error::other("Незакрытая секция VDF"));
    }
    let pos =
        app.ok_or_else(|| Error::other("Откройте Dota 2 в этом аккаунте Steam и повторите поиск"))?;
    Ok(options.map_or((pos..pos, false), |r| (r, true)))
}
fn options(text: &str) -> io::Result<String> {
    let (range, _) = launch_range(text)?;
    let mut chars = text[range].chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' && matches!(chars.clone().next(), Some('\\' | '"')) {
            out.push(chars.next().unwrap());
        } else {
            out.push(c);
        }
    }
    Ok(out)
}
fn patch(text: &str, line: &str) -> io::Result<String> {
    if line.chars().any(char::is_control) {
        return Err(Error::other("Ожидалась одна строка"));
    }
    let (range, exists) = launch_range(text)?;
    let mut escaped = line.replace('\\', "\\\\").replace('"', "\\\"");
    if !exists {
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        escaped = format!("\t\"LaunchOptions\"\t\t\"{escaped}\"{eol}\t\t\t\t\t");
    }
    let mut next = text.to_owned();
    next.replace_range(range, &escaped);
    if options(&next)? != line {
        return Err(Error::other("Ошибка проверки параметров запуска"));
    }
    Ok(next)
}
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    for p in path.ancestors().filter(|p| !p.as_os_str().is_empty()) {
        let meta = match p.symlink_metadata() {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        #[cfg(windows)]
        let link = {
            use std::os::windows::fs::MetadataExt;
            meta.file_attributes() & 0x400 != 0
        };
        #[cfg(not(windows))]
        let link = meta.is_symlink();
        if link || (p == path && (!meta.is_file() || meta.len() > 32 * 1024 * 1024)) {
            return Err(Error::other(
                "Файл слишком большой или путь содержит ссылку",
            ));
        }
    }
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn local(root: &Path) -> io::Result<String> {
    String::from_utf8(read(&root.join(LOCAL))?.ok_or_else(|| Error::other("Нет localconfig.vdf"))?)
        .map_err(Error::other)
}
pub(super) fn profile(root: &Path, id: &str) -> Profile {
    let Ok(number) = id.parse::<u32>() else {
        return Profile {
            steam_id: id.into(),
            ..Default::default()
        };
    };
    let steam_id = (76561197960265728_u64 + u64::from(number)).to_string();
    let config = root.join("config");
    let avatar = config.join("avatarcache").join(format!("{steam_id}.png"));
    let mut profile = Profile {
        avatar: avatar
            .symlink_metadata()
            .ok()
            .filter(|m| m.is_file() && m.len() <= 4194304)
            .map(|_| avatar),
        steam_id,
        ..Default::default()
    };
    if let Ok(data) = fs::read_to_string(config.join("loginusers.vdf")) {
        let _ = read_identity(data.trim_start_matches('\u{feff}'), &mut profile);
    }
    profile
}

fn read_identity(text: &str, profile: &mut Profile) -> Result<(), &'static str> {
    let (_, tail) = quoted(text)?;
    let mut rest = skip(tail).strip_prefix('{').ok_or("users")?;
    let mut latest = 0_u64;
    let mut own = 0;
    let mut recent = None;
    while !skip(rest).starts_with('}') {
        let (id, tail) = quoted(rest)?;
        rest = skip(tail).strip_prefix('{').ok_or("user")?;
        while !skip(rest).starts_with('}') {
            let (key, tail) = quoted(rest)?;
            let (value, tail) = quoted(tail)?;
            rest = tail;
            if key.eq_ignore_ascii_case("timestamp") {
                let ts = value.parse::<u64>().unwrap_or_default();
                latest = latest.max(ts);
                if id == profile.steam_id {
                    own = ts;
                }
            } else if key.eq_ignore_ascii_case("MostRecent") && value == "1" {
                recent = Some(id);
            } else if id == profile.steam_id && key.eq_ignore_ascii_case("PersonaName") {
                profile.name = value
                    .replace(r#"\""#, "\"")
                    .trim()
                    .chars()
                    .take(64)
                    .collect();
            }
        }
        rest = &skip(rest)[1..];
    }
    profile.recent = recent.map_or(own > 0 && own == latest, |id| id == profile.steam_id);
    Ok(())
}

fn scan() -> io::Result<Vec<Account>> {
    let mut accounts = vec![];
    for root in crate::config::steam_roots() {
        if !root.try_exists()? {
            continue;
        }
        let dir = root.canonicalize()?.join("userdata");
        if !dir.try_exists()? {
            continue;
        }
        for e in fs::read_dir(dir)? {
            let e = e?;
            let label = e.file_name().to_string_lossy().to_string();
            let path = e.path();
            if !e.file_type()?.is_dir()
                || !label.bytes().all(|c| c.is_ascii_digit())
                || label == "0"
                || accounts.iter().any(|a: &Account| a.path == path)
            {
                continue;
            }
            if !path.join("570").is_dir() && !path.join(LOCAL).is_file() {
                continue;
            }
            let launch = local(&path)
                .and_then(|s| options(&s))
                .map_err(|e| e.to_string());
            let files = FILES
                .iter()
                .enumerate()
                .filter_map(|(i, (_, f))| path.join("570").join(f).is_file().then_some(i))
                .collect();
            accounts.push(Account {
                profile: profile(&root, &label),
                label,
                path,
                launch,
                files,
            });
        }
    }
    accounts.sort_by_key(|a| (!a.profile.recent, a.label.clone()));
    Ok(accounts)
}
struct Change {
    path: PathBuf,
    source: Option<PathBuf>,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}
struct Batch {
    label: String,
    changes: Vec<Change>,
}
fn save_launch(account: &Account, line: &str, allow_exit: bool) -> io::Result<String> {
    save_options(account, line, allow_exit, false)
}

fn play(account: &Account, changes: Option<&str>, allow_exit: bool) -> io::Result<String> {
    if let Some(line) = changes {
        return save_options(account, line, allow_exit, true);
    }
    if crate::video::running()? {
        return Err(Error::other("Dota 2 уже запущена."));
    }
    start_game(account)
}

fn start_game(account: &Account) -> io::Result<String> {
    let mut command = steam_launcher(Some(&account.path))?();
    command.args(["-applaunch", "570"]);
    spawn_steam(command, false)
        .map_err(|e| Error::other(format!("Не удалось открыть Steam. {e}")))?;
    Ok("Запрос на запуск Dota 2 отправлен в Steam.".into())
}

fn save_options(
    account: &Account,
    line: &str,
    allow_exit: bool,
    play_after: bool,
) -> io::Result<String> {
    launch(account, line)?;
    if crate::video::running()? {
        return Err(Error::other(
            "Сначала закройте Dota 2. Черновик сохранён в окне.",
        ));
    }
    let restart = if steam_running()? {
        if !allow_exit {
            return Err(Error::other(
                "Steam запущен. Нажмите «Сохранить и перезапустить Steam».",
            ));
        }
        let launcher = steam_launcher(None)?;
        spawn_steam(launcher(), true)
            .map_err(|e| Error::other(format!("Выйдите из Steam вручную. {e}")))?;
        wait_for_exit(steam_running, std::time::Duration::from_secs(30))?;
        Some(launcher)
    } else {
        None
    };
    // Steam rewrites localconfig.vdf on exit. Rebuild the patch from the final file.
    let saved = launch(account, line)?.apply()?;
    if play_after {
        let result =
            start_game(account).unwrap_or_else(|e| format!("Запустите Dota 2 вручную. {e}"));
        return Ok(format!("Параметры сохранены. {result}"));
    }
    Ok(after_save(
        saved,
        restart.map(|launcher| {
            move || {
                if !steam_running()? {
                    spawn_steam(launcher(), false)?;
                    wait_for_exit(
                        || steam_running().map(|running| !running),
                        std::time::Duration::from_secs(12),
                    )
                    .map_err(|_| Error::other("Запуск Steam не подтверждён"))?;
                }
                Ok(())
            }
        }),
    ))
}

fn after_save(saved: String, restart: Option<impl FnOnce() -> io::Result<()>>) -> String {
    match restart.map(|start| start()) {
        None => saved,
        Some(Ok(())) => format!("Steam снова запущен. {saved}"),
        Some(Err(e)) => format!("{e}. Если Steam не открылся, запустите его вручную. {saved}"),
    }
}

fn wait_for_exit(
    mut running: impl FnMut() -> io::Result<bool>,
    timeout: std::time::Duration,
) -> io::Result<()> {
    let start = std::time::Instant::now();
    while running()? {
        if start.elapsed() >= timeout {
            return Err(Error::other(
                "Steam ещё работает. Проверьте окно Steam, выйдите через меню и повторите сохранение.",
            ));
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Ok(())
}

pub(super) fn steam_launcher(
    profile: Option<&Path>,
) -> io::Result<impl Fn() -> std::process::Command> {
    use std::process::Command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = profile;
        let exe = crate::config::steam_roots()
            .into_iter()
            .map(|p| p.join("steam.exe"))
            .find(|p| p.is_file())
            .ok_or_else(|| Error::other("Не найден Steam.exe. Выйдите из Steam вручную."))?;
        Ok(move || {
            let mut cmd = Command::new(&exe);
            cmd.creation_flags(0x08000000);
            cmd
        })
    }
    #[cfg(not(windows))]
    {
        let mut flatpak = false;
        let mut found = false;
        for entry in fs::read_dir("/proc")? {
            let path = entry?.path();
            if fs::read_to_string(path.join("comm")).is_ok_and(|s| s.trim() == "steam") {
                found = true;
                flatpak |= fs::read_to_string(path.join("root/.flatpak-info"))
                    .is_ok_and(|data| data.lines().any(|l| l == "name=com.valvesoftware.Steam"));
            }
        }
        if !found && let Some(path) = profile {
            flatpak = path
                .components()
                .any(|c| c.as_os_str() == "com.valvesoftware.Steam");
        } else if !found {
            return Err(Error::other(
                "Дождитесь полного выхода из Steam и повторите сохранение.",
            ));
        }
        Ok(move || {
            if flatpak {
                let mut cmd = Command::new("flatpak");
                cmd.args(["run", "com.valvesoftware.Steam"]);
                cmd
            } else {
                Command::new("steam")
            }
        })
    }
}
fn spawn_steam(mut cmd: std::process::Command, shutdown: bool) -> io::Result<()> {
    use std::process::Stdio;
    if shutdown {
        cmd.arg("-shutdown");
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn launch(account: &Account, line: &str) -> io::Result<Preview> {
    let text = local(&account.path)?;
    if account.launch.as_ref().ok() != Some(&options(&text)?) {
        return Err(Error::other(
            "Steam изменил строку запуска. Скопируйте черновик, отмените правки и нажмите «Обновить».",
        ));
    }
    let after = patch(&text, line)?.into_bytes();
    Ok(Arc::new(Batch {
        label: format!(
            "Steam {} · Новая строка запуска Dota 2\n{}",
            account.label,
            if line.is_empty() {
                "Без параметров"
            } else {
                line
            }
        ),
        changes: vec![Change {
            path: account.path.join(LOCAL),
            source: None,
            before: Some(text.into_bytes()),
            after,
        }],
    }))
}
fn transfer(from: &Account, to: &Account, ids: &[usize]) -> io::Result<Preview> {
    Ok(Arc::new(transfer_batch(from, to, ids)?))
}
fn transfer_batch(from: &Account, to: &Account, ids: &[usize]) -> io::Result<Batch> {
    if from.path == to.path {
        return Err(Error::other("Выберите разные аккаунты"));
    }
    let mut changes = vec![];
    let mut label = format!("Steam {} → Steam {}", from.label, to.label);
    for (i, (name, file)) in FILES.iter().enumerate() {
        if !ids.contains(&i) {
            continue;
        }
        let source = from.path.join("570").join(file);
        let path = to.path.join("570").join(file);
        let after = read(&source)?
            .filter(|b| !b.is_empty())
            .ok_or_else(|| Error::other(format!("Нет данных · {name}")))?;
        let before = read(&path)?;
        if before.as_ref() == Some(&after) {
            continue;
        }
        label.push_str(&format!(
            "\n{} · {name}",
            if before.is_some() {
                "Заменить"
            } else {
                "Создать"
            }
        ));
        changes.push(Change {
            path,
            source: Some(source),
            before,
            after,
        });
    }
    if changes.is_empty() {
        return Err(Error::other("Нет различий в выбранных файлах"));
    }
    Ok(Batch { label, changes })
}
fn replace(path: &Path, data: &[u8], before: Option<&[u8]>) -> io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    if read(path)?.as_deref() != before {
        return Err(Error::other("Файл изменился после просмотра"));
    }
    if before.is_some() {
        tmp.as_file()
            .set_permissions(path.metadata()?.permissions())?;
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    Ok(())
}
impl Batch {
    fn commit(&self, dir: &Path) -> io::Result<String> {
        for c in &self.changes {
            if read(&c.path)? != c.before
                || (c
                    .source
                    .as_ref()
                    .is_some_and(|p| read(p).ok().flatten().as_ref() != Some(&c.after)))
            {
                return Err(Error::other(
                    "Настройки изменились. Обновите список и повторите просмотр.",
                ));
            }
        }
        fs::create_dir_all(dir)?;
        let backup = tempfile::Builder::new().prefix("steam-").tempdir_in(dir)?;
        let mut manifest = String::new();
        for (i, c) in self.changes.iter().enumerate() {
            if let Some(data) = &c.before {
                fs::write(backup.path().join(format!("{i}.bak")), data)?;
            }
            manifest.push_str(&format!(
                "{i} · {} · {}\n",
                if c.before.is_some() {
                    "заменён"
                } else {
                    "создан"
                },
                c.path.display()
            ));
        }
        fs::write(backup.path().join("files.txt"), manifest)?;
        let backup = backup.keep();
        for (i, c) in self.changes.iter().enumerate() {
            if let Err(e) = replace(&c.path, &c.after, c.before.as_deref()) {
                let mut failed = false;
                for prev in self.changes[..i].iter().rev() {
                    failed |= match &prev.before {
                        Some(b) => replace(&prev.path, b, Some(&prev.after)).is_err(),
                        None => {
                            read(&prev.path).ok().flatten().as_ref() != Some(&prev.after)
                                || fs::remove_file(&prev.path).is_err()
                        }
                    };
                }
                return Err(Error::other(format!(
                    "{e}. {} Копия · {}",
                    if failed {
                        "Откат неполный."
                    } else {
                        "Изменения отменены."
                    },
                    backup.display()
                )));
            }
        }
        Ok(format!(
            "Готово · Файлов изменено {}. Резервная копия · {}",
            self.changes.len(),
            backup.display()
        ))
    }
}
impl Plan for Batch {
    fn summary(&self) -> String {
        self.label.clone()
    }
    fn apply(&self) -> io::Result<String> {
        if crate::video::running()? || steam_running()? {
            return Err(Error::other(
                "Полностью закройте Steam и Dota 2, затем повторите попытку.",
            ));
        }
        self.commit(
            &dirs::config_dir()
                .ok_or_else(|| Error::other("Нет папки настроек"))?
                .join("Kadroskop/backups"),
        )
    }
}
#[cfg(not(windows))]
fn steam_running() -> io::Result<bool> {
    for e in fs::read_dir("/proc")? {
        if let Ok(name) = fs::read_to_string(e?.path().join("comm"))
            && matches!(name.trim(), "steam" | "steam.exe" | "steamwebhelper")
        {
            return Ok(true);
        }
    }
    Ok(false)
}
#[cfg(windows)]
fn steam_running() -> io::Result<bool> {
    use std::{os::windows::process::CommandExt, process::Command};
    let out = Command::new("tasklist.exe")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(0x08000000)
        .output()?;
    if !out.status.success() {
        return Err(Error::other("Ошибка проверки Steam"));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .to_ascii_lowercase()
        .contains("\"steam.exe\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_preserves_save_result() {
        let saved = "backup";
        assert_eq!(
            after_save(saved.into(), None::<fn() -> io::Result<()>>),
            saved
        );
        let mut starts = 0;
        let msg = after_save(
            saved.into(),
            Some(|| {
                starts += 1;
                Ok(())
            }),
        );
        assert_eq!(starts, 1);
        assert!(msg.contains(saved));
        let msg = after_save(saved.into(), Some(|| Err(Error::other("failed"))));
        assert!(msg.contains(saved) && msg.contains("вручную"));
    }
    #[test]
    fn exit_requires_confirmed_stop() {
        use std::time::Duration;
        assert!(wait_for_exit(|| Ok(false), Duration::ZERO).is_ok());
        assert!(wait_for_exit(|| Ok(true), Duration::ZERO).is_err());
        assert!(wait_for_exit(|| Err(Error::other("unknown")), Duration::ZERO).is_err());
    }
    #[test]
    fn local_profiles_match_by_steam_id() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        fs::create_dir_all(config.join("avatarcache")).unwrap();
        fs::write(config.join("avatarcache/76561197960265729.png"), b"png").unwrap();
        fs::write(
            config.join("loginusers.vdf"),
            r#""users" {
            "76561197960265729" {"PersonaName" "Первый" "timestamp" "10"}
            "76561197960265730" {"PersonaName" "Второй" "timestamp" "20"}
        }"#,
        )
        .unwrap();
        let a = profile(dir.path(), "1");
        let b = profile(dir.path(), "2");
        assert_eq!(a.name, "Первый");
        assert!(a.avatar.is_some() && !a.recent);
        assert_eq!(b.name, "Второй");
        assert!(b.avatar.is_none() && b.recent);
        assert!(profile(dir.path(), "3").name.is_empty());
    }
    #[test]
    fn launch_edits_only_app_570() {
        let src = r#""UserLocalConfigStore" { "Software" {"Valve" {"Steam" {"Apps" {
            "730" {"LaunchOptions" "-foo"}
            "570" {"other" "570"}
        }}}} "570" {"LaunchOptions" "outside"} }"#;
        assert_eq!(options(src).unwrap(), "");
        let text = patch(src, r#"-novid -language "a b""#).unwrap();
        let next = patch(&text, "-console").unwrap();
        assert_eq!(options(&next).unwrap(), "-console");
        assert!(next.contains("-foo") && next.contains("outside"));
        assert!(
            options(&src.replace("\"570\" {\"other\"", "\"570\" {} \"570\" {\"other\"")).is_err()
        );
        assert!(options(&src.replace("\"570\" {\"other\"", "\"571\" {\"other\"")).is_err());
    }
    #[test]
    fn transfer_preview_and_backup() {
        let dir = tempfile::tempdir().unwrap();
        let account = |id: &str| Account {
            profile: Default::default(),
            path: dir.path().join(id),
            label: id.into(),
            launch: Ok(String::new()),
            files: vec![0, 1],
        };
        let (a, b) = (account("1"), account("2"));
        let path = |a: &Account, i: usize| a.path.join("570").join(FILES[i].1);
        for (acc, i, v) in [(&a, 0, "new"), (&a, 1, "ignore"), (&b, 0, "old")] {
            let p = path(acc, i);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, v).unwrap();
        }
        assert!(transfer(&a, &a, &[0]).is_err());
        let plan = transfer(&a, &b, &[0]).unwrap();
        assert!(plan.summary().contains("Заменить"));
        assert_eq!(fs::read(path(&b, 0)).unwrap(), b"old");
        let batch = transfer_batch(&a, &b, &[0]).unwrap();
        fs::write(path(&a, 0), "changed").unwrap();
        assert!(batch.commit(&dir.path().join("stale")).is_err());
        assert_eq!(fs::read(path(&b, 0)).unwrap(), b"old");
        fs::write(path(&a, 0), "new").unwrap();
        let backups = dir.path().join("backups");
        batch.commit(&backups).unwrap();
        assert!(batch.commit(&backups).is_err());
        assert_eq!(fs::read(path(&b, 0)).unwrap(), b"new");
        assert!(!path(&b, 1).exists());
        let saved = fs::read_dir(backups)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(fs::read(saved.join("0.bak")).unwrap(), b"old");
    }
}
