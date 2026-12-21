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
mod tests;
