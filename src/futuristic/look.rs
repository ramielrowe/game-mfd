//! Colours, type and measures. This is the only place where any of them is written.

use crate::canvas::{Font, Rgb};

/// Light or dark, set with DAY and NIGHT.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Look {
    #[default]
    Night,
    Day,
}

/// Each colour has one job. `on_x` is the colour of words on `x`.
#[derive(Debug, PartialEq)]
pub struct Colors {
    /// The empty screen.
    pub ground: Rgb,
    /// The well, empty.
    pub field: Rgb,
    /// A key, and a row of a list that isn't on.
    pub plate: Rgb,
    /// The well, filling.
    pub tide: Rgb,
    /// A key that is on, and a gun that fires.
    pub tab: Rgb,
    pub on_tab: Rgb,
    /// A bar that is off, and the empty part of a tank or a shield.
    pub dim: Rgb,
    /// What is missing from a solid, and the line of a hollow bar.
    pub mid: Rgb,
    /// Words, and solids.
    pub ink: Rgb,
    pub on_ink: Rgb,
    /// Names and units.
    pub quiet: Rgb,
    /// The quantum drive that can go or is going, and a wait.
    pub live: Rgb,
    pub on_live: Rgb,
    /// Small trouble.
    pub warn: Rgb,
    pub on_warn: Rgb,
    /// Serious trouble, and a dangerous hold.
    pub bad: Rgb,
    pub on_bad: Rgb,
    /// Its other half when it flashes, and the empty part of a serious tank.
    pub bad_dim: Rgb,
    /// The well of a dangerous hold, filling.
    pub danger: Rgb,
    /// The key of a dangerous hold before it is touched.
    pub deadly: Rgb,
    /// The end piece of a key that is held, and of a dangerous one.
    pub stop: Rgb,
    pub stop_bad: Rgb,
    /// What runs over a key that is held: over a plain one, one that is on, and a
    /// dangerous one.
    pub run: Rgb,
    pub run_lit: Rgb,
    pub run_bad: Rgb,
}

pub const NIGHT: Colors = Colors {
    ground: Rgb::hex(0x1b1e23),
    field: Rgb::hex(0x0f1114),
    plate: Rgb::hex(0x2b3038),
    tide: Rgb::hex(0x2c30a0),
    tab: Rgb::hex(0x69707c),
    on_tab: Rgb::hex(0xffffff),
    dim: Rgb::hex(0x4c525c),
    mid: Rgb::hex(0x8b929d),
    ink: Rgb::hex(0xf2f4f6),
    on_ink: Rgb::hex(0x141619),
    quiet: Rgb::hex(0xb1b7c0),
    live: Rgb::hex(0x5458ff),
    on_live: Rgb::hex(0xffffff),
    warn: Rgb::hex(0xffb020),
    on_warn: Rgb::hex(0x1c1402),
    bad: Rgb::hex(0xe0302a),
    on_bad: Rgb::hex(0xffffff),
    bad_dim: Rgb::hex(0x6d1a18),
    danger: Rgb::hex(0x8c2022),
    deadly: Rgb::hex(0x4a1c1d),
    stop: Rgb::hex(0xb1b7c0),
    stop_bad: Rgb::hex(0xa02d2a),
    run: Rgb::hex(0x5458ff),
    run_lit: Rgb::hex(0x3036dc),
    run_bad: Rgb::hex(0xd02a25),
};

/// The same at night, but the one key on the blank screen hardly shows.
pub const DARK: Colors = Colors { tab: NIGHT.ground, on_tab: NIGHT.quiet, ..NIGHT };

pub const DAY: Colors = Colors {
    ground: Rgb::hex(0xd5d9e0),
    field: Rgb::hex(0xf8f9fb),
    plate: Rgb::hex(0xe9ecf1),
    tide: Rgb::hex(0xb4b8ff),
    tab: Rgb::hex(0x4d5461),
    on_tab: Rgb::hex(0xffffff),
    dim: Rgb::hex(0xa4abb7),
    mid: Rgb::hex(0x626975),
    ink: Rgb::hex(0x101215),
    on_ink: Rgb::hex(0xf7f8fa),
    quiet: Rgb::hex(0x434954),
    live: Rgb::hex(0x3338f0),
    on_live: Rgb::hex(0xffffff),
    warn: Rgb::hex(0xffab0f),
    on_warn: Rgb::hex(0x1c1402),
    bad: Rgb::hex(0xcc1f1a),
    on_bad: Rgb::hex(0xffffff),
    bad_dim: Rgb::hex(0x8f2320),
    danger: Rgb::hex(0xec9f9b),
    deadly: Rgb::hex(0xf2cfcc),
    stop: Rgb::hex(0x101215),
    stop_bad: Rgb::hex(0xb5524d),
    run: Rgb::hex(0xa3a8ff),
    run_lit: Rgb::hex(0x575bff),
    run_bad: Rgb::hex(0xe88883),
};

impl Look {
    pub fn colors(self) -> &'static Colors {
        match self {
            Look::Night => &NIGHT,
            Look::Day => &DAY,
        }
    }
}

/// A size and a weight. The larger, the lighter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Type {
    pub size: f64,
    pub font: Font,
}

const fn of(size: f64, font: Font) -> Type {
    Type { size, font }
}

