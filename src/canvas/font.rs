//! The fonts of the designs: how wide a text is, and which letters it takes.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder, Tag};
use rustybuzz::{Face, Feature, UnicodeBuffer, Variation};
use swash::FontRef;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::{Placement, Vector};
use tiny_skia::{Path, PathBuilder};

use super::Run;

static TITILLIUM_SEMI_BOLD: &[u8] = include_bytes!("../../assets/fonts/TitilliumWeb-SemiBold.ttf");
static TITILLIUM_BOLD: &[u8] = include_bytes!("../../assets/fonts/TitilliumWeb-Bold.ttf");
static GEIST: &[u8] = include_bytes!("../../assets/fonts/Geist.ttf");
static CASCADIA: &[u8] = include_bytes!("../../assets/fonts/CascadiaMono.ttf");

/// No letter is larger than this. Painting much larger ones can fail.
const LARGEST: f32 = 10_000.0;
/// The largest letter that is kept as a [`Stamp`].
const LARGEST_STAMP: f32 = 200.0;

/// A letter that a font doesn't have is taken from Cascadia Mono. If that doesn't have
/// it either, it is a question mark. In Classic it is the box that the font has for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    /// 600, of Modern.
    TitilliumSemiBold,
    /// 700, of Modern.
    TitilliumBold,
    /// 300, of Futuristic.
    GeistLight,
    /// 400, of Futuristic.
    GeistRegular,
    /// 500, of Futuristic.
    GeistMedium,
    /// 600, of Futuristic.
    GeistSemiBold,
    /// 400, of Classic. Its letters are drawn as stamps.
    CascadiaMono,
}

/// A font file at one weight.
struct Cut {
    face: Face<'static>,
    /// How far it reaches above and below the baseline, at size 1.
    ascent: f32,
    descent: f32,
    /// The letters drawn so far, in units of the font. None is a letter without a
    /// shape, like a space.
    glyphs: Mutex<HashMap<u16, Option<Arc<Path>>>>,
}

static CUTS: LazyLock<[Cut; 7]> = LazyLock::new(|| {
    [
        Cut::new(TITILLIUM_SEMI_BOLD, None),
        Cut::new(TITILLIUM_BOLD, None),
        Cut::new(GEIST, Some(300.0)),
        Cut::new(GEIST, Some(400.0)),
        Cut::new(GEIST, Some(500.0)),
        Cut::new(GEIST, Some(600.0)),
        Cut::new(CASCADIA, None),
    ]
});
static FALLBACK: LazyLock<Cut> = LazyLock::new(|| Cut::new(CASCADIA, None));

impl Font {
    fn cut(self) -> &'static Cut {
        &CUTS[self as usize]
    }
}

impl Cut {
    fn new(file: &'static [u8], weight: Option<f32>) -> Self {
        let mut face = Face::from_slice(file, 0).expect("the font is part of the app");
        if let Some(value) = weight {
            face.set_variations(&[Variation { tag: Tag::from_bytes(b"wght"), value }]);
        }
        let em = face.units_per_em() as f32;
        let (ascent, descent) = {
            let hhea = face.tables().hhea;
            (f32::from(hhea.ascender) / em, -f32::from(hhea.descender) / em)
        };
        Self { face, ascent, descent, glyphs: Mutex::default() }
    }

    /// What one unit of the font is at `size`.
    fn unit(&self, size: f32) -> f32 {
        size / self.face.units_per_em() as f32
    }

    fn has(&self, letter: char) -> bool {
        self.face.glyph_index(letter).is_some()
    }

    fn outline(&self, glyph: u16) -> Option<Arc<Path>> {
        let mut glyphs = self.glyphs.lock().unwrap_or_else(PoisonError::into_inner);
        glyphs
            .entry(glyph)
            .or_insert_with(|| {
                let mut pen = Pen(PathBuilder::new());
                self.face.outline_glyph(GlyphId(glyph), &mut pen)?;
                pen.0.finish().map(Arc::new)
            })
            .clone()
    }
}

