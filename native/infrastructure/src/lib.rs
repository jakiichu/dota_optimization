mod minimap;
pub use minimap::minimap;
mod config;
mod machine;
mod sensors;

pub use config::load as load_config;
pub use machine::detect as detect_machine;

pub fn open_sensors() -> application::Sensors {
    let mut state = None;
    Box::new(move || {
        let (next, sample) = sensors::sample(state.take());
        state = next;
        sample
    })
}

pub(crate) mod capture;
pub use capture::read_frames;
pub mod autostart;
pub mod instance;
pub mod preferences;
pub mod recordings;
pub mod steam;
pub mod video;

#[cfg(any(target_os = "linux", windows))]
mod benchmark;
#[cfg(any(target_os = "linux", windows))]
pub use benchmark::benchmark;
