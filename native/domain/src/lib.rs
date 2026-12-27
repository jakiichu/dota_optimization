pub mod keyvalues;
pub mod recommendation;
pub mod settings;
pub mod video;
#[derive(Clone)]
pub struct Machine {
    pub name: String,
    pub details: Vec<(&'static str, String)>,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Sample {
    pub cpu: Option<f64>,
    pub cpu_temp: Option<f64>,
    pub cpu_mhz: Option<f64>,
    pub gpu: Option<f64>,
    pub gpu_temp: Option<f64>,
    pub gpu_mhz: Option<f64>,
    pub vram_mib: Option<f64>,
    pub ram: Option<(f64, f64)>,
}

mod frames;
pub use frames::Frames;

#[derive(serde::Serialize, serde::Deserialize)]
pub enum Recording {
    Load(Vec<Sample>),
    Report { source: String, frames: Frames },
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct RecordingInfo {
    pub name: String,
    pub duration: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartPage {
    #[default]
    Overview,
    Capture,
    Config,
    Compare,
    Monitor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub start: StartPage,
    pub compact: bool,
    pub duration: u32,
    pub period: usize,
    pub close_to_tray: bool,
    pub background_keys: bool,
    pub shortcuts: [Shortcut; 2],
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            start: StartPage::Overview,
            compact: false,
            duration: 60,
            period: 120,
            close_to_tray: true,
            background_keys: false,
            shortcuts: [119, 120].map(|code| Shortcut {
                code,
                ctrl: true,
                shift: true,
                alt: false,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Shortcut {
    pub code: u8,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Shortcut {
    pub fn valid(self) -> bool {
        matches!(self.code, 112..=123)
            || ((self.ctrl || self.alt)
                && (self.code.is_ascii_uppercase() || self.code.is_ascii_digit()))
    }
    pub fn label(self) -> String {
        let mut keys = String::new();
        if self.ctrl {
            keys.push_str("Ctrl+");
        }
        if self.alt {
            keys.push_str("Alt+");
        }
        if self.shift {
            keys.push_str("Shift+");
        }
        if self.code >= 112 {
            keys.push_str(&format!("F{}", self.code - 111));
        } else {
            keys.push(self.code as char);
        }
        keys
    }
}