struct Pen(PathBuilder);

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// Which font draws a letter, and what is drawn for it.
fn source(font: Font, letter: char) -> (&'static Cut, char) {
    if font == Font::CascadiaMono || font.cut().has(letter) {
        (font.cut(), letter)
    } else if FALLBACK.has(letter) {
        (&FALLBACK, letter)
    } else {
        (font.cut(), '?')
    }
}

/// How wide a text is, letter by letter. This is how the boards count when they cut a
/// text or put a box round it. Drawn, it can be a little narrower, because some pairs
/// of letters are moved closer together. For a run with `spacing` or `equal_digits`,
/// which this knows nothing of, use [`drawn_width`].
pub fn width(text: &str, font: Font, size: f32) -> f32 {
    let advance = |letter| {
        let (cut, letter) = source(font, letter);
        let glyph = cut.face.glyph_index(letter).unwrap_or_default();
        f32::from(cut.face.glyph_hor_advance(glyph).unwrap_or_default()) * cut.unit(size)
    };
    text.chars().map(advance).sum()
}

/// How wide these runs are on the screen, one after the other.
pub fn drawn_width(runs: &[Run]) -> f32 {
    runs.iter().map(|run| place(run).1).sum()
}

/// The baseline of a line of text whose box begins at `top` and is `height` high. As on
/// the boards, the letters are in the middle of the box, on a whole pixel.
pub fn baseline(font: Font, size: f32, top: f32, height: f32) -> f32 {
    let cut = font.cut();
    let (above, below) = ((cut.ascent * size).round(), (cut.descent * size).round());
    (top + (height - (above + below)) / 2.0 + above).round()
}

/// A letter in its place in a run.
pub(super) struct Glyph {
    /// Its number in the font.
    pub(super) id: u16,
    pub(super) outline: Arc<Path>,
    /// What a unit of the outline is on the screen. It counts upwards.
    pub(super) unit: f32,
    pub(super) x: f32,
    /// How far it is above the baseline.
    pub(super) rise: f32,
}

/// The letters of a run, from 0 on, and how wide it is.
pub(super) fn place(run: &Run) -> (Vec<Glyph>, f32) {
    let on = |tag: &[u8; 4], value| Feature::new(Tag::from_bytes(tag), value, ..);
    let mut features = Vec::new();
    if run.equal_digits {
        features.push(on(b"tnum", 1));
    }
    if run.spacing != 0.0 {
        // Two letters drawn as one can't be moved apart.
        features.extend([on(b"liga", 0), on(b"clig", 0)]);
    }

    let mut glyphs = Vec::new();
    let mut x = 0.0;
    for (cut, text) in pieces(run) {
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(&text);
        let shaped = rustybuzz::shape(&cut.face, &features, buffer);
        let unit = cut.unit(run.size.clamp(0.0, LARGEST));
        for (info, position) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            if let Some(outline) = cut.outline(info.glyph_id as u16) {
                let x = x + position.x_offset as f32 * unit;
                let rise = position.y_offset as f32 * unit;
                glyphs.push(Glyph { id: info.glyph_id as u16, outline, unit, x, rise });
            }
            x += position.x_advance as f32 * unit + run.spacing;
        }
    }
    (glyphs, x)
}

/// A letter of Cascadia Mono at one size, in pixels.
pub(super) struct Stamp {
    /// From where it stands to its first column, and up to its first row.
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) width: u32,
    /// How much of each pixel it covers, row by row.
    pub(super) cover: Vec<u8>,
}

