//! Number formatting for display: thousands separators and a true minus sign.

/// `value` with `decimals` decimals, e.g. 48000.1 → "48,000.1", -148 → "−148".
pub fn fixed(value: f64, decimals: usize) -> String {
    let s = format!("{:.*}", decimals, value.abs());
    let (int, frac) = s
        .split_once('.')
        .map_or((s.as_str(), None), |(i, f)| (i, Some(f)));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let is_zero = s.chars().all(|c| c == '0' || c == '.');
    let sign = if value < 0.0 && !is_zero {
        "\u{2212}"
    } else {
        ""
    };
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

/// `lo` and `hi` divided by `scale`, e.g. "190\u{2013}230", or one number
/// when they round to the same.
pub fn range(lo: f64, hi: f64, scale: f64, decimals: usize) -> String {
    let (lo, hi) = (fixed(lo / scale, decimals), fixed(hi / scale, decimals));
    if lo == hi {
        lo
    } else {
        format!("{lo}\u{2013}{hi}")
    }
}

/// A byte range in the unit of its upper end: KB below 1 MB, else MB
/// (decimal units).
pub fn bytes(lo: f64, hi: f64) -> (String, &'static str) {
    if hi < 1e6 {
        (range(lo, hi, 1e3, 0), "KB")
    } else {
        (range(lo, hi, 1e6, 1), "MB")
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn byte_units() {
        assert_eq!(
            bytes(400_000.0, 1_600_000.0),
            ("0.4\u{2013}1.6".into(), "MB")
        );
        assert_eq!(bytes(300_000.0, 600_000.0), ("300\u{2013}600".into(), "KB"));
    }
}
