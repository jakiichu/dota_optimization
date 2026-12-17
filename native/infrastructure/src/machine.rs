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
    let mut details = cpu.into_iter().collect::<Vec<_>>();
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
                details.push(model.to_owned());
            }
        }
    }
    details.extend(os);
    Some(Machine {
        name: name.trim().to_owned(),
        details,
    })
}

#[cfg(windows)]
pub fn detect() -> Option<Machine> {
    let name = std::env::var("COMPUTERNAME").ok()?;
    let mut details = vec![String::from("Windows")];
    if let Ok(cpu) = std::env::var("PROCESSOR_IDENTIFIER") {
        details.push(cpu);
    }
    Some(Machine { name, details })
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn detect() -> Option<Machine> {
    None
}
