use crate::{Frames, video::Preset};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    Speed,
    Balance,
    Quality60,
}

impl Goal {
    pub fn label(self) -> &'static str {
        match self {
            Self::Speed => "Максимум FPS",
            Self::Balance => "Баланс",
            Self::Quality60 => "Качество при 60 FPS",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Measurement {
    pub fps: f64,
    pub low: f64,
    pub p99: f64,
    pub stalls: usize,
    pub fight: f64,
    pub effects: f64,
    pub weakest: usize,
    pub floor: f64,
}

impl Measurement {
    pub fn from_test(f: &Frames) -> Option<Self> {
        let [_, _, fight, effects] = f.stages.as_slice() else {
            return None;
        };
        let mut weakest = 0;
        let mut floor = f.low_one?;
        for (i, (_, stage)) in f.stages.iter().enumerate() {
            let low = stage.low_one?;
            if i == 0 || low < floor {
                weakest = i;
                floor = low;
            }
        }
        Some(Self {
            fps: f.fps,
            low: f.low_one?,
            p99: f.p99,
            stalls: f.stutters,
            fight: fight.1.fps,
            effects: effects.1.fps,
            weakest,
            floor,
        })
    }
    // Same 44-second scenario for every candidate. Cap the penalty at 10%.
    fn score(self) -> f64 {
        (0.45 * self.fps + 0.25 * self.low + 0.15 * self.fight + 0.15 * self.effects)
            * (1. - (self.stalls as f64 * 0.002).min(0.10))
    }
}

fn quality(p: Preset) -> u8 {
    match p {
        Preset::Performance => 0,
        Preset::Competitive => 1,
        Preset::Comfort => 2,
        Preset::Quality => 3,
    }
}

// Rows are baseline followed by Preset::ALL in benchmark order.
// A custom baseline has no known quality rank.
pub fn recommend(goal: Goal, rows: &[Measurement], original: Option<Preset>) -> Option<usize> {
    if rows.len() != Preset::ALL.len() + 1 {
        return None;
    }
    let best = rows.iter().map(|m| m.score()).fold(0., f64::max);
    let mut winner = None;
    let mut rank = None;
    for (i, m) in rows.iter().enumerate() {
        let preset = if i == 0 {
            original
        } else {
            Some(Preset::ALL[i - 1])
        };
        let q = preset.map_or(0, |p| quality(p) + 1);
        let key = match goal {
            Goal::Speed => (0, m.score()),
            Goal::Balance if m.score() >= best * 0.75 => (q, m.score()),
            Goal::Balance => continue,
            Goal::Quality60 if m.floor >= 60. && m.low >= 60. => (q, m.score()),
            Goal::Quality60 => continue,
        };
        if rank.is_none_or(|r| key > r) {
            winner = Some(i);
            rank = Some(key);
        }
    }
    winner
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(fps: f64) -> Measurement {
        Measurement {
            fps,
            low: fps,
            p99: 10.,
            stalls: 0,
            fight: fps,
            effects: fps,
            weakest: 0,
            floor: fps,
        }
    }
    #[test]
    fn goals_and_incomplete_series() {
        let mut rows = [
            sample(80.),
            sample(95.),
            sample(120.),
            sample(85.),
            sample(65.),
        ];
        assert_eq!(recommend(Goal::Speed, &rows[..4], None), None);
        assert_eq!(recommend(Goal::Speed, &rows, None), Some(2));
        assert_eq!(recommend(Goal::Balance, &rows, None), Some(1));
        assert_eq!(recommend(Goal::Quality60, &rows, None), Some(4));
        rows[4].floor = 59.;
        assert_eq!(recommend(Goal::Quality60, &rows, None), Some(3));
        for r in &mut rows {
            r.floor = 45.;
        }
        assert_eq!(recommend(Goal::Quality60, &rows, None), None);
    }
    #[test]
    fn keep_baseline_on_tie_and_penalize_uneven_runs() {
        let mut rows = [sample(100.); 5];
        assert_eq!(recommend(Goal::Speed, &rows, None), Some(0));
        rows[0].stalls = 15;
        rows[1].effects = 60.;
        rows[2].low = 45.;
        assert_eq!(recommend(Goal::Speed, &rows, None), Some(3));
    }
}