/// The letter `id` of Cascadia Mono, moved to the right by so many quarters of a pixel.
/// Its lines are fitted to whole pixels, up and down, by the instructions in the font, so
/// that small letters are sharp. None if it is too large to need that.
pub(super) fn stamp(id: u16, size: f32, quarters: u8) -> Option<Arc<Stamp>> {
    type Stamps = HashMap<(u16, u32, u8), Arc<Stamp>>;
    /// The stamps, and how many bytes they have together.
    static STAMPS: LazyLock<Mutex<(ScaleContext, Stamps, usize)>> = LazyLock::new(Mutex::default);
    // The pages of the app need a tenth of this. A script can have any size.
    const MOST: usize = 32 << 20;
    if !(1.0..=LARGEST_STAMP).contains(&size) {
        return None;
    }
    let mut made = STAMPS.lock().unwrap_or_else(PoisonError::into_inner);
    let (context, stamps, bytes) = &mut *made;
    if let Some(stamp) = stamps.get(&(id, size.to_bits(), quarters)) {
        return Some(stamp.clone());
    }
    let mut scaler = context.builder(FontRef::from_index(CASCADIA, 0)?).size(size).hint(true).build();
    let image = Render::new(&[Source::Outline])
        .offset(Vector::new(f32::from(quarters) / 4.0, 0.0))
        .render(&mut scaler, id)?;
    let Placement { left, top, width, .. } = image.placement;
    let stamp = Arc::new(Stamp { left, top, width, cover: image.data });
    // An empty one takes room too.
    *bytes += stamp.cover.len() + 100;
    if *bytes > MOST {
        stamps.clear();
        *bytes = stamp.cover.len() + 100;
    }
    stamps.insert((id, size.to_bits(), quarters), stamp.clone());
    Some(stamp)
}

