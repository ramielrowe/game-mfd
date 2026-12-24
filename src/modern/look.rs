//! Colours, sizes and places. Everything else takes them from here.

use crate::canvas::Rgb;

use super::Light;

/// What a colour is for. Each has the same job at all three light levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// The ground, and letters on a filled box.
    Black,
    /// What the ship reports.
    Data,
    /// What the buttons do.
    Key,
    /// The block of a switch that is on.
    Lit,
    /// Names of figures and other words that only help.
    Dim,
    /// Lines, frames and cells that aren't filled.
    Rule,
    /// The ground of the selected line of a list. Dark enough for `Caution` to be read on it.
    Chosen,
    /// Ready: a press goes, or a gun fires.
    Go,
    Caution,
    Warning,
}

impl Ink {
    pub const fn at(self, light: Light) -> Rgb {
        let [standard, day, night] = match self {
            Ink::Black => [0x000000, 0x000000, 0x000000],
            Ink::Data => [0xF4F6F2, 0xFFFFFF, 0xB4B1A4],
            Ink::Key => [0x86C8E8, 0xAFE2FB, 0x5A8DA6],
            Ink::Lit => [0x5C9BBB, 0x7FBEDD, 0x477286],
            Ink::Dim => [0xA3ADB3, 0xCDD6DB, 0x7F878A],
            Ink::Rule => [0x59666F, 0x83929C, 0x505C64],
            Ink::Chosen => [0x1D4A61, 0x28607F, 0x153545],
            Ink::Go => [0x5BE37D, 0x7DFF9B, 0x3C9E56],
            Ink::Caution => [0xFFC42E, 0xFFD24A, 0xC98E18],
            Ink::Warning => [0xFF4A3D, 0xFF6052, 0xE0392E],
        };
        Rgb::hex(match light {
            Light::Standard => standard,
            Light::Day => day,
            Light::Night => night,
        })
    }
}

/// Names of figures, and of a button with a setting below it.
pub const NAME: f64 = 22.0;
/// A button's name that stands alone, and its setting.
pub const LEGEND: f64 = 28.0;

pub const SIZE: f64 = 768.0;
/// The bezel covers what is outside.
pub const EDGE: f64 = 20.0;
/// How deep the mark of a button is.
pub const MARK: f64 = 8.0;
/// The buttons along a side.
pub const CENTRES: [f64; 5] = [141.0, 262.0, 383.0, 504.0, 625.0];
/// Where the legends of the two sides start.
pub const LEFT: f64 = 40.0;
pub const RIGHT: f64 = 728.0;
/// The middle of the outer line of the legends at the top and the bottom.
pub const TOP: f64 = 48.0;
pub const BOTTOM: f64 = 717.0;
/// Between the two lines of a legend.
pub const PITCH: f64 = 29.0;

/// The answer above a list: what it is about, the figure, and where that is. That of an
/// ore has two lines for the last: where to sell it, and where to refine it.
pub const ANSWER_NAME: f64 = 115.0;
pub const ANSWER_FIGURE: f64 = 155.0;
pub const ANSWER_PLACE: f64 = 195.0;
pub const ANSWER_SELL: f64 = 199.0;
pub const ANSWER_REFINE: f64 = 229.0;

/// The names of the columns of a list and a line of it, for goods and for ores, and the
/// line below both.
pub const GOODS_TOP: f64 = 253.0;
pub const GOODS_PITCH: f64 = 33.0;
pub const ORES_TOP: f64 = 280.0;
pub const ORES_PITCH: f64 = 30.0;
pub const LIST_FOOT: f64 = 625.0;

/// The row of the alerts, which nothing else may enter: left end, top, the height, how
/// wide each is, and the gap between two.
pub const ALERT_X: f64 = 126.0;
pub const ALERT_Y: f64 = 649.0;
pub const ALERT_H: f64 = 48.0;
pub const ALERT_W: f64 = 100.0;
pub const ALERT_GAP: f64 = 4.0;
/// The right end and the bottom of that row.
pub const ALERT_END: f64 = ALERT_X + 5.0 * ALERT_W + 4.0 * ALERT_GAP;
pub const ALERT_FOOT: f64 = ALERT_Y + ALERT_H;

#[cfg(test)]
mod tests {
    use super::*;

    /// How well one colour can be read on another, by the rule of the WCAG: from 1 to 21.
    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let light = |c: Rgb| {
            let [r, g, b] = [c.0, c.1, c.2].map(|it| {
                let it = f64::from(it) / 255.0;
                if it <= 0.04045 { it / 12.92 } else { ((it + 0.055) / 1.055).powf(2.4) }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn the_selected_line_can_be_read_at_every_level() {
        for light in [Light::Standard, Light::Day, Light::Night] {
            for ink in [Ink::Data, Ink::Caution] {
                let on = contrast(ink.at(light), Ink::Chosen.at(light));
                assert!(on >= 4.5, "{ink:?} {light:?}: {on}");
            }
            // What finds the line.
            assert!(contrast(Ink::Key.at(light), Ink::Chosen.at(light)) >= 3.0, "{light:?}");
        }
    }
}
