use domain::Sample;
use std::{collections::VecDeque, time::Duration};
pub const HISTORY: usize = 120;
pub const INTERVAL: Duration = Duration::from_secs(1);
#[derive(Default)]
pub struct History(VecDeque<Sample>);
impl History {
    pub fn record(&mut self, sample: Sample) {
        if self.0.len() == HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(sample);
    }
    pub fn samples(&self) -> &VecDeque<Sample> {
        &self.0
    }
}
#[test]
fn oldest_sample_expires() {
    let mut history = History::default();
    for i in 0..=HISTORY {
        history.record(Sample {
            cpu: Some(i as f64),
            ..Default::default()
        });
    }
    assert_eq!(history.samples().len(), HISTORY);
    assert_eq!(history.samples().front().unwrap().cpu, Some(1.));
}
