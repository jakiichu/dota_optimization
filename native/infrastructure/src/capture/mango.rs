use application::FrameProgress;
use domain::Frames;
use std::{
    fs,
    io::{self, BufRead, BufReader, Error, Write},
    os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixStream},
    },
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
    thread::sleep,
    time::{Duration, Instant},
};

pub(crate) fn connect() -> io::Result<(UnixStream, PathBuf)> {
    for item in fs::read_dir("/proc")?.flatten() {
        let path = item.path();
        if !fs::read_to_string(path.join("comm")).is_ok_and(|s| s.trim() == "dota2") {
            continue;
        }
        let status = fs::read_to_string(path.join("status"))?;
        let pid = status
            .lines()
            .find(|l| l.starts_with("NSpid:"))
            .and_then(|l| l.split_whitespace().last())
            .ok_or_else(|| Error::other("Не найден PID Dota 2"))?;
        let addr = SocketAddr::from_abstract_name(format!("kadroskop-{pid}"))?;
        let socket=UnixStream::connect_addr(&addr).map_err(|_|Error::other("Нет связи с MangoHud. Включите запись в «Настройки Dota → Параметры запуска Steam → Строка запуска» и перезапустите игру. Проверьте установку MangoHud."))?;
        socket.set_read_timeout(Some(Duration::from_secs(4)))?;
        socket.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut hello = Vec::new();
        BufReader::new(std::io::Read::take(&socket, 128))
            .read_until(b';', &mut hello)
            .map_err(|_| {
                Error::other(
                    "MangoHud пока не отвечает. Дождитесь загрузки игры и повторите запись.",
                )
            })?;
        if hello != b":MangoHudControlVersion=1;" {
            return Err(Error::other("Неизвестная версия MangoHud Control"));
        }
        let flatpak = fs::read_to_string(path.join("root/.flatpak-info"))
            .is_ok_and(|s| s.lines().any(|l| l == "name=com.valvesoftware.Steam"));
        let dir = if flatpak {
            dirs::home_dir().map(|p| p.join(".var/app/com.valvesoftware.Steam/data"))
        } else {
            dirs::home_dir().map(|p| p.join(".local/share"))
        }
        .ok_or_else(|| Error::other("Не найдена домашняя папка"))?
        .join("kadroskop");
        fs::create_dir_all(&dir)?;
        return Ok((socket, dir));
    }
    Err(Error::other(
        "Сначала запустите Dota 2 с MangoHud. Настройка доступна в параметрах запуска Steam.",
    ))
}

pub(crate) fn logs(dir: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(fs::read_dir(dir)?
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("dota2_")
                && name.ends_with(".csv")
                && !name.ends_with("_summary.csv")
                && e.file_type().is_ok_and(|t| t.is_file())
        })
        .map(|e| e.path())
        .collect())
}

pub(super) fn capture(seconds: u32, progress: &FrameProgress) -> io::Result<Frames> {
    let (mut socket, dir) = connect()?;
    let before = logs(&dir)?;
    socket.write_all(b":logging=1;")?;
    let result = record(&dir, &before, seconds, progress);
    let stop = socket.write_all(b":logging=0;");
    let path = result?;
    stop?;
    sleep(Duration::from_millis(450));
    super::parse(fs::File::open(path)?).map_err(Error::other)
}

fn record(
    dir: &Path,
    before: &[PathBuf],
    seconds: u32,
    progress: &FrameProgress,
) -> io::Result<PathBuf> {
    let wait = Instant::now();
    let path = loop {
        if let Some(new) = logs(dir)?.into_iter().find(|p| !before.contains(p)) {
            break new;
        }
        if wait.elapsed() > Duration::from_secs(5) {
            return Err(Error::other(
                "MangoHud не создал журнал. Вернитесь в игру и проверьте настройки записи.",
            ));
        }
        sleep(Duration::from_millis(100));
    };
    let mut file = BufReader::new(fs::File::open(&path)?);
    let start = Instant::now();
    let mut tick = start;
    let mut last = start;
    let mut n = 0;
    let mut total = 0;
    let mut line = String::new();
    while start.elapsed() < Duration::from_secs(seconds.into()) && !progress.stop.load(Relaxed) {
        while file.read_line(&mut line)? > 0 {
            if !line.ends_with('\n') {
                break;
            }
            if line
                .split(',')
                .next()
                .is_some_and(|f| f.parse::<f64>().is_ok())
            {
                n += 1;
                total += 1;
                last = Instant::now();
            }
            line.clear();
        }
        progress
            .measured_seconds
            .store(start.elapsed().as_secs() as u32, Relaxed);
        progress.count.store(total, Relaxed);
        if tick.elapsed() >= Duration::from_secs(1) {
            progress.fps.store(
                (n as f64 / tick.elapsed().as_secs_f64()).round() as u32,
                Relaxed,
            );
            tick = Instant::now();
            n = 0;
        }
        if last.elapsed() > Duration::from_secs(5) {
            return Err(Error::other(
                "Поток кадров прервался. Проверьте, что Dota 2 работает.",
            ));
        }
        sleep(Duration::from_millis(100));
    }
    Ok(path)
}
