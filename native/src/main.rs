fn main() {
    presentation::run(application::Services {
        load_config: infrastructure::load_config,
        detect_machine: infrastructure::detect_machine,
        open_sensors: infrastructure::open_sensors,
    });
}
