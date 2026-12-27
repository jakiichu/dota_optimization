use domain::Machine;
#[cfg(target_os = "linux")]
pub fn detect() -> Option<Machine> {
    use std::{fs, process::Command};

    let name = fs::read_to_string("/proc/sys/kernel/hostname").ok()?;
    let cpu = fs::read_to_string("/proc/cpuinfo").ok().and_then(|info| {
        info.lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(key, _)| key.trim() == "model name")
            .map(|(_, value)| value.trim().to_owned())
    });
    let os = fs::read_to_string("/etc/os-release").ok().and_then(|info| {
        info.lines()
            .find_map(|line| line.strip_prefix("PRETTY_NAME="))
            .map(|value| value.trim_matches('"').to_owned())
    });
    let mut details = vec![("Процессор", cpu.unwrap_or_else(|| "Нет данных".into()))];
    if let Ok(output) = Command::new("lspci").env("LC_ALL", "C").output() {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Some((kind, model)) = line.split_once(": ")
                && [
                    "VGA compatible controller",
                    "3D controller",
                    "Display controller",
                ]
                .iter()
                .any(|key| kind.ends_with(key))
            {
                details.push(("Видеокарта", model.to_owned()));
            }
        }
    }
    if details.len() == 1 {
        details.push(("Видеокарта", "Нет данных".into()));
    }
    details.push(("Система", os.unwrap_or_else(|| "Linux".into())));
    Some(Machine {
        name: name.trim().to_owned(),
        details,
    })
}

#[cfg(windows)]
pub fn detect() -> Option<Machine> {
    let name = std::env::var("COMPUTERNAME").ok()?;
    let mut details = vec![("Система", String::from("Windows"))];
    if let Ok(cpu) = std::env::var("PROCESSOR_IDENTIFIER") {
        details.push(("Процессор", cpu));
    }
    Some(Machine { name, details })
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn detect() -> Option<Machine> {
    None
}