/// The text of a run, split where another font has to help out.
fn pieces(run: &Run) -> Vec<(&'static Cut, String)> {
    let mut pieces: Vec<(&'static Cut, String)> = Vec::new();
    for letter in run.text.chars() {
        let (cut, letter) = source(run.font, letter);
        match pieces.last_mut() {
            Some((last, text)) if std::ptr::eq(*last, cut) => text.push(letter),
            _ => pieces.push((cut, letter.into())),
        }
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::super::Rgb;
    use super::*;

    const ALL: [Font; 6] = [
        Font::TitilliumSemiBold,
        Font::TitilliumBold,
        Font::GeistLight,
        Font::GeistRegular,
        Font::GeistMedium,
        Font::GeistSemiBold,
    ];

    fn run(text: &str, font: Font) -> Run {
        let color = Rgb(255, 255, 255);
        Run { text: text.into(), font, size: 100.0, color, spacing: 0.0, equal_digits: false }
    }

    fn drawn(run: Run) -> f32 {
        drawn_width(&[run])
    }

    #[track_caller]
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.06, "{a} is not {b}");
    }

    /// The figures are those that the boards of Modern count with.
    #[test]
    fn a_text_is_as_wide_as_on_the_boards() {
        near(width("0123456789", Font::TitilliumSemiBold, 100.0), 560.0);
        near(width("GEAR", Font::TitilliumSemiBold, 100.0), 61.3 + 55.3 + 59.9 + 61.8);
        near(width("GEAR", Font::TitilliumSemiBold, 50.0), 119.15);
        assert_eq!(width("", Font::GeistLight, 100.0), 0.0);
    }

    #[test]
    fn a_heavier_cut_is_another_one() {
        for pair in ALL.windows(2).filter(|pair| pair[0] != Font::TitilliumBold) {
            assert_ne!(width("Landing", pair[0], 100.0), width("Landing", pair[1], 100.0));
            assert!(drawn(run("Landing", pair[0])) < drawn(run("Landing", pair[1])));
        }
    }

    #[test]
    fn digits_can_be_as_wide_as_each_other() {
        for font in ALL {
            let equal = |text| drawn(Run { equal_digits: true, ..run(text, font) });
            for digit in ["1", "2", "3", "4", "5", "6", "7", "8", "9"] {
                near(equal(digit), equal("0"));
            }
        }
        assert!(drawn(run("1", Font::GeistMedium)) < drawn(run("0", Font::GeistMedium)) - 1.0);
    }

    #[test]
    fn spacing_comes_after_each_letter() {
        for text in ["SHIELDS", "office"] {
            let loose = drawn(Run { spacing: 3.0, ..run(text, Font::GeistMedium) });
            let letters = text.chars().count() as f32;
            let close = drawn(run(text, Font::GeistMedium));
            assert!((loose - close - 3.0 * letters).abs() < 6.0, "{text}: {close}, {loose}");
        }
    }

    #[test]
    fn letters_with_space_between_them_are_not_drawn_as_one() {
        for text in ["ff", "fi", "fl", "tt", "->"] {
            let close = run(text, Font::GeistMedium);
            assert_eq!(place(&close).0.len(), 1, "{text}");
            assert_eq!(place(&Run { spacing: 3.0, ..close }).0.len(), 2, "{text}");
        }
    }

    #[test]
    fn runs_follow_each_other() {
        let runs = [run("12", Font::GeistLight), run("km", Font::GeistSemiBold)];
        near(drawn_width(&runs), runs.iter().cloned().map(drawn).sum());
    }

    #[test]
    fn missing_letters_come_from_cascadia_or_are_a_question_mark() {
        // Neither has Greek or Cyrillic. Nothing here has Chinese.
        for font in [Font::TitilliumSemiBold, Font::TitilliumBold] {
            let mono = width("Ω", font, 100.0);
            near(width("Ж", font, 100.0), mono);
            assert!((mono - width("?", font, 100.0)).abs() > 1.0, "not a question mark");
            assert_eq!(place(&run("AΩA", font)).0.len(), 3);
        }
        for font in ALL {
            assert_eq!(width("船", font, 100.0), width("?", font, 100.0));
            near(drawn(run("船", font)), drawn(run("?", font)));
            assert_eq!(place(&run("\n", font)).0.len(), 1);
        }
    }

    /// Its widths are those of the grid that Classic is laid out on.
    #[test]
    fn classic_has_all_letters_from_one_font() {
        for text in ["A", "i", "W", "ö", "Ж", "…", "船"] {
            assert_eq!(width(text, Font::CascadiaMono, 24.0), 14.0625, "{text}");
            let run = Run { size: 24.0, ..run(text, Font::CascadiaMono) };
            assert_eq!(place(&run).0.len(), 1, "{text}");
        }
        // The box for a letter that isn't there, and not a question mark.
        let id = |text| place(&run(text, Font::CascadiaMono)).0[0].id;
        assert_eq!(id("船"), 0);
        assert_ne!(id("?"), 0);
    }

    #[test]
    fn a_stamp_stands_on_whole_rows() {
        let h = place(&run("H", Font::CascadiaMono)).0[0].id;
        let rows = |stamp: &Stamp| -> Vec<u32> {
            let rows = stamp.cover.chunks_exact(stamp.width as usize);
            rows.map(|row| row.iter().map(|cover| u32::from(*cover)).sum()).collect()
        };
        for quarters in 0..4 {
            let stamp = stamp(h, 24.0, quarters).unwrap();
            let rows = rows(&stamp);
            assert_eq!(stamp.top as usize, rows.len(), "it ends at the line it stands on");
            assert_eq!(rows[0], rows[rows.len() - 1], "neither is painted in part");
        }
        for size in [0.0, -1.0, 1e9, f32::NAN, f32::INFINITY] {
            assert!(stamp(h, size, 0).is_none(), "{size}");
        }
    }

    /// The file holds every weight. Classic uses the one that it opens with, 400.
    #[test]
    fn a_stamp_is_as_heavy_as_the_letter() {
        let h = place(&run("H", Font::CascadiaMono)).0[0].id;
        let ink: u32 = stamp(h, 24.0, 0).unwrap().cover.iter().map(|cover| u32::from(*cover)).sum();
        assert_eq!((f64::from(ink) / 255.0).round(), 93.0);
    }

    #[test]
    fn letters_stand_in_the_middle_of_their_box() {
        // 1.133 and 0.388 of 40 are 45 and 16.
        assert_eq!(baseline(Font::TitilliumSemiBold, 40.0, 100.0, 40.0), 135.0);
        assert_eq!(baseline(Font::TitilliumSemiBold, 40.0, 100.0, 61.0), 145.0);
    }
}
