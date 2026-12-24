//! The first design: plain lines of one font, as on the F-16. It draws the pages
//! in [`crate::f16`].
//!
//! - [`render`]: per-window camera + UI root and page rebuild on changes.
//! - [`layout`]: pixel positions for the 20 bezel slots on a 768x768 UI area.
//! - [`readout`]: the live status text in the centre of a page.
//! - [`trade_text`]: the words of the prices, in columns.
//! - [`prompts`]: the words shown during a hold.
//! - [`settings`]: per-MFD color palette + font state.

mod centre;
mod dials;
mod draw;
pub mod layout;
mod pen;
pub mod prompts;
pub mod readout;
pub mod render;
pub mod settings;
pub mod trade_text;

pub use draw::draw;
