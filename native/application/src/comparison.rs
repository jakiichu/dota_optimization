use domain::{Frames, Sample};

pub struct Run {
    pub label: String,
    pub values: Vec<Option<f64>>,
}

impl Run {
    pub fn frames(f: &Frames, _source: &str) -> Self {
        Self {
            label: format!("{} кадров · {:.1} FPS", f.count, f.fps),
            values: vec![
                Some(f.fps),
                Some(f.p99),
                f.stutter_episodes
                    .then(|| f.stutters as f64 * 60. / f.seconds),
            ],
        }
    }

    pub fn load(samples: &[Sample]) -> Option<Self> {
        let mut values = vec![];
        let metrics: [fn(&Sample) -> Option<f64>; 3] = [
            |s| s.cpu,
            |s| s.gpu,
            |s| s.ram.filter(|(_, t)| *t > 0.).map(|(u, t)| 100. * u / t),
        ];
        for metric in metrics {
            let (total, peak, n) = samples
                .iter()
                .filter_map(metric)
                .fold((0., 0_f64, 0), |(sum, max, n), v| {
                    (sum + v, max.max(v), n + 1)
                });
            values.push((n > 0).then(|| total / n as f64));
            values.push((n > 0).then_some(peak));
        }
        values.iter().any(Option::is_some).then(|| Self {
            label: format!("Замеров: {}", samples.len()),
            values,
        })
    }
}

impl SavedRun {
    pub fn title(&self) -> &str {
        if !self.info.name.is_empty() {
            return &self.info.name;
        }
        match &self.recording {
            domain::Recording::Load(_) => "Нагрузка системы",
            domain::Recording::Report { source, .. } => source,
        }
    }

    pub fn details(&self) -> String {
        let duration = match &self.recording {
            domain::Recording::Load(samples) => self
                .info
                .duration
                .map_or_else(|| format!("≈ {} с", samples.len()), |d| format!("{d:.1} с")),
            domain::Recording::Report { frames, .. } => format!("{:.1} с", frames.seconds),
        };
        format!("{} · {} · {}", self.date, duration, self.summary.label)
    }
}

pub struct SavedRun {
    pub info: domain::RecordingInfo,
    pub date: String,
    pub summary: Run,
    pub recording: domain::Recording,
    pub path: Option<std::path::PathBuf>,
}

#[derive(Default)]
pub struct Runs {
    pub entries: Vec<SavedRun>,
    pub pair: [usize; 2],
}

impl Runs {
    pub fn add(
        &mut self,
        summary: Run,
        recording: domain::Recording,
        path: Option<std::path::PathBuf>,
    ) {
        let last = self.entries.len();
        let date = path
            .as_ref()
            .and_then(|p| {
                p.file_name()?
                    .to_str()?
                    .split_once('-')?
                    .0
                    .parse::<u128>()
                    .ok()
            })
            .and_then(|ns| {
                chrono::DateTime::from_timestamp((ns / 1_000_000_000).try_into().ok()?, 0)
            })
            .map(|dt| {
                dt.with_timezone(&chrono::Local)
                    .format("%d.%m.%Y %H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(|| "Без даты".into());
        self.entries.push(SavedRun {
            date,
            info: Default::default(),
            summary,
            recording,
            path,
        });
        self.pair = [last.saturating_sub(1), last];
    }
    pub fn clear(&mut self, delete: fn(&std::path::Path) -> std::io::Result<()>) {
        self.entries.retain(|entry| {
            entry
                .path
                .as_deref()
                .is_some_and(|path| delete(path).is_err())
        });
        let last = self.entries.len().saturating_sub(1);
        self.pair = [last.saturating_sub(1), last];
    }

    pub fn remove(
        &mut self,
        index: usize,
        delete: fn(&std::path::Path) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let Some(entry) = self.entries.get(index) else {
            return Ok(());
        };
        if let Some(path) = &entry.path {
            delete(path)?;
        }
        self.entries.remove(index);
        if self.pair.contains(&index) {
            let last = self.entries.len().saturating_sub(1);
            self.pair = [last.saturating_sub(1), last];
        } else {
            self.pair = self.pair.map(|i| if i > index { i - 1 } else { i });
        }
        Ok(())
    }

    pub fn select(&mut self, side: usize, index: usize) {
        if self.pair[1 - side] == index {
            self.pair.swap(0, 1);
        } else {
            self.pair[side] = index;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_sensors_are_not_zeroes() {
        assert!(Run::load(&[]).is_none());
        let samples = [Some(0.), None, Some(50.)].map(|cpu| Sample {
            cpu,
            ..Default::default()
        });
        let run = Run::load(&samples).unwrap();
        assert_eq!(run.values, [Some(25.), Some(50.), None, None, None, None]);
    }
    #[test]
    fn clear_keeps_only_failed_deletions() {
        let mut runs = Runs::default();
        for path in [Some("ok.json"), None, Some("locked.json")] {
            let samples = vec![Sample {
                cpu: Some(10.),
                ..Default::default()
            }];
            runs.add(
                Run::load(&samples).unwrap(),
                domain::Recording::Load(samples),
                path.map(Into::into),
            );
        }
        runs.clear(|path| {
            if path.ends_with("locked.json") {
                Err(std::io::Error::other("locked"))
            } else {
                Ok(())
            }
        });
        assert_eq!(runs.entries.len(), 1);
        assert!(
            runs.entries[0]
                .path
                .as_ref()
                .unwrap()
                .ends_with("locked.json")
        );
        assert_eq!(runs.pair, [0, 0]);
        runs.clear(|_| Ok(()));
        assert!(runs.entries.is_empty());
    }
    #[test]
    fn latest_pair_and_swap() {
        let mut runs = Runs::default();
        for _ in 0..3 {
            runs.add(
                Run {
                    label: String::new(),
                    values: vec![],
                },
                domain::Recording::Load(vec![]),
                Some("test.json".into()),
            );
        }
        assert_eq!(runs.pair, [1, 2]);
        runs.select(0, 2);
        assert_eq!(runs.pair, [2, 1]);
        runs.select(1, 0);
        assert_eq!(runs.pair, [2, 0]);
        assert!(
            runs.remove(1, |_| Err(std::io::Error::other("failed")))
                .is_err()
        );
        assert_eq!(runs.entries.len(), 3);
        runs.remove(1, |_| Ok(())).unwrap();
        assert_eq!(runs.pair, [1, 0]);
        runs.remove(0, |_| Ok(())).unwrap();
        assert_eq!(runs.pair, [0, 0]);
        runs.remove(0, |_| Ok(())).unwrap();
        assert!(runs.entries.is_empty());
    }
    #[test]
    fn stutters_are_normalized() {
        let mut frames = Frames::analyze(vec![10.; 100]).unwrap();
        frames.stutters = 1;
        assert_eq!(Run::frames(&frames, "test").values[2], Some(60.));
        frames.stutter_episodes = false;
        assert_eq!(Run::frames(&frames, "legacy").values[2], None);
    }
}
