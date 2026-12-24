//! Figures in words, each with its unit.

/// A figure and its unit.
pub type Figure = (String, &'static str);

/// With a true minus sign.
pub fn signed(value: impl ToString) -> String {
    value.to_string().replace('-', "−")
}

/// With a comma between the thousands.
pub fn grouped(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut text = String::from(if value < 0 { "−" } else { "" });
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

pub fn speed(metres: i32) -> Figure {
    match metres.unsigned_abs() {
        ..10_000 => (grouped(metres.into()), "m/s"),
        10_000..1_000_000 => (signed(metres / 1000), "km/s"),
        _ => (signed(metres / 1_000_000), "Mm/s"),
    }
}

pub fn height(metres: i32) -> Figure {
    match metres.unsigned_abs() {
        ..10_000 => (grouped(metres.into()), "m"),
        10_000..99_950 => (signed(format!("{:.1}", f64::from(metres) / 1000.0)), "km"),
        _ => (grouped((f64::from(metres) / 1000.0).round() as i64), "km"),
    }
}

/// Always says which way.
pub fn climb(metres: i32) -> Figure {
    let (figure, unit) = speed(metres.saturating_abs());
    let sign = match metres.signum() {
        1 => "+",
        0 => "",
        _ => "−",
    };
    (format!("{sign}{figure}"), unit)
}

/// What is left of a quantum trip.
pub fn distance(metres: f64) -> Figure {
    match metres {
        1e9.. => (format!("{:.1}", metres / 1e9), "Gm"),
        1e6.. => (format!("{:.0}", metres / 1e6), "Mm"),
        _ => (grouped((metres / 1e3).round() as i64), "km"),
    }
}

pub fn time(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// No space before the M: it stands for a million, and isn't a unit.
pub fn price(price: i64) -> String {
    match price {
        ..1_000_000 => grouped(price),
        1_000_000..99_995_000 => format!("{:.2}M", price as f64 / 1e6),
        _ => format!("{:.1}M", price as f64 / 1e6),
    }
}

/// How much there is, for a narrow column. From five digits on in thousands, rounded down,
/// so that it never says more than there is.
pub fn amount(scu: i64) -> String {
    match scu {
        ..10_000 => grouped(scu),
        10_000..1_000_000 => format!("{}K", scu / 1000),
        _ => format!("{}.{}M", scu / 1_000_000, scu / 100_000 % 10),
    }
}

pub fn heading(degrees: u16) -> String {
    format!("{degrees:03}°")
}

/// From tenths.
pub fn g(tenths: i32) -> String {
    signed(format!("{:.1}", f64::from(tenths) / 10.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_short_from_five_digits_on() {
        let is = [
            (7, "7"), (9_999, "9,999"), (10_000, "10K"), (12_999, "12K"), (123_456, "123K"),
            (999_999, "999K"), (1_000_000, "1.0M"), (1_499_999, "1.4M"),
        ];
        for (scu, text) in is {
            assert_eq!(amount(scu), text);
        }
    }

    #[test]
    fn figures_get_the_unit_that_suits_them() {
        let text = |(figure, unit): Figure| format!("{figure} {unit}");
        assert_eq!(text(speed(9_999)), "9,999 m/s");
        assert_eq!(text(speed(-1_234)), "−1,234 m/s");
        assert_eq!(text(speed(10_999)), "10 km/s");
        assert_eq!(text(speed(78_000_000)), "78 Mm/s");
        assert_eq!(text(height(9_999)), "9,999 m");
        assert_eq!(text(height(12_400)), "12.4 km");
        assert_eq!([99_949, 99_950].map(height).map(text), ["99.9 km", "100 km"]);
        assert_eq!(text(height(-250_900)), "−251 km");
        assert_eq!(text(height(i32::MIN)), "−2,147,484 km");
        assert_eq!([18, 0, -48].map(climb).map(text), ["+18 m/s", "0 m/s", "−48 m/s"]);
        assert_eq!(text(climb(i32::MIN)), "−2147 Mm/s");
        assert_eq!(text(distance(21.2e9)), "21.2 Gm");
        assert_eq!(text(distance(431.6e6)), "432 Mm");
        assert_eq!(text(distance(12_345.0)), "12 km");
        assert_eq!([0, 272, 2705, 3661].map(time), ["0:00", "4:32", "45:05", "1:01:01"]);
        assert_eq!([60, 170_000, 2_200_000].map(price), ["60", "170,000", "2.20M"]);
        assert_eq!([99_994_999, 99_995_000, 123_456_789].map(price), ["99.99M", "100.0M", "123.5M"]);
        assert_eq!([0, 42, 359].map(heading), ["000°", "042°", "359°"]);
        assert_eq!([12, 0, -4].map(g), ["1.2", "0.0", "−0.4"]);
    }
}
