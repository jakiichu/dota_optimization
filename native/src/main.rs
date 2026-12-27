#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() -> std::io::Result<()> {
    let autostart = std::env::args_os().skip(1).any(|arg| arg == "--autostart");
    let Some(instance) = infrastructure::instance::Instance::acquire(autostart)? else {
        return Ok(());
    };
    let (tx, rx) = async_channel::bounded(1);
    let listener = std::sync::Arc::new(instance);
    let guard = listener.clone();
    std::thread::Builder::new()
        .name("kadroskop-activate".into())
        .spawn(move || {
            while listener.wait().is_ok() {
                if tx.send_blocking(()).is_err() {
                    break;
                }
            }
        })?;
    presentation::run(
        application::Services {
            #[cfg(any(target_os = "linux", windows))]
            benchmark: infrastructure::benchmark,
            autostart: infrastructure::autostart::configure,
            load_preferences: infrastructure::preferences::load,
            save_preferences: infrastructure::preferences::save,
            recordings: infrastructure::recordings::STORE,
            read_frames: infrastructure::read_frames,
            load_config: infrastructure::load_config,
            minimap: infrastructure::minimap,
            video: infrastructure::video::STORE,
            steam: infrastructure::steam::STORE,
            detect_machine: infrastructure::detect_machine,
            open_sensors: infrastructure::open_sensors,
        },
        autostart,
        rx,
    );
    drop(guard);
    Ok(())
}
