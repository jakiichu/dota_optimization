#[derive(serde::Serialize, serde::Deserialize)]
pub struct Frames {
    #[serde(default)]
    pub low_one: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stages: Vec<(String, Frames)>,
    pub count: usize,
    pub seconds: f64,
    pub fps: f64,
    pub p99: f64,
    pub stutters: usize,
    /// Missing in legacy reports that counted individual slow frames.
    #[serde(default)]
    pub stutter_episodes: bool,
    pub worst: Option<(f64, f64)>,
    pub peaks: Vec<f64>,
}

impl Frames {
    pub fn analyze(mut times: Vec<f64>) -> Result<Self, String> {
        times.retain(|v| v.is_finite() && *v > 0.);
        let count = times.len();
        if count < 19 {
            return Err("Для разбора нужно хотя бы 19 кадров Dota 2.".into());
        }
        let mut elapsed = 0.;
        // Avoid counting small pacing variations at high FPS as hitches.
        const MIN_FRAME_MS: f64 = 25.;
        const RECOVERY_MS: f64 = 50.;
        let mut last_spike_end = None;
        let mut stutters = 0;
        let mut worst = None;
        let mut window = [0.; 19];
        for (i, &ms) in times.iter().enumerate() {
            let frame_start = elapsed;
            elapsed += ms;
            if ms < MIN_FRAME_MS {
                continue;
            }
            let local = &times[i.saturating_sub(9)..(i + 10).min(count)];
            let w = &mut window[..local.len()];
            w.copy_from_slice(local);
            w.sort_unstable_by(f64::total_cmp);
            let median = (w[(w.len() - 1) / 2] + w[w.len() / 2]) / 2.;
            if ms >= 2. * median {
                // A new episode requires 50 ms of normal frames, excluding
                // the duration of both spikes themselves.
                if last_spike_end.is_none_or(|end| frame_start - end >= RECOVERY_MS) {
                    stutters += 1;
                }
                last_spike_end = Some(elapsed);
                if worst.is_none_or(|(_, peak)| ms > peak) {
                    worst = Some((frame_start / 1000., ms));
                }
            }
        }
        let peaks = times
            .chunks(count.div_ceil(100))
            .map(|chunk| chunk.iter().copied().fold(0., f64::max))
            .collect();
        times.sort_unstable_by(f64::total_cmp);
        let seconds = elapsed / 1000.;
        let slowest = &times[count - count.div_ceil(100)..];
        Ok(Self {
            low_one: Some(1000. * slowest.len() as f64 / slowest.iter().sum::<f64>()),
            stages: Vec::new(),
            count,
            seconds,
            fps: count as f64 / seconds,
            p99: times[(count * 99).div_ceil(100) - 1],
            stutters,
            stutter_episodes: true,
            worst,
            peaks,
        })
    }
}

#[test]
fn isolated_stall_has_position_and_duration() {
    let mut times = vec![10.; 50];
    times[20] = 60.;
    let result = Frames::analyze(times).unwrap();
    assert_eq!(result.worst, Some((0.2, 60.)));
    assert_eq!(result.stutters, 1);
    assert_eq!(result.p99, 60.);
    assert_eq!(result.seconds, 0.55);
}
#[test]
fn stable_frames_and_invalid_data() {
    let result = Frames::analyze(vec![10.; 100]).unwrap();
    assert_eq!(result.fps, 100.);
    assert_eq!(result.stutters, 0);
    assert!(Frames::analyze(vec![f64::NAN; 100]).is_err());
}

#[test]
fn low_one_uses_mean_duration_of_slowest_frames() {
    let mut times = vec![5.; 200];
    times[0] = 10.;
    times[1] = 30.;
    let frames = Frames::analyze(times).unwrap();
    assert_eq!(frames.low_one, Some(50.));
}

#[test]
fn short_pacing_variations_and_constant_low_fps_are_not_hitches() {
    for times in [[5., 5., 5., 15.].repeat(50), vec![40.; 100]] {
        let f = Frames::analyze(times).unwrap();
        assert_eq!(f.stutters, 0);
        assert!(f.worst.is_none());
    }
}

#[test]
fn spikes_require_both_thresholds() {
    for (normal, spike, expected) in [(5., 24.99, 0), (5., 25., 1), (20., 39., 0), (20., 40., 1)] {
        let mut times = vec![normal; 50];
        times[25] = spike;
        assert_eq!(Frames::analyze(times).unwrap().stutters, expected);
    }
}

#[test]
fn episodes_split_after_fifty_ms_of_recovery_and_keep_peak_position() {
    let mut times = vec![10.; 60];
    times[20] = 60.;
    times[21] = 70.;
    times[26] = 90.; // 40 ms since previous spike ended
    times[32] = 50.; // 50 ms of recovery
    let f = Frames::analyze(times).unwrap();
    assert_eq!(f.stutters, 2);
    assert_eq!(f.worst, Some((0.37, 90.)));
    assert!(f.stutter_episodes);
}
