use super::*;

#[test]
fn fixed_formatting() {
    assert_eq!(fixed(48000.123, 1), "48,000.1");
    assert_eq!(fixed(1_234_567.0, 0), "1,234,567");
    assert_eq!(fixed(-148.2, 0), "\u{2212}148");
    assert_eq!(fixed(0.4, 1), "0.4");
    assert_eq!(fixed(-0.04, 1), "0.0", "no negative zero");
    assert_eq!(fixed(999.96, 1), "1,000.0");
}

#[test]
fn ranges() {
    assert_eq!(range(190.0, 230.4, 1.0, 0), "190\u{2013}230");
    assert_eq!(range(219.6, 220.4, 1.0, 0), "220");
}
