#[cfg(windows)]
pub(crate) fn presentmon() -> std::io::Result<std::path::PathBuf> {
    let dir = std::env::current_exe()?.parent().unwrap().to_owned();
    let mut paths = vec![
        dir.join("PresentMon.exe"),
        dir.join("tools/presentmon/PresentMon.exe"),
    ];
    if cfg!(debug_assertions) {
        paths.push(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tools/presentmon/PresentMon.exe"),
        );
    }
    paths.into_iter().find(|p| p.is_file()).ok_or_else(|| {
        std::io::Error::other("Поместите PresentMon.exe рядом с kadroskop.exe и повторите тест.")
    })
}
use application::FrameSource;
use domain::Frames;
#[cfg(target_os = "linux")]
pub(crate) mod mango;

pub fn read_frames(source: FrameSource) -> Result<Frames, String> {
    match source {
        #[cfg(target_os = "linux")]
        FrameSource::MangoHud(seconds, progress) => {
            mango::capture(seconds, &progress).map_err(|e| e.to_string())
        }
        FrameSource::File(path) => parse(std::fs::File::open(path).map_err(|e| e.to_string())?),
        #[cfg(windows)]
        FrameSource::PresentMon(seconds) => {
            use std::{os::windows::process::CommandExt, process::Command};
            let exe = presentmon().map_err(|e| e.to_string())?;
            let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
            let path = dir.path().join("dota.csv");
            let status = Command::new(exe)
                .creation_flags(0x08000000)
                .args(["--process_name", "dota2.exe", "--output_file"])
                .arg(&path)
                .args([
                    "--session_name",
                    "KadroskopNative",
                    "--timed",
                    &seconds.to_string(),
                    "--terminate_after_timed",
                    "--no_console_stats",
                ])
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(format!(
                    "PresentMon завершился с ошибкой ({status}). Проверьте права на трассировку."
                ));
            }
            read_frames(FrameSource::File(path))
        }
    }
}

pub(crate) fn parse(input: impl std::io::Read) -> Result<Frames, String> {
    Frames::analyze(parse_times(input)?)
}

pub(crate) fn parse_times(input: impl std::io::Read) -> Result<Vec<f64>, String> {
    let mut csv = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(input);
    let mut rows = csv.records();
    let mut header = None;
    for row in rows.by_ref().take(10) {
        let row = row.map_err(|e| e.to_string())?;
        if row.iter().any(|k| {
            k.eq_ignore_ascii_case("frametime") || k.eq_ignore_ascii_case("msBetweenPresents")
        }) {
            header = Some(row);
            break;
        }
    }
    let h = header
        .ok_or("Выберите покадровый CSV MangoHud или PresentMon. Файл summary не подходит.")?;
    let col = |key: &str| h.iter().position(|k| k.eq_ignore_ascii_case(key));
    let time = col("frametime")
        .or_else(|| col("msBetweenPresents"))
        .unwrap();
    let mango = col("fps").is_some() && col("frametime").is_some() && col("application").is_none();
    let elapsed = col("elapsed");
    if mango && elapsed.is_none() {
        return Err("В журнале MangoHud нет временных меток elapsed.".into());
    }
    let app = col("application");
    let mut times = vec![];
    let mut previous = None;
    let mut repaired = 0;
    let mut deviation = 0.;
    let mut span = 0.;
    for row in rows {
        let row = row.map_err(|e| e.to_string())?;
        if row.len() != h.len() {
            return Err("Неполная строка CSV.".into());
        }
        if app.is_some_and(|i| !row[i].eq_ignore_ascii_case("dota2.exe")) {
            continue;
        }
        let mut ms = row[time]
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n > 0.);
        if mango {
            let ns = row[elapsed.unwrap()]
                .parse::<u64>()
                .map_err(|_| "Неверная метка времени MangoHud")?;
            if let Some(last) = previous {
                let delta = ns
                    .checked_sub(last)
                    .filter(|n| *n > 0)
                    .ok_or("Нарушен порядок кадров MangoHud")? as f64
                    / 1e6;
                // MangoHud 0.8.4 can emit a multi-hour frametime on a swapchain change.
                // Keep the entire stall observed by the monotonic log clock.
                let value = ms.ok_or("Неверное время кадра MangoHud")?;
                if value > 60_000. && value > delta * 100. {
                    ms = Some(delta);
                    repaired += 1;
                } else {
                    deviation += (delta - value).abs();
                }
                span += delta;
            } else if ms.is_some_and(|v| v > 60_000.) {
                ms = None;
            }
            previous = Some(ns);
        }
        if let Some(v) = ms {
            times.push(v);
        }
    }
    if mango && (deviation > span * 0.15 || repaired > times.len().div_ceil(100)) {
        return Err("Интервалы MangoHud не совпадают с кадрами. Установите log_interval=0 и запишите заново.".into());
    }
    Ok(times)
}

#[test]
fn mango_checks_frame_cadence() {
    let csv = |step: u64| {
        format!(
            "os,cpu,gpu\nlinux,cpu,gpu\nfps,frametime,elapsed\n{}",
            (1..=50)
                .map(|i| format!("100,10,{}\n", i * step))
                .collect::<String>()
        )
    };
    let frames = parse(csv(10000000).as_bytes()).unwrap();
    assert_eq!((frames.count, frames.fps), (50, 100.));
    let damaged = csv(10000000).replace("100,10,250000000", "0,8.73569e+07,250000000");
    assert_eq!(parse(damaged.as_bytes()).unwrap().fps, 100.);
    assert!(parse(csv(100000000).as_bytes()).is_err());
    assert!(parse(csv(0).as_bytes()).is_err());
    assert!(parse("Application,MsBetweenPresents\ndota2.exe".as_bytes()).is_err());
}

#[test]
fn filters_other_processes_and_handles_quoted_fields() {
    let text = format!(
        "Application,msBetweenPresents\n\"app,other\",90\ndota2.exe,NA\n{}",
        "dota2.exe,10\n".repeat(25)
    );
    assert_eq!(parse(text.as_bytes()).unwrap().count, 25);
    assert!(parse("FPS\n60".as_bytes()).is_err());
}
