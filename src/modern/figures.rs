//! How figures are written.

/// With commas.
pub fn thousands(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut text = String::from(if value < 0 { "-" } else { "" });
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// An amount in at most four characters. It is made shorter, never cut: without its
/// last digit it is another amount.
pub fn short(value: i64) -> String {
    match value {
        ..1_000 => value.to_string(),
        1_000..9_950 => {
            let tenths = (value + 50) / 100;
            format!("{}.{}K", tenths / 10, tenths % 10)
        }
        9_950..999_500 => format!("{}K", (value + 500) / 1_000),
        999_500..999_500_000 => format!("{}M", (value + 500_000) / 1_000_000),
        _ => format!("{}B", (value / 1_000_000 + 500) / 1_000),
    }
}

/// A price, in full up to 99,999,999.
pub fn money(value: i64) -> String {
    if value.unsigned_abs() < 100_000_000 {
        thousands(value)
    } else {
        format!("{}M", thousands((value as f64 / 1e6).round() as i64))
    }
}

/// A speed with its unit. Quantum travel is measured in thousands of kilometres a
/// second.
pub fn speed(metres: i32) -> (String, &'static str) {
    match metres.unsigned_abs() {
        ..10_000 => (thousands(metres.into()), "M/S"),
        10_000..1_000_000 => (thousands((metres / 1_000).into()), "KM/S"),
        _ => ((metres / 1_000_000).to_string(), "MM/S"),
    }
}

/// A height with its unit.
pub fn height(metres: i32) -> (String, &'static str) {
    match metres.unsigned_abs() {
        ..10_000 => (thousands(metres.into()), "M"),
        10_000..100_000 => (format!("{:.1}", f64::from(metres) / 1e3), "KM"),
        _ => (thousands((metres / 1_000).into()), "KM"),
    }
}

/// A distance through space.
pub fn distance(metres: f64) -> String {
    if metres >= 1e9 {
        format!("{:.1} GM", metres / 1e9)
    } else if metres >= 1e6 {
        format!("{:.0} MM", metres / 1e6)
    } else {
        format!("{:.0} KM", metres / 1e3)
    }
}

/// Minutes and seconds, or hours, minutes and seconds.
pub fn clock(seconds: u32) -> String {
    let (minutes, seconds) = (seconds / 60, seconds % 60);
    match minutes / 60 {
        0 => format!("{minutes}:{seconds:02}"),
        hours => format!("{hours}:{:02}:{seconds:02}", minutes % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_are_short_and_whole() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(-1_234_567), "-1,234,567");
        assert_eq!(thousands(999), "999");
        let amounts = [0, 999, 1_000, 1_250, 9_949, 9_950, 999_499, 999_500, 2_000_000_000];
        let texts = ["0", "999", "1.0K", "1.3K", "9.9K", "10K", "999K", "1M", "2B"];
        assert_eq!(amounts.map(short), texts);
        assert_eq!(money(99_999_999), "99,999,999");
        assert_eq!(money(1_234_567_890), "1,235M");
        assert_eq!(money(-2_500), "-2,500");
    }

    #[test]
    fn far_and_fast_get_a_larger_unit() {
        assert_eq!(speed(-9_999), ("-9,999".into(), "M/S"));
        assert_eq!(speed(10_000), ("10".into(), "KM/S"));
        assert_eq!(speed(283_000_000), ("283".into(), "MM/S"));
        assert_eq!(speed(i32::MIN), ("-2147".into(), "MM/S"));
        assert_eq!(height(9_999), ("9,999".into(), "M"));
        assert_eq!(height(12_345), ("12.3".into(), "KM"));
        assert_eq!(height(-250_000), ("-250".into(), "KM"));
        assert_eq!(distance(25.3e9), "25.3 GM");
        assert_eq!(distance(4_000.0), "4 KM");
        assert_eq!([59, 60, 2_705, 3_600].map(clock), ["0:59", "1:00", "45:05", "1:00:00"]);
    }
}
