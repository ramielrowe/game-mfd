use bevy::prelude::Component;

use crate::canvas::Rgb;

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
const RED: Rgb = Rgb(255, 0, 0);
const BLUE: Rgb = Rgb(50, 150, 245);
const GREEN: Rgb = Rgb(0, 255, 0);

pub const PALETTES: &[ColorPalette] = &[
    ColorPalette { name: "white",  primary: WHITE,  secondary: GREEN,  highlight: YELLOW, negative: RED },
    ColorPalette { name: "yellow", primary: YELLOW, secondary: ORANGE, highlight: RED,    negative: BLUE },
    ColorPalette { name: "orange", primary: ORANGE, secondary: YELLOW, highlight: RED,    negative: BLUE },
    ColorPalette { name: "red",    primary: RED,    secondary: ORANGE, highlight: YELLOW, negative: BLUE },
    ColorPalette { name: "blue",   primary: BLUE,   secondary: GREEN,  highlight: RED,    negative: YELLOW },
    ColorPalette { name: "green",  primary: GREEN,  secondary: BLUE,   highlight: RED,    negative: YELLOW },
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
