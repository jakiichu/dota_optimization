use super::Sample;
use nvml_wrapper::{
    Nvml,
    enum_wrappers::device::{Clock, TemperatureSensor},
};
use std::{collections::HashMap, env, path::PathBuf, ptr};
use windows_sys::Win32::System::Performance::*;

pub(super) enum Gpu {
    Nvidia(Nvml),
    Engines(Query),
}

impl Gpu {
    pub fn open() -> Option<Self> {
        if let Some(root) = env::var_os("SystemRoot") {
            let path = PathBuf::from(root).join("System32/nvml.dll");
            if let Ok(nvml) = Nvml::builder().lib_path(path.as_os_str()).init()
                && nvml.device_by_index(0).is_ok()
            {
                return Some(Self::Nvidia(nvml));
            }
        }
        Query::open().map(Self::Engines)
    }

    pub fn read(&mut self, s: &mut Sample) {
        match self {
            Self::Nvidia(nvml) => {
                let Ok(device) = nvml.device_by_index(0) else {
                    return;
                };
                s.gpu = device.utilization_rates().ok().map(|u| u.gpu as f64);
                s.gpu_temp = device
                    .temperature(TemperatureSensor::Gpu)
                    .ok()
                    .map(f64::from);
                s.gpu_mhz = device.clock_info(Clock::Graphics).ok().map(f64::from);
                s.vram_mib = device.memory_info().ok().map(|m| m.used as f64 / 1048576.);
            }
            Self::Engines(query) => s.gpu = query.usage(),
        }
    }
}

pub(super) struct Query {
    handle: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

// PDH queries are not thread-affine. Each poll transfers sole ownership to the next worker.
unsafe impl Send for Query {}

impl Drop for Query {
    fn drop(&mut self) {
        // Closing the query also releases its counters.
        unsafe {
            PdhCloseQuery(self.handle);
        }
    }
}

impl Query {
    fn open() -> Option<Self> {
        let mut handle = ptr::null_mut();
        // Both handles are initialized by PDH before use. The path is null-terminated UTF-16.
        unsafe {
            if PdhOpenQueryW(ptr::null(), 0, &mut handle) != 0 {
                return None;
            }
            let mut query = Self {
                handle,
                counter: ptr::null_mut(),
            };
            let path = windows_sys::w!(r"\GPU Engine(*)\Utilization Percentage");
            (PdhAddEnglishCounterW(handle, path, 0, &mut query.counter) == 0).then_some(query)
        }
    }

    fn usage(&mut self) -> Option<f64> {
        let (mut bytes, mut count) = (0, 0);
        // PDH writes an array followed by its null-terminated instance names into the same allocation.
        unsafe {
            if PdhCollectQueryData(self.handle) != 0
                || PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut bytes,
                    &mut count,
                    ptr::null_mut(),
                ) != PDH_MORE_DATA
            {
                return None;
            }
            let slots = (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
            let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); slots];
            if PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                items.as_mut_ptr(),
            ) != 0
            {
                return None;
            }
            let mut engines = HashMap::<String, f64>::new();
            for item in items.get(..count as usize)? {
                if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                    continue;
                }
                let mut len = 0;
                while *item.szName.add(len) != 0 {
                    len += 1
                }
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, len));
                // Sum per-process counters for each engine, then select the busiest 3D engine.
                if let Some((_, engine)) = name.split_once("_luid_")
                    && engine.ends_with("_engtype_3D")
                {
                    *engines.entry(engine.to_owned()).or_default() +=
                        item.FmtValue.Anonymous.doubleValue;
                }
            }
            engines
                .into_values()
                .reduce(f64::max)
                .map(|v| v.clamp(0., 100.))
        }
    }
}
