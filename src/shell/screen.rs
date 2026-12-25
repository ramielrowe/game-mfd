//! The window of an MFD, and the pixels in it.

use std::error::Error;
use std::num::NonZeroU32;
use std::rc::Rc;

use tracing::{error, info};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowId};

use crate::canvas::{Picture, paint};
use crate::mfd_window::{MFD_HEIGHT, MFD_WIDTH};
use crate::shell::monitors::{Id, MfdScreen};

/// In real pixels, whatever scaling the monitor has.
pub const SIZE: PhysicalSize<u32> = PhysicalSize::new(MFD_WIDTH, MFD_HEIGHT);

/// The square that an MFD shows is below this many rows of its screen.
const TOP: usize = 256;

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

/// The window of one MFD.
pub struct Screen {
    /// The number of its MFD.
    pub index: u32,
    window: Rc<Window>,
    surface: Surface,
    /// Its monitor, or the last one if that is gone.
    pub monitor: MfdScreen<Id>,
    /// Whether the monitor is gone. The window is hidden then, or Windows would show it on
    /// another one, in front of the game.
    away: bool,
    pixels: Pixels,
    visible: bool,
    /// Whether the pixels didn't get to the window once. The log says so only the first time.
    failed: bool,
}

impl Screen {
    /// Makes the window. It can't be seen before it has a picture.
    pub fn open(
        event_loop: &ActiveEventLoop,
        index: u32,
        monitor: MfdScreen<Id>,
    ) -> Result<Self, Box<dyn Error>> {
        let window = Rc::new(event_loop.create_window(on_windows(looks(index, monitor.place)))?);
        let context = softbuffer::Context::new(window.clone())?;
        let mut surface = Surface::new(&context, window.clone())?;
        // This is the only time. It has all its pixels even while the window is minimised.
        let [width, height] = [MFD_WIDTH, MFD_HEIGHT].map(|n| NonZeroU32::new(n).unwrap());
        surface.resize(width, height)?;
        let (away, visible, failed) = (false, false, false);
        let pixels = Pixels::default();
        Ok(Self { index, window, surface, monitor, away, pixels, visible, failed })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Paints the picture, unless it is there already.
    pub fn show(&mut self, picture: &Picture) {
        // It stays up to date while its monitor is gone.
        if !self.pixels.set(picture) || self.away {
            return;
        }
        if self.visible {
            self.window.request_redraw();
        } else {
            self.appear();
        }
    }

    /// Shows the window with the pixels it has.
    fn appear(&mut self) {
        // Something may have moved it since it was made, such as other scaling.
        self.hold_place();
        self.present();
        self.window.set_visible(true);
        self.visible = true;
        self.window.request_redraw();
    }

    /// Hides the window, as its monitor is gone. The rest of the MFD goes on.
    pub fn hide(&mut self) {
        if !std::mem::replace(&mut self.away, true) {
            info!("The screen of MFD{} is gone, so its window is hidden", self.index);
            self.window.set_visible(false);
            self.visible = false;
        }
    }

    /// Puts the window on this monitor, and shows it again if it was hidden. The game keeps
    /// the focus.
    pub fn put(&mut self, monitor: MfdScreen<Id>) {
        self.monitor = monitor;
        if std::mem::take(&mut self.away) {
            info!("The screen of MFD{} is back at {:?}", self.index, self.monitor.place);
            self.appear();
        } else {
            self.hold_place();
        }
    }

    /// Puts the window back if it isn't where it belongs, or has another size. This asks only
    /// once, so it can't fight for ever with something that wants it elsewhere.
    pub fn hold_place(&self) {
        // Windows moves a minimised window far away.
        if self.away || self.window.is_minimized() == Some(true) {
            return;
        }
        if self.window.inner_size() != SIZE {
            let _ = self.window.request_inner_size(SIZE);
        }
        let place: PhysicalPosition<i32> = self.monitor.place.into();
        if self.window.outer_position().is_ok_and(|now| now != place) {
            self.window.set_outer_position(place);
        }
    }

    /// Copies the pixels to the window. If that fails the program goes on, as the buttons
    /// still work.
    pub fn present(&mut self) {
        let copied = self.surface.buffer_mut().and_then(|mut buffer| {
            buffer.copy_from_slice(&self.pixels.all);
            buffer.present()
        });
        if let Err(err) = copied
            && !std::mem::replace(&mut self.failed, true)
        {
            error!("MFD{} can't show its picture: {err}", self.index);
        }
    }
}

/// The window of an MFD, on every system.
fn looks(index: u32, place: [i32; 2]) -> WindowAttributes {
    Window::default_attributes()
        .with_title(format!("MFD{index}"))
        // winit would show it before it has its size and place.
        .with_visible(false)
        // The game keeps the focus.
        .with_active(false)
        .with_decorations(false)
        .with_resizable(false)
        .with_inner_size(SIZE)
        .with_position(PhysicalPosition::<i32>::from(place))
}

/// The settings that only Windows has.
#[cfg(windows)]
fn on_windows(looks: WindowAttributes) -> WindowAttributes {
    use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};

