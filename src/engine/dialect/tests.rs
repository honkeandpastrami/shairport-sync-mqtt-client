use super::*;
use Dialect::*;

const GRACE: Duration = INSTANCE_GRACE;

fn new() -> (DialectTracker, Instant) {
    let mut d = DialectTracker::default();
    d.connected();
    (d, Instant::now())
}

/// Settled on `Counters` with instance "a", confirmed on this connection.
fn counters() -> (DialectTracker, Instant) {
    let (mut d, t) = new();
    d.online(false, t);
    d.instance("a");
    (d, t)
}

fn summary() -> (DialectTracker, Instant) {
    let (mut d, t) = new();
    d.retained_instance("a", false);
    d.summary();
    (d, t)
}

#[test]
fn instance_follows_online() {
    let (mut d, t) = counters();
    assert_eq!(d.tick(t + GRACE), None);
    assert_eq!(d.current(), Some(Counters));
}

#[test]
fn no_instance_after_online() {
    let (mut d, t) = counters();
    d.online(false, t);
    assert_eq!(d.tick(t + GRACE / 2), None);
    let change = d.tick(t + GRACE).unwrap();
    assert_eq!(
        change,
        Some(Change {
            to: Summary,
            replaced: true
        })
    );
    assert_eq!(d.tick(t + GRACE * 2), None, "decided once");
}

#[test]
fn a_guess_from_retained_topics_in_any_order() {
    let (mut d, t) = new();
    d.retained_instance("a", false);
    d.online(true, t);
    assert_eq!(d.tick(t + GRACE), None);
    assert_eq!(d.current(), Some(Counters));

    let (mut d, t) = new();
    d.online(true, t);
    d.retained_instance("a", false);
    assert_eq!(d.tick(t + GRACE), None);
    assert_eq!(d.current(), Some(Counters));

    let (mut d, _) = new();
    d.retained_summary();
    assert_eq!(d.current(), Some(Summary));
}

#[test]
fn both_kinds_retained_is_undecided_until_something_live() {
    for order in [true, false] {
        for live_is_summary in [true, false] {
            let (mut d, t) = new();
            d.online(true, t);
            if order {
                d.retained_summary();
            }
            d.retained_instance("a", false);
            if !order {
                d.retained_summary();
            }
            assert_eq!(d.tick(t + GRACE), None);
            assert_eq!(d.current(), None);
            let change = if live_is_summary {
                d.summary().0
            } else {
                d.counters()
            };
            assert!(!change.unwrap().replaced, "a first answer, not a swap");
        }
    }
}

#[test]
fn leftovers_do_not_change_a_settled_answer() {
    let (mut d, t) = summary();
    d.connected();
    d.online(true, t);
    assert_eq!(d.retained_instance("a", false), None);
    d.tick(t + GRACE);
    assert_eq!(d.current(), Some(Summary));

    let (mut d, _) = counters();
    d.connected();
    d.retained_summary();
    assert_eq!(d.current(), Some(Counters));
}

#[test]
fn a_new_retained_instance_replaces_summary() {
    let (mut d, _) = summary();
    d.connected();
    let change = d.retained_instance("b", false).unwrap().unwrap();
    assert_eq!((change.to, change.replaced), (Counters, true));
}

/// Swapped while this service was away: the retained instance is the one that
/// said `offline`.
#[test]
fn an_instance_that_stopped_does_not_come_back() {
    let (mut d, t) = counters();
    d.connected();
    assert_eq!(d.retained_instance("a", true), None);
    d.online(true, t);
    assert!(d.tick(t + GRACE).is_some());
    assert_eq!(d.current(), Some(Summary));
}

#[test]
fn offline_before_the_wait_is_over() {
    let (mut d, t) = counters();
    assert_eq!(d.offline(), None);
    d.online(false, t);
    assert_eq!(d.offline().unwrap().unwrap().to, Summary);
}
