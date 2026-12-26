//! The second design: the F-16 of today, in colour. It shows the pages of
//! [`crate::f16`], with every button where it is there.
//!
//! - [`draw()`]: the picture of one screen: the page, a hold over it, and the alerts.
//! - `pages`: what is on each page, and what is the same on all of them.
//! - `legends`: what a button does and how it is set, at the button.
//! - `alerts`: what has to be seen on every page.
//! - `instruments`, `lists` and `answer`: the parts that pages are made of.
//! - `look`, `pen` and `figures`: colours, sizes and places, how to draw with them, and
//!   how figures are written.

use crate::trade::Panel;

mod alerts;
mod answer;
mod draw;
mod figures;
mod instruments;
mod legends;
mod lists;
mod look;
mod pages;
mod pen;

pub use draw::draw;
#[cfg(feature = "lua")]
pub use draw::run;
#[cfg(all(test, feature = "lua"))]
pub use draw::built_in;
#[cfg(test)]
pub(crate) use draw::tests::kept;

/// How bright an MFD is, set with DAY and NIGHT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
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
pub fn lines(panel: Panel) -> usize {
    match panel {
        // In each of its two lists.
        Panel::OneOre => 5,
        // The answer has the room above them.
        _ => 10,
    }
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
