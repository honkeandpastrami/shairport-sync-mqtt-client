use super::*;
use crate::model::fixtures::PLAYER_STATISTICS;

fn stats(underruns: u64, resyncs: u64) -> PlayerStatistics {
    PlayerStatistics {
        underruns,
        resyncs,
        ..PlayerStatistics::parse(PLAYER_STATISTICS.as_bytes()).unwrap()
    }
}

const SECS: f64 = 2.0;

fn missing(t: &mut SummaryTracker, missing: u64) {
    t.on_receiver(ReceiverStatistics { missing });
}

#[test]
fn figures_are_taken_as_they_are() {
    let mut f = SummaryTracker::default();
    assert!(f.push(stats(0, 0), SECS).is_none(), "baseline");
    let w = f.push(stats(0, 0), SECS).unwrap();
    assert_eq!(w.window_secs, 2.0);
    assert_eq!(w.sync_error_ms, Some(-0.41));
    assert_eq!(w.corrections_ppm, Some(22.7));
    assert_eq!(w.min_dac_queue_ms, Some(195.7));
    assert_eq!(w.min_buffer_ms, Some(1548.5));
    assert_eq!(w.faults.total(), 0);
}

#[test]
fn faults_are_increases_of_the_totals() {
    let mut f = SummaryTracker::default();
    missing(&mut f, 5);
    f.push(stats(1, 1), SECS);
    missing(&mut f, 7);
    let w = f.push(stats(1, 2), SECS).unwrap();
    assert_eq!(w.faults.missing_packets, Some(2));
    assert_eq!(w.faults.resyncs, Some(1));
    assert_eq!(w.faults.underruns, Some(0));
    assert_eq!(w.faults.kinds(), ["Missing packets", "Resyncs"]);
}

#[test]
fn a_play_session_starts_a_new_baseline() {
    let mut f = SummaryTracker::default();
    f.push(stats(0, 0), SECS);
    let first = f.push(stats(0, 0), SECS).unwrap().session;
    f.on_play_start();
    assert!(f.push(stats(3, 0), SECS).is_none());
    let w = f.push(stats(3, 0), SECS).unwrap();
    assert_eq!(w.faults.total(), 0);
    assert_ne!(w.session, first);
    // A start that was missed shows as lower totals.
    assert!(f.push(stats(1, 0), SECS).is_none());
    assert_eq!(f.push(stats(1, 0), SECS).unwrap().faults.total(), 0);
}

#[test]
fn input_bitrate_from_the_raw_counts() {
    let mut f = SummaryTracker::default();
    let mut at = |bytes, frames| {
        f.on_input_count(InputCount {
            bytes,
            frames,
            rate: 48000,
        });
        f.push(stats(0, 0), SECS).and_then(|w| w.input_kbit_s)
    };
    at(64_000, 96_000);
    assert_eq!(at(192_000, 192_000), Some(512.0));
    assert_eq!(at(192_000, 192_000), None, "nothing arrived");
    assert_eq!(at(64_000, 96_000), Some(256.0), "counted from a reset");
    assert_eq!(at(0, 0), None);
}
