use super::*;
use std::collections::BTreeMap;

fn segments(input: impl io::Read, marks: &[i64], hz: i64, pid: u32) -> io::Result<Vec<Vec<f64>>> {
    if hz <= 0 || marks.len() != 8 || marks.windows(2).any(|p| p[0] >= p[1]) {
        return Err(Error::other("Некорректные границы этапов PresentMon."));
    }
    let mut csv = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(input);
    let h = csv.headers()?;
    let col = |key: &str| {
        h.iter()
            .position(|v| v.eq_ignore_ascii_case(key))
            .ok_or_else(|| Error::other(format!("Нет колонки {key}. Проверьте версию PresentMon.")))
    };
    let (process, chain, qpc) = (
        col("ProcessID")?,
        col("SwapChainAddress")?,
        col("TimeInQPC").or_else(|_| col("CPUStartQPC"))?,
    );
    let mut chains = BTreeMap::new();
    for row in csv.records() {
        let row = row?;
        if row[process].parse::<u32>() != Ok(pid) {
            continue;
        }
        let tick = row[qpc]
            .parse::<i64>()
            .map_err(|_| Error::other("Некорректное время кадра PresentMon."))?;
        if tick >= marks[0] && tick <= marks[7] {
            chains
                .entry(row[chain].to_owned())
                .or_insert_with(Vec::new)
                .push(tick);
        }
    }
    // Overlay presents must never shorten intervals on the main swap chain.
    let ticks = chains.into_values().max_by_key(Vec::len).ok_or_else(|| {
        Error::other("PresentMon не записал кадры Dota 2. Проверьте права на трассировку.")
    })?;
    if ticks.windows(2).any(|w| w[1] <= w[0]) {
        return Err(Error::other("Нарушен порядок кадров PresentMon."));
    }
    Ok(marks
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            ticks
                .windows(2)
                .filter(|w| w[0] >= pair[0] && w[1] <= pair[1])
                .map(|w| (w[1] - w[0]) as f64 * 1000. / hz as f64)
                .collect()
        })
        .collect())
}