    looks
        .with_drag_and_drop(false)
        .with_undecorated_shadow(false)
        .with_corner_preference(CornerPreference::DoNotRound)
        .with_border_color(None)
}

#[cfg(not(windows))]
fn on_windows(looks: WindowAttributes) -> WindowAttributes {
    looks
}

/// All pixels of the screen of an MFD, as softbuffer takes them. It begins black.
struct Pixels {
    /// The picture that was painted last.
    picture: Option<Picture>,
    all: Vec<u32>,
}

impl Default for Pixels {
    fn default() -> Self {
        Self { picture: None, all: vec![0; (MFD_WIDTH * MFD_HEIGHT) as usize] }
    }
}

impl Pixels {
    /// Paints the picture, if it is another one than before. The part above the square stays
    /// black. Returns whether anything is new.
    fn set(&mut self, picture: &Picture) -> bool {
        if self.picture.as_ref() == Some(picture) {
            return false;
        }
        let painted = paint(picture, 1.0);
        let square = &mut self.all[TOP * MFD_WIDTH as usize..];
        for (pixel, rgba) in square.iter_mut().zip(painted.data().chunks_exact(4)) {
            *pixel = u32::from_be_bytes([0, rgba[0], rgba[1], rgba[2]]);
        }
        self.picture = Some(picture.clone());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Rgb;
    use crate::design::{Designs, tests::ALL_READY};
    use crate::program::Program;
    use std::time::Duration;

    #[test]
    fn a_window_is_as_large_as_its_screen_and_leaves_the_focus_alone() {
        let looks = looks(2, [-768, 30]);
        assert_eq!(looks.title, "MFD2");
        assert_eq!(looks.inner_size, Some(SIZE.into()));
        assert_eq!(looks.position, Some(PhysicalPosition::new(-768, 30).into()));
        assert!([looks.decorations, looks.resizable, looks.visible, looks.active] == [false; 4]);
    }

    /// Row and column of the screen.
    fn at(pixels: &Pixels, x: usize, y: usize) -> u32 {
        pixels.all[y * 768 + x]
    }

    #[test]
    fn a_picture_is_below_the_black_part_in_the_right_colours() {
        let mut pixels = Pixels::default();
        assert_eq!(pixels.all, [0; 768 * 1024]);
        assert!(pixels.set(&Picture::new(Rgb(0x12, 0x34, 0x56))));
        assert_eq!(pixels.all.len(), 768 * 1024);
        assert!(pixels.all[..768 * 256].iter().all(|pixel| *pixel == 0));
        assert!(pixels.all[768 * 256..].iter().all(|pixel| *pixel == 0x0012_3456));
    }

    /// What the program draws is there as it was painted, each pixel in its place.
    #[test]
    fn every_pixel_of_a_start_screen_is_in_its_place() {
        for design in ALL_READY {
            let mut program = Program::new(Designs::of(ALL_READY));
            program.design = *design;
            program.add_mfds(2);
            let _ = program.frame(Duration::ZERO);
            let mut pixels = Pixels::default();
            // The second one shows nothing of the first.
            for mfd in &program.mfds {
                assert!(pixels.set(&mfd.picture));
                let painted = paint(&mfd.picture, 1.0);
                let ground = at(&pixels, 384, 256 + 767);
                assert!(pixels.all[768 * 256..].iter().any(|pixel| *pixel != ground));
                for y in 0..1024 {
                    for x in 0..768 {
                        let expected = if y < 256 {
                            0
                        } else {
                            let colour = painted.pixel(x, y - 256).unwrap();
                            let [r, g, b] = [colour.red(), colour.green(), colour.blue()];
                            u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)
                        };
                        assert_eq!(at(&pixels, x as usize, y as usize), expected, "{x} {y}");
                    }
                }
            }
        }
    }

    /// Painting takes much longer than all the rest of a frame.
    #[test]
    fn an_equal_picture_is_not_painted_again() {
        let mut pixels = Pixels::default();
        let [one, two] = [Rgb(0, 0, 0), Rgb(1, 1, 1)].map(Picture::new);
        // The first one is new even if it is black, or the window would never appear.
        assert!(pixels.set(&one));
        assert!(!pixels.set(&one));
        assert!(pixels.set(&two));
        assert!(!pixels.set(&two));
        assert!(pixels.set(&one));
    }
}
