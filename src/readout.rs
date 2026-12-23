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
    /// A bar filled to a percentage.
    Bar(u8),
    /// Warning lights, two to a row.
    Warnings(Vec<(&'static str, Warning)>),
    /// Half a line of space.
    Gap,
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

    /// A [`pair`](Self::pair) in a list, its name highlighted if `selected`. A
    /// name too long for the line is cut; the value never is.
    pub fn entry(name: impl Into<String>, value: impl Into<String>, selected: bool) -> Self {
        let value = value.into();
        let room = MAX_CHARS.saturating_sub(value.chars().count() + 1);
        Self::Pair { name: cut(name.into(), room), value, unit: "", inverse_name: selected }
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
    }
}
