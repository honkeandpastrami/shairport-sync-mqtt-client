use super::*;
use Observation::*;

fn secs(t0: Instant, s: u64) -> Instant {
    t0 + Duration::from_secs(s)
}

/// Tracker that has seen instance "a" online.
fn running(t0: Instant) -> RestartTracker {
    let mut r = RestartTracker::default();
    assert_eq!(r.on_status(Status::Online, t0), None);
    assert_eq!(r.on_instance("a", t0), None);
    r
}

#[test]
fn clean_stop_and_restart() {
    let t0 = Instant::now();
    let mut r = running(t0);
    assert_eq!(r.on_status(Status::Offline, secs(t0, 1)), Some(Stopped));
    assert_eq!(r.on_status(Status::Online, secs(t0, 2)), None);
    assert_eq!(r.on_instance("b", secs(t0, 2)), Some(Restarted));
}

#[test]
fn crash_with_lost_seen() {
    let t0 = Instant::now();
    let mut r = running(t0);
    assert_eq!(r.on_status(Status::Lost, secs(t0, 1)), Some(ConnectionLost));
    assert_eq!(r.on_status(Status::Online, secs(t0, 5)), None);
    assert_eq!(r.on_instance("b", secs(t0, 5)), Some(Crashed));
}

#[test]
fn fast_restart_that_overwrote_lost_is_a_crash() {
    let t0 = Instant::now();
    let mut r = running(t0);
    // The receiver only sees the new instance; status stayed `online`.
    assert_eq!(r.on_status(Status::Online, secs(t0, 1)), None);
    assert_eq!(r.on_instance("b", secs(t0, 1)), Some(Crashed));
}

#[test]
fn lost_then_online_same_instance() {
    let t0 = Instant::now();
    let mut r = running(t0);
    assert_eq!(
        r.on_status(Status::Lost, secs(t0, 10)),
        Some(ConnectionLost)
    );
    assert_eq!(r.on_status(Status::Online, secs(t0, 41)), None);
    assert_eq!(
        r.on_instance("a", secs(t0, 41)),
        Some(BackOnline {
            outage: Duration::from_secs(31)
        })
    );
    // Repeated instance messages report nothing more.
    assert_eq!(r.on_instance("a", secs(t0, 50)), None);
}

#[test]
fn clean_stop_after_lost_counts_as_clean() {
    let t0 = Instant::now();
    let mut r = running(t0);
    r.on_status(Status::Lost, secs(t0, 1));
    r.on_status(Status::Offline, secs(t0, 2));
    r.on_status(Status::Online, secs(t0, 3));
    assert_eq!(r.on_instance("b", secs(t0, 3)), Some(Restarted));
}

#[test]
fn first_observations_report_nothing() {
    let t0 = Instant::now();
    let mut r = RestartTracker::default();
    assert_eq!(r.on_status(Status::Lost, t0), None);
    assert_eq!(r.on_instance("a", t0), None);
    // The next online with the same instance is a reconnection.
    r.on_status(Status::Online, secs(t0, 3));
    assert_eq!(
        r.on_instance("a", secs(t0, 3)),
        Some(BackOnline {
            outage: Duration::from_secs(3)
        })
    );
}

#[test]
fn repeated_status_reports_once() {
    let t0 = Instant::now();
    let mut r = running(t0);
    assert_eq!(r.on_status(Status::Lost, t0), Some(ConnectionLost));
    assert_eq!(r.on_status(Status::Lost, t0), None);
}
