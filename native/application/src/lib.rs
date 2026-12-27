mod editor;
mod monitor;
pub mod steam;
pub mod video;
use domain::{Machine, Sample, settings::Draft};
pub use editor::EditSession;
pub use monitor::{HISTORY, History, INTERVAL};
use std::{io, sync::Arc};

pub trait Document: Send + Sync {
    fn values(&self) -> &Draft;
    fn minimal_effects(&self) -> bool;
    fn optimization(&self) -> domain::settings::Optimization;
    fn save(
        &self,
        changes: Draft,
        minimal: bool,
        mode: domain::settings::Optimization,
    ) -> io::Result<Arc<dyn Document>>;
}

pub type LoadConfig = fn() -> io::Result<Arc<dyn Document>>;
pub type Sensors = Box<dyn FnMut() -> Sample + Send>;

#[derive(Clone, Copy)]
pub struct Services {
    #[cfg(any(target_os = "linux", windows))]
    pub benchmark: Benchmark,
    pub autostart: fn(Option<bool>) -> io::Result<bool>,
    pub load_preferences: fn() -> io::Result<domain::Preferences>,
    pub save_preferences: fn(&domain::Preferences) -> io::Result<()>,
    pub recordings: RecordingStore,
    pub read_frames: ReadFrames,
    pub load_config: LoadConfig,
    pub minimap: fn() -> Option<Vec<u8>>,
    pub video: video::VideoStore,
    pub steam: steam::Store,
    pub detect_machine: fn() -> Option<Machine>,
    pub open_sensors: fn() -> Sensors,
}

#[cfg(any(target_os = "linux", windows))]
#[derive(Default)]
pub struct FrameProgress {
    pub tested: std::sync::Mutex<Option<video::TestedVideo>>,
    pub measured_seconds: std::sync::atomic::AtomicU32,
    pub setup_account: std::sync::Mutex<Option<String>>,
    pub test_mode: std::sync::Mutex<String>,
    pub addon_present: std::sync::atomic::AtomicBool,
    pub profile: std::sync::Mutex<String>,
    pub series: std::sync::Mutex<Vec<(String, domain::Frames)>>,
    pub pass: std::sync::atomic::AtomicUsize,
    pub recovery: std::sync::atomic::AtomicBool,
    pub stage: std::sync::atomic::AtomicU32,
    pub stop: std::sync::atomic::AtomicBool,
    pub count: std::sync::atomic::AtomicUsize,
    pub fps: std::sync::atomic::AtomicU32,
}
pub enum FrameSource {
    #[cfg(target_os = "linux")]
    MangoHud(u32, Arc<FrameProgress>),
    File(std::path::PathBuf),
    #[cfg(windows)]
    PresentMon(u32),
}
pub type ReadFrames = fn(FrameSource) -> Result<domain::Frames, String>;

mod comparison;
pub use comparison::{Run, Runs};
pub type Archive = (
    Vec<(std::path::PathBuf, domain::Recording, domain::RecordingInfo)>,
    usize,
);

#[derive(Clone, Copy)]
pub struct RecordingStore {
    pub load: fn() -> io::Result<Archive>,
    pub rename: fn(&std::path::Path, &str) -> io::Result<()>,
    pub save: fn(&domain::Recording, &domain::RecordingInfo) -> io::Result<std::path::PathBuf>,
    pub delete: fn(&std::path::Path) -> io::Result<()>,
}

#[cfg(any(target_os = "linux", windows))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BenchAction {
    Status,
    Install,
    Remove,
    Compare,
    CompareMode(domain::settings::Optimization),
    Restore,
    RunWithoutMode,
    Run,
}
#[cfg(any(target_os = "linux", windows))]
pub type Benchmark = fn(BenchAction, &FrameProgress) -> Result<Option<domain::Frames>, String>;
