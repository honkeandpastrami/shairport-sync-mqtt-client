use std::time::Duration;

use super::*;
use crate::model::fixtures::PLAYER_STATISTICS;

fn stats(underruns: u64, resyncs: u64) -> PlayerStatistics {
    PlayerStatistics {
        underruns,
        resyncs,
        ..PlayerStatistics::parse(PLAYER_STATISTICS.as_bytes()).unwrap()
    }
}

struct Feed {
    tracker: SummaryTracker,
    now: Instant,
}

impl Feed {
    fn new() -> Self {
        Self {
            tracker: SummaryTracker::default(),
            now: Instant::now(),
        }
    }

    fn push(&mut self, secs: f64, p: PlayerStatistics) -> Option<Figures> {
        self.now += Duration::from_secs_f64(secs);
        self.tracker.push(p, Some(StreamType::Classic), self.now)
    }

    fn missing(&mut self, missing: u64) {
        self.tracker.on_receiver(ReceiverStatistics {
            missing,
            too_late: 0,
            retries: 0,
        });
    }
}

#[test]
fn figures_are_taken_as_they_are() {
    let mut f = Feed::new();
    assert!(f.push(2.0, stats(0, 0)).is_none(), "baseline");
    let w = f.push(2.0, stats(0, 0)).unwrap();
    assert_eq!(w.window_secs, 2.0);
    assert_eq!(w.avg_sync_error_ms, Some(-0.41));
    assert_eq!(w.all_correction_ppm, Some(22.7));
    assert_eq!(w.min_dac_queue_ms, Some(195.7));
    assert_eq!(w.min_buffer_ms, Some(1548.5));
    assert_eq!(w.faults.total(), 0);
    // Not reported, so not made up.
    assert_eq!(w.net_correction_ppm, None);
    assert_eq!(w.max_dac_queue_ms, None);
    assert_eq!(w.output_fps_corrected, None);
    assert_eq!(w.silence_fraction, None);
}

#[test]
fn faults_are_increases_of_the_totals() {
    let mut f = Feed::new();
    f.missing(5);
    f.push(2.0, stats(1, 1));
    f.missing(7);
    let w = f.push(2.0, stats(1, 2)).unwrap();
    assert_eq!(w.faults.missing_packets, Some(2));
    assert_eq!(w.faults.resyncs, Some(1));
    assert_eq!(w.faults.output_breaks, Some(0));
    assert_eq!(w.faults.kinds(), ["Missing packets", "Resyncs"]);
}

#[test]
fn a_play_session_starts_a_new_baseline() {
    let mut f = Feed::new();
    f.push(2.0, stats(0, 0));
    let first = f.push(2.0, stats(0, 0)).unwrap().session;
    f.tracker.on_play_start();
    assert!(f.push(2.0, stats(3, 0)).is_none());
    let w = f.push(2.0, stats(3, 0)).unwrap();
    assert_eq!(w.faults.total(), 0);
    assert_ne!(w.session, first);
    // A start that was missed shows as lower totals.
    assert!(f.push(2.0, stats(1, 0)).is_none());
    assert_eq!(f.push(2.0, stats(1, 0)).unwrap().faults.total(), 0);
}

#[test]
fn interval_ignores_pauses_and_odd_gaps() {
    let mut f = Feed::new();
    assert_eq!(f.tracker.interval_secs(), None);
    f.push(2.0, stats(0, 0));
    assert_eq!(f.tracker.interval_secs(), None);
    f.push(2.0, stats(0, 0));
    f.tracker.pause();
    let w = f.push(600.0, stats(0, 0)).unwrap();
    assert_eq!(w.window_secs, 2.0, "the pause is not part of the window");
    f.push(3.9, stats(0, 0));
    f.push(0.1, stats(0, 0));
    f.push(2.0, stats(0, 0));
    assert_eq!(f.tracker.interval_secs(), Some(2.0));
    f.tracker.on_online();
    assert_eq!(f.tracker.interval_secs(), None);
}

#[test]
fn input_bitrate_from_the_raw_counts() {
    let mut f = Feed::new();
    let mut at = |bytes, frames| {
        f.tracker.on_input_count(InputCount {
            bytes,
            frames,
            rate: 48000,
        });
        f.push(2.0, stats(0, 0)).and_then(|w| w.input_kbit_s)
    };
    at(64_000, 96_000);
    assert_eq!(at(192_000, 192_000), Some(512.0));
    assert_eq!(at(192_000, 192_000), None, "nothing arrived");
    assert_eq!(at(64_000, 96_000), Some(256.0), "counted from a reset");
    assert_eq!(at(0, 0), None);
}
