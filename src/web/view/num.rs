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

/// Bytes as KB below 1 MB, else MB (decimal units): `(value, unit)`.
pub fn bytes(n: u64) -> (String, &'static str) {
    if n < 1_000_000 {
        (fixed(n as f64 / 1000.0, 0), "KB")
    } else {
        (fixed(n as f64 / 1_000_000.0, 1), "MB")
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
    fn byte_units() {
        assert_eq!(bytes(412_000), ("412".into(), "KB"));
        assert_eq!(bytes(1_600_000), ("1.6".into(), "MB"));
    }
}
