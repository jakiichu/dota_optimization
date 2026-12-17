use super::{Sample, Ticks};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

fn ticks() -> Option<Ticks> {
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // All three outputs are writable FILETIME values for the duration of the call.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let count = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
    // Windows includes idle time in kernel time.
    Some(Ticks {
        total: count(kernel) + count(user),
        idle: count(idle),
    })
}

fn memory() -> Option<(f64, f64)> {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // dwLength matches the size of the writable output structure.
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        return None;
    }
    let gib = 1024_f64.powi(3);
    Some((
        (status.ullTotalPhys - status.ullAvailPhys) as f64 / gib,
        status.ullTotalPhys as f64 / gib,
    ))
}

mod gpu;

pub struct State {
    previous: Option<Ticks>,
    gpu: Option<gpu::Gpu>,
}

pub fn sample(previous: Option<State>) -> (Option<State>, Sample) {
    let mut state = previous.unwrap_or_else(|| State {
        previous: None,
        gpu: gpu::Gpu::open(),
    });
    let now = ticks();
    let mut data = Sample {
        cpu: now
            .zip(state.previous)
            .and_then(|(current, old)| current.usage(old)),
        ram: memory(),
        ..Sample::default()
    };
    state.previous = now;
    if let Some(gpu) = &mut state.gpu {
        gpu.read(&mut data);
    }
    (Some(state), data)
}
