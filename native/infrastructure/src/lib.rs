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
