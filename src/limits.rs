//! From where on a percentage is a worry. All designs share these, and so does
//! the FUEL alert.

/// Whether something is running out, or not there yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Fine,
    Low,
    Critical,
}

/// The highest percentage that is each level, the worst first.
pub type Limits = [(u8, Level); 2];

// The game's API has no limits of its own; these are the user's choice.
pub const FUEL: Limits = [(15, Level::Critical), (30, Level::Low)];
pub const HULL: Limits = [(25, Level::Critical), (50, Level::Low)];
/// Shields drop and recharge all through a fight, so only one that is gone is
/// critical.
pub const SHIELD: Limits = [(0, Level::Critical), (25, Level::Low)];
/// Health and oxygen, which can go in seconds. CIG's Stream Deck plugin has the
/// same two limits.
pub const VITAL: Limits = [(25, Level::Critical), (50, Level::Low)];
/// Food and water, which go so slowly that there's no hurry before this.
pub const SUPPLY: Limits = [(10, Level::Critical), (25, Level::Low)];

/// The level of `percent`.
pub fn level(percent: u8, limits: &Limits) -> Level {
    let level = limits.iter().find(|(limit, _)| percent <= *limit);
    level.map_or(Level::Fine, |(_, level)| *level)
}
