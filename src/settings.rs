use bevy::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorClass {
    Primary,
    Secondary,
    Highlight,
    Negative,
}

#[derive(Debug, Clone)]
pub struct ColorPalette {
    pub name: &'static str,
    pub primary: Color,
    pub secondary: Color,
    pub highlight: Color,
    pub negative: Color,
}

impl ColorPalette {
    pub fn color_for(&self, class: ColorClass) -> Color {
        match class {
            ColorClass::Primary => self.primary,
            ColorClass::Secondary => self.secondary,
            ColorClass::Highlight => self.highlight,
            ColorClass::Negative => self.negative,
        }
    }
}

const WHITE: Color = Color::srgb(1.0, 1.0, 1.0);
const YELLOW: Color = Color::srgb(0.980, 0.980, 0.200);
const ORANGE: Color = Color::srgb(1.0, 0.678, 0.0);
const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const BLUE: Color = Color::srgb(0.196, 0.588, 0.961);
const GREEN: Color = Color::srgb(0.0, 1.0, 0.0);

pub const PALETTES: &[ColorPalette] = &[
    ColorPalette { name: "white",  primary: WHITE,  secondary: GREEN,  highlight: YELLOW, negative: RED },
    ColorPalette { name: "yellow", primary: YELLOW, secondary: ORANGE, highlight: RED,    negative: BLUE },
    ColorPalette { name: "orange", primary: ORANGE, secondary: YELLOW, highlight: RED,    negative: BLUE },
    ColorPalette { name: "red",    primary: RED,    secondary: ORANGE, highlight: YELLOW, negative: BLUE },
    ColorPalette { name: "blue",   primary: BLUE,   secondary: GREEN,  highlight: RED,    negative: YELLOW },
    ColorPalette { name: "green",  primary: GREEN,  secondary: BLUE,   highlight: RED,    negative: YELLOW },
];

/// Per-MFD settings (one instance lives on each MFD window entity).
///
/// The display font is global, not per-window — it lives in the `MfdFont`
/// resource (`render.rs`) as a loaded `Handle<Font>`, not here.
#[derive(Component, Debug, Clone, Default)]
pub struct MfdSettings {
    pub palette_idx: usize,
}

impl MfdSettings {
    pub fn palette(&self) -> &'static ColorPalette {
        &PALETTES[self.palette_idx]
    }

    pub fn color(&self, class: ColorClass) -> Color {
        self.palette().color_for(class)
    }

    pub fn next_palette(&mut self) {
        self.palette_idx = (self.palette_idx + 1) % PALETTES.len();
    }

    pub fn previous_palette(&mut self) {
        self.palette_idx = (self.palette_idx + PALETTES.len() - 1) % PALETTES.len();
    }
}
