mod editor;
mod monitor;
use domain::{Machine, Sample, settings::Draft};
pub use editor::EditSession;
pub use monitor::{HISTORY, History, INTERVAL};
use std::{io, sync::Arc};

pub trait Document: Send + Sync {
    fn values(&self) -> &Draft;
    fn save(&self, changes: Draft) -> io::Result<Arc<dyn Document>>;
}

pub type LoadConfig = fn() -> io::Result<Arc<dyn Document>>;
pub type Sensors = Box<dyn FnMut() -> Sample + Send>;

#[derive(Clone, Copy)]
pub struct Services {
    pub load_config: LoadConfig,
    pub detect_machine: fn() -> Option<Machine>,
    pub open_sensors: fn() -> Sensors,
}