#[cfg(windows)]
pub(super) use platform::*;
#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        os::windows::process::CommandExt,
        path::PathBuf,
        process::{Child, Command, Stdio},
    };
    use windows_sys::Win32::System::Performance::{
        QueryPerformanceCounter, QueryPerformanceFrequency,
    };

    // Steam is the launcher, so its child PID is not necessarily Dota's.
    pub(in crate::benchmark) fn process(close: bool) -> Option<u32> {
        let script = r#"
        $ErrorActionPreference='Stop'
        $games=@(Get-CimInstance Win32_Process -Filter "Name='dota2.exe'" | Where-Object {
          $_.CommandLine -match '(?:^|\s)"?\+dota_launch_custom_game"?\s+"?kadroskop_5v5"?\s+"?dota"?(?:\s|$)'
        })
        if ($games.Count -ne 1) {exit 1}
        $game=Get-Process -Id $games[0].ProcessId
        if ($game.ProcessName -ne 'dota2') {exit 1}
        if ($env:KADROSKOP_CLOSE_TEST -eq '1') { [void]$game.CloseMainWindow() }
        $game.Id
        "#;
        let output = Command::new("powershell.exe")
            .creation_flags(0x08000000)
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("KADROSKOP_CLOSE_TEST", if close { "1" } else { "0" })
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        String::from_utf8_lossy(&output.stdout).trim().parse().ok()
    }

    pub(in crate::benchmark) struct Recorder {
        child: Child,
        dir: tempfile::TempDir,
        exe: PathBuf,
        session: String,
        marks: Vec<i64>,
        hz: i64,
        pid: u32,
    }
    impl Recorder {
        pub(in crate::benchmark) fn start() -> io::Result<Self> {
            let pid=process(false).ok_or_else(||Error::other("Не удалось определить процесс тестовой Dota 2. Проверьте PowerShell и права доступа."))?;
            let mut hz = 0;
            if unsafe { QueryPerformanceFrequency(&mut hz) } == 0 {
                return Err(Error::other("Недоступен системный таймер Windows."));
            }
            let dir = tempfile::tempdir()?;
            let exe = crate::capture::presentmon()?;
            let session = format!("Kadroskop-{}-{pid}", std::process::id());
            let child = Command::new(&exe)
                .creation_flags(0x08000000)
                .args([
                    "--process_id",
                    &pid.to_string(),
                    "--session_name",
                    &session,
                    "--qpc_time",
                    "--no_console_stats",
                    "--timed",
                    "100",
                    "--terminate_after_timed",
                    "--terminate_on_proc_exit",
                    "--output_file",
                ])
                .arg(dir.path().join("frames.csv"))
                .spawn()?;
            Ok(Self {
                child,
                dir,
                exe,
                session,
                marks: vec![],
                hz,
                pid,
            })
        }
        pub(in crate::benchmark) fn mark(&mut self) -> io::Result<()> {
            let mut tick = 0;
            if unsafe { QueryPerformanceCounter(&mut tick) } == 0 {
                return Err(Error::other("Не удалось прочитать системный таймер."));
            }
            if let Some(status) = self.child.try_wait()? {
                return Err(Error::other(format!(
                    "PresentMon остановился ({status}). Проверьте права на трассировку."
                )));
            }
            self.marks.push(tick);
            Ok(())
        }
        fn stop(&mut self) -> io::Result<()> {
            if self.child.try_wait()?.is_some() {
                return Ok(());
            }
            let mut stop = Command::new(&self.exe)
                .creation_flags(0x08000000)
                .args([
                    "--session_name",
                    &self.session,
                    "--terminate_existing_session",
                ])
                .stdout(Stdio::null())
                .spawn()?;
            for _ in 0..100 {
                if self.child.try_wait()?.is_some() && stop.try_wait()?.is_some() {
                    return Ok(());
                }
                sleep(Duration::from_millis(100));
            }
            let _ = stop.kill();
            let _ = stop.wait();
            Err(Error::other("PresentMon не завершил запись вовремя."))
        }
        pub(in crate::benchmark) fn finish(&mut self) -> io::Result<Frames> {
            self.stop()?;
            let csv = fs::File::open(self.dir.path().join("frames.csv"))?;
            analyze_segments(segments(csv, &self.marks, self.hz, self.pid)?)
        }
    }
    impl Drop for Recorder {
        fn drop(&mut self) {
            if self.stop().is_err() {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_windows_scenes_exclude_transitions_and_long_warmup() {
        let mut csv = String::from(
            "Application,ProcessID,SwapChainAddress,TimeInQPC,MsBetweenPresents,CPUStartQPC\r\n",
        );
        let mut marks = Vec::new();
        let mut tick = 123456789000i64;
        for seconds in [8, 8, 8, 20] {
            tick += 25000000;
            marks.push(tick);
            for _ in 0..=seconds * 100 {
                csv.push_str(&format!("dota2.exe,123,0x1,{tick},10,0\r\n"));
                tick += 100000;
            }
            marks.push(tick - 100000);
        }
        let frames =
            analyze_segments(segments(csv.as_bytes(), &marks, 10_000_000, 123).unwrap()).unwrap();
        assert_eq!(frames.count, 4400);
        assert_eq!(frames.seconds, 44.);
        assert_eq!(frames.fps, 100.);
        assert_eq!(frames.stutters, 0);
        assert_eq!(frames.stages.len(), 4);
    }

    #[test]
    fn refuses_ambiguous_time_order_or_missing_clock() {
        for csv in [
            "ProcessID,SwapChainAddress,TimeInQPC\n1,x,7\n1,x,5\n",
            "ProcessID,SwapChainAddress,FrameTime\n1,x,10\n",
        ] {
            assert!(segments(csv.as_bytes(), &[1, 10, 20, 30, 40, 50, 60, 70], 1000, 1).is_err());
        }
    }

    #[test]
    fn only_complete_frames_of_the_main_chain_inside_each_scene() {
        let mut csv = String::from("ProcessID,SwapChainAddress,CPUStartQPC,FrameTime\r\n");
        for t in 0..100 {
            csv.push_str(&format!(
                "7,main,{},10\r\n8,other,{},10\r\n",
                t * 100,
                t * 100
            ));
            if t % 2 == 0 {
                csv.push_str(&format!("7,overlay,{},20\r\n", t * 100));
            }
        }
        let marks = [150, 750, 2100, 2300, 3000, 3500, 4100, 4800];
        let parts = segments(csv.as_bytes(), &marks, 10_000, 7).unwrap();
        assert_eq!(
            parts,
            [vec![10.; 5], vec![10.; 2], vec![10.; 5], vec![10.; 7]]
        );
        assert!(segments(csv.as_bytes(), &marks, 10_000, 9).is_err());
        assert!(segments(csv.as_bytes(), &marks[..6], 10_000, 7).is_err());
    }
}
