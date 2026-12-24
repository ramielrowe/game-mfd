//! The second design: the F-16 of today, in colour. It shows the pages of
//! [`crate::f16`], with every button where it is there.
//!
//! - [`mod@draw`]: the picture of a page.

use bevy::prelude::*;

use crate::trade::Panel;

mod draw;

pub use draw::draw;

/// How bright an MFD is, set with DAY and NIGHT.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Light {
    Night,
    #[default]
    Standard,
    Day,
}

impl Light {
    /// One brighter, up to the brightest.
    pub fn day(&mut self) {
        *self = match self {
            Light::Night => Light::Standard,
            Light::Standard | Light::Day => Light::Day,
        };
    }

    /// One darker, down to the darkest.
    pub fn night(&mut self) {
        *self = match self {
            Light::Day => Light::Standard,
            Light::Standard | Light::Night => Light::Night,
        };
    }
}

/// How many lines of a list are on the screen at once.
pub fn lines(_panel: Panel) -> usize {
    14
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_stops_at_both_ends() {
        let mut light = Light::default();
        let up = [(); 3].map(|()| {
            light.day();
            light
        });
        assert_eq!(up, [Light::Day; 3]);
        let down = [(); 3].map(|()| {
            light.night();
            light
        });
        assert_eq!(down, [Light::Standard, Light::Night, Light::Night]);
    }
}