/// The one figure of a page. See [`Type::hero`] for one with many signs.
pub const HERO: Type = of(104.0, Font::GeistLight);
/// A price.
pub const BIG: Type = of(64.0, Font::GeistLight);
/// The hull.
pub const HULL: Type = of(54.0, Font::GeistRegular);
/// What came of a hold.
pub const RESULT: Type = of(48.0, Font::GeistRegular);
/// What a page says when it has no figure.
pub const TITLE: Type = of(42.0, Font::GeistRegular);
/// What a hold is about to do.
pub const COMMAND: Type = of(38.0, Font::GeistRegular);
/// Any other figure.
pub const FIGURE: Type = of(34.0, Font::GeistRegular);
/// The destination, and the vJoy button under the finger.
pub const PLACE: Type = of(32.0, Font::GeistMedium);
/// A tank, a shield, and the goods you are on. Strong when a tank is low.
pub const TANK: Type = of(28.0, Font::GeistMedium);
pub const SAY: Type = of(26.0, Font::GeistMedium);
/// A setting.
pub const VALUE: Type = of(24.0, Font::GeistSemiBold);
pub const LABEL: Type = of(22.0, Font::GeistMedium);
pub const ROW: Type = of(22.0, Font::GeistMedium);
pub const ALERT: Type = of(21.0, Font::GeistSemiBold);
/// Names and units. Nothing is smaller.
pub const SMALL: Type = of(21.0, Font::GeistMedium);

impl Type {
    /// The same size, stronger.
    pub const fn strong(self) -> Self {
        of(self.size, Font::GeistSemiBold)
    }

    /// The one that lets a figure of so many signs fit into the disc.
    pub fn hero(signs: usize) -> Self {
        match signs {
            0..=3 => HERO,
            4 => of(86.0, Font::GeistLight),
            5 => of(70.0, Font::GeistLight),
            6..=7 => of(46.0, Font::GeistRegular),
            _ => of(40.0, Font::GeistRegular),
        }
    }

    /// The height of a line.
    pub fn line(self) -> f64 {
        (self.size * 1.12).round()
    }
}

pub const SIZE: f64 = 768.0;
/// The middle of each of the five buttons on a side, along it.
pub const CENTRES: [f64; 5] = [141.0, 262.0, 383.0, 504.0, 625.0];
/// The corners of a key.
pub const CORNER: f64 = 10.0;

// How far a key at the side runs in. All of those on one side are equally long.
pub const SIDE: f64 = 160.0;
/// Beside a list.
pub const SHORT: f64 = 136.0;
/// Its height.
pub const SIDE_HIGH: f64 = 80.0;
/// A key at the top or the bottom: its width, and how far it runs in.
pub const TOP_WIDE: f64 = 117.0;
pub const TOP_DEEP: f64 = 96.0;
/// Where the row of pages starts.
pub const PAGES: f64 = 712.0;
/// Words start so far from the edge.
pub const WORDS_IN: f64 = 44.0;
/// Marks stand in the middle of this.
pub const MARK_IN: f64 = 28.0;
/// The bezel can hide this much of the edge.
pub const BEZEL: f64 = 20.0;
/// The end piece of a key that is held, and the gap before it.
pub const STOP: f64 = 10.0;
pub const STOP_GAP: f64 = 4.0;

// Where the middle of the screen begins and ends, between the keys, and what stands
// there in columns.
pub const LEFT: f64 = 180.0;
pub const RIGHT: f64 = 588.0;
/// Without keys on the right.
pub const FAR: f64 = 736.0;
/// Beside short keys.
pub const LIST: f64 = 156.0;
pub const CENTRE: f64 = SIZE / 2.0;
pub const COLUMNS: [f64; 3] = [240.0, 384.0, 528.0];

/// The well: its middle, its radius, and the rim that the compass is in.
pub const WELL: (f64, f64) = (384.0, 306.0);
pub const WELL_R: f64 = 164.0;
pub const RIM: f64 = 30.0;
/// The solid in it, during a hold and on a page.
pub const CORE: f64 = 130.0;
pub const DISC: f64 = 98.0;

pub const ALERT_TOP: f64 = 673.0;
pub const ALERT_HIGH: f64 = 32.0;
pub const ALERT_LEFT: f64 = 21.0;
pub const ALERT_WIDE: f64 = 141.0;
pub const ALERT_GAP: f64 = 5.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// What means something else has another colour, by day as at night.
    #[test]
    fn no_two_meanings_have_one_colour() {
        for l in [&NIGHT, &DAY] {
            let keys = [l.ground, l.plate, l.tab, l.deadly, l.live, l.ink, l.warn, l.bad];
            let wells = [l.field, l.tide, l.danger];
            let halves = [l.bad, l.bad_dim];
            let ends = [l.stop, l.stop_bad, l.plate, l.deadly];
            let runs = [l.run, l.run_bad, l.plate, l.deadly];
            let bars = [l.dim, l.on_tab, l.warn, l.bad, l.mid];
            for group in [&keys[..], &wells, &halves, &ends, &runs, &bars] {
                for (i, color) in group.iter().enumerate() {
                    assert!(!group[..i].contains(color), "{color:?}");
                }
            }
        }
    }
}
