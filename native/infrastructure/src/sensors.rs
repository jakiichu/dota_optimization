#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
pub use linux::sample;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::sample;

use domain::Sample;
#[derive(Clone, Copy)]
pub struct Ticks {
    total: u64,
    idle: u64,
}

impl Ticks {
    #[cfg(not(windows))]
    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.split_whitespace();
        if fields.next()? != "cpu" {
            return None;
        }
        // Guest time is already included in user and nice.
        let mut counters = [0u64; 8];
        for value in &mut counters {
            *value = fields.next()?.parse().ok()?;
        }
        Some(Self {
            total: counters.iter().sum(),
            idle: counters[3] + counters[4],
        })
    }

    fn usage(self, previous: Self) -> Option<f64> {
        let total = self.total.checked_sub(previous.total)?;
        let idle = self.idle.checked_sub(previous.idle)?;
        let busy = total.checked_sub(idle)?;
        (total > 0).then(|| 100. * busy as f64 / total as f64)
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;
    use linux::memory;
    #[test]
    fn cpu_excludes_guest_and_counts_iowait_as_idle() {
        let old = Ticks::parse("cpu 10 0 0 80 10 0 0 0 0 0").unwrap();
        let now = Ticks::parse("cpu 35 0 0 150 15 0 0 0 10 0").unwrap();
        assert_eq!(now.usage(old), Some(25.));
        assert_eq!(now.usage(now), None);
        assert_eq!(old.usage(now), None);
    }
    #[test]
    fn memory_uses_available_including_reclaimable_cache() {
        assert_eq!(
            memory("MemTotal: 2097152 kB\nMemFree: 1 kB\nMemAvailable: 1048576 kB"),
            Some((1., 2.))
        );
        assert_eq!(memory("MemTotal: 42 kB"), None);
    }
}
