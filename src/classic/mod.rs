//! The first design: plain lines of one font, as on the F-16. It draws the pages
//! in [`crate::f16`].
//!
//! - `draw`: one screen, as a picture.
//! - `centre`, `dials`: the middle of it, and the gauges and the compass there.
//! - `pen`: how lines, boxes and letters are laid down.
//! - [`layout`]: pixel positions for the 20 bezel slots on a 768x768 UI area.
//! - [`readout`]: the live status text in the centre of a page.
//! - [`trade_text`]: the words of the prices, in columns.
//! - [`prompts`]: the words shown during a hold.
//! - [`settings`]: per-MFD color palette.

mod app;
mod centre;
mod dials;
mod draw;
pub mod layout;
mod pen;
pub mod prompts;
pub mod readout;
pub mod settings;
pub mod trade_text;

pub use draw::draw;
pub use draw::built_in;
#[cfg(feature = "lua")]
pub(crate) use centre::flash_lit;

#[cfg(test)]
mod tests;
