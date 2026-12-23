//! The status text in the centre of a page, as a list of lines.
//!
//! Pages build these from the live [`ShipState`](crate::ship::ShipState);
//! `render` draws them. Nothing here is interactive.

use crate::ship::Warning;

/// Widest line the centre of a page has room for, in characters.
pub const MAX_CHARS: usize = 28;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Centred text. `inverse` is black on a filled background: selected.
    Text { text: String, inverse: bool },
    /// A name at the left and its value at the right, with a unit that stands
    /// out, if any.
    Pair { name: String, value: String, unit: &'static str, inverse_name: bool },
    /// Warning lights, three to a row.
    Warnings(Vec<(&'static str, Warning)>),
    /// A warning light in the middle, with a word or two on either side of it.
    Flanked { left: String, light: Option<(&'static str, Warning)>, right: String },
    /// Round gauges next to each other.
    Gauges(Vec<Gauge>),
    /// A compass that turns so that the heading, in degrees, is at the top.
    /// A name and a value go in each corner: the upper two, then the lower two.
    Compass { heading: u16, corners: [Option<(&'static str, String)>; 4] },
    /// Half a line of space.
    Gap,
    /// All the space that is left. At the end, it keeps the other lines at the
    /// top instead of in the middle, so that they don't move when one is added.
    Fill,
}

/// A dial with a needle, its figure in the open quarter and its name below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gauge {
    pub name: &'static str,
    pub percent: u8,
    pub level: Level,
    /// Where on the scale another level starts, for a mark in its colour.
    pub limits: &'static [(u8, Level)],
    /// Whether the name says LOW below a limit. Three gauges in a row have no
    /// room for that in each name.
    pub says_low: bool,
}

/// Whether what a gauge measures is running out, or not there yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Fine,
    /// In the colour of a minor warning.
    Low,
    /// In that of a major one, with a filled name.
    Critical,
}

// The highest percentage that is each level, the worst first. The game's API has
// no limits of its own; these are the user's choice.
const FUEL_LIMITS: [(u8, Level); 2] = [(15, Level::Critical), (30, Level::Low)];
const HULL_LIMITS: [(u8, Level); 2] = [(25, Level::Critical), (50, Level::Low)];
/// Shields drop and recharge all through a fight, so only one that is gone is
/// critical.
const SHIELD_LIMITS: [(u8, Level); 2] = [(0, Level::Critical), (25, Level::Low)];
/// Health and oxygen, which can go in seconds. CIG's Stream Deck plugin has the
/// same two limits.
const VITAL_LIMITS: [(u8, Level); 2] = [(25, Level::Critical), (50, Level::Low)];
/// Food and water, which go so slowly that there's no hurry before this.
const SUPPLY_LIMITS: [(u8, Level); 2] = [(10, Level::Critical), (25, Level::Low)];

impl Gauge {
    pub fn new(name: &'static str, percent: u8) -> Self {
        Self { name, percent, level: Level::Fine, limits: &[], says_low: true }
    }

    pub fn fuel(name: &'static str, percent: u8) -> Self {
        Self::limited(name, percent, &FUEL_LIMITS)
    }

    pub fn hull(percent: u8) -> Self {
        Self::limited("HULL", percent, &HULL_LIMITS)
    }

    pub fn shield(name: &'static str, percent: u8) -> Self {
        Self { says_low: false, ..Self::limited(name, percent, &SHIELD_LIMITS) }
    }

    pub fn vital(name: &'static str, percent: u8) -> Self {
        Self::limited(name, percent, &VITAL_LIMITS)
    }

    pub fn supply(name: &'static str, percent: u8) -> Self {
        Self::limited(name, percent, &SUPPLY_LIMITS)
    }

    /// One that fills up while something gets ready, and isn't fine until it's full.
    pub fn filling(name: &'static str, percent: u8) -> Self {
        let level = if percent < 100 { Level::Low } else { Level::Fine };
        Self { level, says_low: false, ..Self::new(name, percent) }
    }

    fn limited(name: &'static str, percent: u8, limits: &'static [(u8, Level)]) -> Self {
        let level = limits.iter().find(|(limit, _)| percent <= *limit);
        let level = level.map_or(Level::Fine, |(_, level)| *level);
        Self { level, limits, ..Self::new(name, percent) }
    }
}

impl Line {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: cut(text.into(), MAX_CHARS), inverse: false }
    }

    pub fn inverse(text: impl Into<String>) -> Self {
        Self::Text { text: cut(text.into(), MAX_CHARS), inverse: true }
    }

    pub fn pair(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self::entry(name, value, false)
    }

    pub fn pair_with_unit(name: impl Into<String>, value: String, unit: &'static str) -> Self {
        let value_chars = value.chars().count() + unit.chars().count();
        let name = cut(name.into(), MAX_CHARS.saturating_sub(value_chars + 1));
        Self::Pair { name, value, unit, inverse_name: false }
    }

    /// A [`pair`](Self::pair) whose value is cut to fit, for words of any length.
    pub fn pair_of_words(name: &str, value: &str) -> Self {
        Self::pair(name, cut(value.to_string(), MAX_CHARS.saturating_sub(name.chars().count() + 1)))
    }

    /// Centred text over as many as `max` lines, broken between words, or within
    /// one that is longer than a line. What is left over is cut.
    pub fn wrapped(text: &str, max: usize) -> Vec<Self> {
        let mut lines: Vec<String> = Vec::new();
        let words = text.split_whitespace().flat_map(|word| {
            let letters: Vec<char> = word.chars().collect();
            letters.chunks(MAX_CHARS).map(|part| part.iter().collect::<String>()).collect::<Vec<_>>()
        });
        for word in words {
            let room = lines.last().is_some_and(|line| {
                lines.len() == max || line.chars().count() + 1 + word.chars().count() <= MAX_CHARS
            });
            match lines.last_mut().filter(|_| room) {
                Some(line) => *line += &format!(" {word}"),
                None => lines.push(word),
            }
        }
        lines.into_iter().map(Self::text).collect()
    }

    /// A [`pair`](Self::pair) in a list, its name highlighted if `selected`. A
    /// name too long for the line is cut; the value never is.
    pub fn entry(name: impl Into<String>, value: impl Into<String>, selected: bool) -> Self {
        let value = value.into();
        let room = MAX_CHARS.saturating_sub(value.chars().count() + 1);
        let name = cut(name.into(), room);
        Self::Pair { name, value, unit: "", inverse_name: selected }
    }
}

fn cut(text: String, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => text[..end].trim_end().to_string(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_are_cut_but_values_are_not() {
        let Line::Pair { name, value, .. } =
            Line::pair("CF-227 Badger Laser Repeater of Doom", "RDY")
        else {
            unreachable!()
        };
        assert_eq!(value, "RDY");
        assert_eq!(name, "CF-227 Badger Laser Repe");
        assert_eq!(cut("Ördög".into(), 2), "Ör");
        let law = Line::pair_of_words("LAW", "THE UNITED EMPIRE OF EARTH AND FRIENDS");
        assert_eq!(law, Line::pair("LAW", "THE UNITED EMPIRE OF EAR"));
    }

    #[test]
    fn fuel_is_low_from_30_and_critical_from_15() {
        let level = |percent| Gauge::fuel("H2", percent).level;
        assert_eq!([100, 31].map(level), [Level::Fine; 2]);
        assert_eq!([30, 16].map(level), [Level::Low; 2]);
        assert_eq!([15, 0].map(level), [Level::Critical; 2]);
    }

    #[test]
    fn the_hull_is_low_from_50_and_critical_from_25() {
        let level = |percent| Gauge::hull(percent).level;
        assert_eq!([100, 51].map(level), [Level::Fine; 2]);
        assert_eq!([50, 26].map(level), [Level::Low; 2]);
        assert_eq!([25, 0].map(level), [Level::Critical; 2]);
    }

    #[test]
    fn food_and_water_warn_later_than_health_and_oxygen() {
        let vital = |percent| Gauge::vital("O2", percent).level;
        assert_eq!([51, 50, 26, 25].map(vital), [
            Level::Fine,
            Level::Low,
            Level::Low,
            Level::Critical,
        ]);
        let supply = |percent| Gauge::supply("FOOD", percent).level;
        assert_eq!([26, 25, 11, 10].map(supply), [
            Level::Fine,
            Level::Low,
            Level::Low,
            Level::Critical,
        ]);
    }

    #[test]
    fn a_filling_gauge_is_fine_only_when_it_is_full() {
        let level = |percent| Gauge::filling("SPOOL", percent).level;
        assert_eq!([0, 99].map(level), [Level::Low; 2]);
        assert_eq!(level(100), Level::Fine);
    }

    #[test]
    fn a_shield_is_low_from_25_and_critical_when_it_is_gone() {
        let level = |percent| Gauge::shield("FRONT", percent).level;
        assert_eq!([100, 26].map(level), [Level::Fine; 2]);
        assert_eq!([25, 1].map(level), [Level::Low; 2]);
        assert_eq!(level(0), Level::Critical);
    }

    #[test]
    fn long_text_breaks_between_words() {
        let wrap = |text, max| Line::wrapped(text, max);
        assert_eq!(wrap("", 2), []);
        assert_eq!(wrap("COMBAT GAUNTLET", 2), [Line::text("COMBAT GAUNTLET")]);
        let long = "ö".repeat(MAX_CHARS + 3);
        assert_eq!(wrap(&long, 2), [Line::text("ö".repeat(MAX_CHARS)), Line::text("ööö")]);
        assert_eq!(
            wrap("COMBAT GAUNTLET - SCENARIO #3 WITH EVEN MORE WORDS THAN FIT", 2),
            // 28 characters a line, and the rest cut.
            [Line::text("COMBAT GAUNTLET - SCENARIO"), Line::text("#3 WITH EVEN MORE WORDS THAN")]
        );
    }
}
