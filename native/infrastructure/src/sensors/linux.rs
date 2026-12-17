use super::{Sample, Ticks};
use std::{fs, path::Path};
pub(super) fn memory(info: &str) -> Option<(f64, f64)> {
    let kib = |key: &str| {
        info.lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    };
    let total = kib("MemTotal:")?;
    let used = total.checked_sub(kib("MemAvailable:")?)?;
    (total > 0).then_some((used as f64 / 1048576., total as f64 / 1048576.))
}

fn read(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn number(path: impl AsRef<Path>) -> Option<f64> {
    read(path)?.trim().parse().ok()
}

pub fn sample(previous: Option<Ticks>) -> (Option<Ticks>, Sample) {
    let ticks = read("/proc/stat").and_then(|s| Ticks::parse(s.lines().next()?));
    let mut data = Sample {
        cpu: ticks.zip(previous).and_then(|(now, old)| now.usage(old)),
        ram: read("/proc/meminfo").and_then(|s| memory(&s)),
        ..Sample::default()
    };
    if let Some(info) = read("/proc/cpuinfo") {
        let mut sum = 0.;
        let mut count = 0;
        for line in info.lines() {
            if let Some((key, value)) = line.split_once(':')
                && key.trim() == "cpu MHz"
                && let Ok(mhz) = value.trim().parse::<f64>()
            {
                sum += mhz;
                count += 1;
            }
        }
        data.cpu_mhz = (count > 0).then(|| sum / count as f64);
    }
    for entry in fs::read_dir("/sys/class/hwmon")
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = entry.path();
        if matches!(
            read(path.join("name")).as_deref().map(str::trim),
            Some("k10temp" | "coretemp" | "zenpower")
        ) {
            data.cpu_temp = number(path.join("temp1_input")).map(|v| v / 1000.);
            break;
        }
    }
    for entry in fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
    {
        let name = entry.file_name();
        if !name
            .to_string_lossy()
            .strip_prefix("card")
            .is_some_and(|id| id.parse::<u32>().is_ok())
        {
            continue;
        }
        let device = entry.path().join("device");
        let Some(load) = number(device.join("gpu_busy_percent")) else {
            continue;
        };
        data.gpu = Some(load);
        data.vram_mib = number(device.join("mem_info_vram_used")).map(|v| v / 1048576.);
        if let Some(hw) = fs::read_dir(device.join("hwmon"))
            .ok()
            .and_then(|mut d| d.find_map(Result::ok))
        {
            data.gpu_temp = number(hw.path().join("temp1_input")).map(|v| v / 1000.);
            data.gpu_mhz = number(hw.path().join("freq1_input")).map(|v| v / 1e6);
        }
        break;
    }
    (ticks, data)
}
