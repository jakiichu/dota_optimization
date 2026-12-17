pub mod settings;
#[derive(Clone)]
pub struct Machine {
    pub name: String,
    pub details: Vec<String>,
}

#[derive(Default)]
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
