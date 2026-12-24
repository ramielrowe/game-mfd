use bevy::prelude::Component;

use crate::canvas::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorClass {
    Primary,
    /// Sets a unit apart from its number, and says nothing about either.
    Secondary,
    /// A small problem, and the outline of a button that is down.
    Highlight,
    /// A serious problem.
    Negative,
}

#[derive(Debug, Clone)]
pub struct ColorPalette {
    pub name: &'static str,
    pub primary: Rgb,
    pub secondary: Rgb,
    pub highlight: Rgb,
    pub negative: Rgb,
}

impl ColorPalette {
    pub fn color_for(&self, class: ColorClass) -> Rgb {
        match class {
            ColorClass::Primary => self.primary,
            ColorClass::Secondary => self.secondary,
            ColorClass::Highlight => self.highlight,
            ColorClass::Negative => self.negative,
        }
    }
}

const WHITE: Rgb = Rgb(255, 255, 255);
const YELLOW: Rgb = Rgb(250, 250, 51);
const ORANGE: Rgb = Rgb(255, 173, 0);
/// Far enough from both yellow and red to be told apart on a thin needle.
const DEEP_ORANGE: Rgb = Rgb(255, 130, 0);
const RED: Rgb = Rgb(255, 0, 0);
const BLUE: Rgb = Rgb(50, 150, 245);
const GREEN: Rgb = Rgb(0, 255, 0);

/// Yellow is a small problem and red a serious one, unless that is the main colour. Then
/// it is orange. Blue and green would say that all is well.
pub const PALETTES: &[ColorPalette] = &[
    ColorPalette { name: "white",  primary: WHITE,  secondary: GREEN, highlight: YELLOW,      negative: RED },
    ColorPalette { name: "yellow", primary: YELLOW, secondary: WHITE, highlight: DEEP_ORANGE, negative: RED },
    ColorPalette { name: "orange", primary: ORANGE, secondary: WHITE, highlight: YELLOW,      negative: RED },
    ColorPalette { name: "red",    primary: RED,    secondary: WHITE, highlight: YELLOW,      negative: DEEP_ORANGE },
    ColorPalette { name: "blue",   primary: BLUE,   secondary: GREEN, highlight: YELLOW,      negative: RED },
    ColorPalette { name: "green",  primary: GREEN,  secondary: BLUE,  highlight: YELLOW,      negative: RED },
];

/// Per-MFD settings (one instance lives on each MFD window entity).
#[derive(Component, Debug, Clone, Default)]
pub struct MfdSettings {
    pub palette_idx: usize,
}

impl MfdSettings {
    pub fn palette(&self) -> &'static ColorPalette {
        &PALETTES[self.palette_idx]
    }

    pub fn color(&self, class: ColorClass) -> Rgb {
        self.palette().color_for(class)
    }

    pub fn next_palette(&mut self) {
        self.palette_idx = (self.palette_idx + 1) % PALETTES.len();
    }

    pub fn previous_palette(&mut self) {
        self.palette_idx = (self.palette_idx + PALETTES.len() - 1) % PALETTES.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a colour is between red at 0 and yellow at 60. White and the cold ones are
    /// nowhere on it.
    fn warmth(Rgb(r, g, b): Rgb) -> Option<f32> {
        let least = f32::from(g.min(b));
        let hue = 60.0 * (f32::from(g) - least) / (f32::from(r) - least).max(1.0);
        (r >= g && g >= b && r - b > 150).then_some(hue)
    }

    #[test]
    fn a_problem_is_never_in_a_colour_that_says_all_is_well() {
        assert_eq!([RED, YELLOW].map(warmth), [Some(0.0), Some(60.0)]);
        assert_eq!([WHITE, BLUE, GREEN].map(warmth), [None; 3]);
        for ColorPalette { name, primary, secondary, highlight, negative } in PALETTES {
            let small = warmth(*highlight).unwrap_or_else(|| panic!("{name}: small problem"));
            let serious = warmth(*negative).unwrap_or_else(|| panic!("{name}: serious problem"));
            // The worse, the redder, and both can be told from what is fine.
            assert!(small - serious > 25.0, "{name}: {small} {serious}");
            for problem in [small, serious] {
                let apart = warmth(*primary).is_none_or(|fine| (fine - problem).abs() > 18.0);
                assert!(apart, "{name}: {primary:?} {problem}");
            }
            // A unit doesn't look like a problem.
            assert_eq!(warmth(*secondary), None, "{name}");
        }
    }
}
