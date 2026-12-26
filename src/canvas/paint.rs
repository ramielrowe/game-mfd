//! A [`Picture`] to pixels.

use tiny_skia::{
    Color, ColorU8, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Rect, Stroke,
    Transform,
};

use super::font::{place, stamp};
use super::{Align, Cap, Font, Join, Line, Picture, Rgb, Run, SIZE, Seg, Shape};

/// `tiny-skia` fills nothing that is narrower or lower than this.
const NOTHING: f32 = 1.0 / 4096.0;

/// How far the handles of a curve reach that goes round a quarter of a circle, as a part
/// of the radius.
const QUARTER: f32 = 0.552_284_8;

/// Nothing is painted further away than this, or in larger letters. Beyond a million
/// tiny-skia can panic, and that would take the buttons down with it. A line that goes
/// further ends at another angle, so a design has to cut such a line itself.
const FAR: f32 = 100_000.0;

/// How often each pixel of a [`Shape::Symbol`] is painted, across and down, to find out
/// how much of it is covered.
const FINE: u32 = 4;

fn near(v: f32) -> f32 {
    v.clamp(-FAR, FAR)
}

/// Paints it. `scale` is 1 for an MFD. More makes a larger one, for a guide.
pub fn paint(picture: &Picture, scale: f32) -> Pixmap {
    let side = (SIZE * scale).round().max(1.0) as u32;
    let mut board = Board {
        pixels: Pixmap::new(side, side).expect("the size of a picture is sensible"),
        scale: Transform::from_scale(scale, scale),
        clip: None,
    };
    let Rgb(r, g, b) = picture.ground;
    board.pixels.fill(Color::from_rgba8(r, g, b, 255));
    for shape in &picture.shapes {
        board.draw(shape);
    }
    board.pixels
}

struct Board {
    pixels: Pixmap,
    scale: Transform,
    /// The last clip. What follows often has the same.
    clip: Option<([f32; 4], Mask)>,
}

impl Board {
    fn draw(&mut self, shape: &Shape) {
        match shape {
            Shape::Rect { x, y, w, h, radii, fill, line } => {
                if let Some(color) = fill
                    && let Some(path) = rounded(*x, *y, *w, *h, *radii)
                {
                    self.fill(&path, *color, None);
                }
                if let Some((width, color)) = line {
                    let half = width / 2.0;
                    let radii = radii.map(|r| (r - half).max(0.0));
                    let inside = rounded(x + half, y + half, w - width, h - width, radii);
                    let line =
                        Line { width: *width, color: *color, cap: Cap::Butt, join: Join::Miter };
                    if let Some(path) = inside {
                        self.stroke(&path, line, None);
                    }
                }
            }
            Shape::Path { d, fill, line, clip } => {
                let Some(path) = path(d) else { return };
                if let Some(color) = fill {
                    self.fill(&path, *color, *clip);
                }
                if let Some(line) = line {
                    self.stroke(&path, *line, *clip);
                }
            }
            Shape::Symbol { d, fill } => {
                if let Some(path) = path(d) {
                    self.symbol(path, *fill);
                }
            }
            Shape::Text { x, base, align, runs } => self.write(*x, *base, *align, runs),
        }
    }

    fn write(&mut self, x: f32, base: f32, align: Align, runs: &[Run]) {
        let runs: Vec<_> = runs.iter().map(|run| (run, place(run))).collect();
        let width: f32 = runs.iter().map(|(_, (_, width))| width).sum();
        let mut x = match align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        for (run, (glyphs, width)) in runs {
            let paint = solid(run.color);
            for glyph in glyphs {
                let (x, y) = (near(x + glyph.x), near(base - glyph.rise));
                if run.font == Font::CascadiaMono && self.stamp(glyph.id, run, x, y) {
                    continue;
                }
                let place = Transform::from_row(glyph.unit, 0.0, 0.0, -glyph.unit, x, y);
                let place = place.post_concat(self.scale);
                if place.is_finite() {
                    self.pixels.fill_path(&glyph.outline, &paint, FillRule::Winding, place, None);
                }
            }
            x += width;
        }
    }

    /// Puts a letter of Cascadia Mono where it stands: to a quarter of a pixel, and up
    /// and down to a whole one. False if it is too large for that.
    fn stamp(&mut self, id: u16, run: &Run, x: f32, y: f32) -> bool {
        let scale = self.scale.sx;
        let quarters = (x * scale * 4.0 + 0.5).floor() as i32;
        let (x, y) = (quarters.div_euclid(4), (y * scale).round() as i32);
        let Some(stamp) = stamp(id, run.size * scale, quarters.rem_euclid(4) as u8) else {
            return false;
        };
        self.mix((x + stamp.left, y - stamp.top), stamp.width, &stamp.cover, run.color);
        true
    }

    fn symbol(&mut self, path: Path, color: Rgb) {
        let Some(path) = path.transform(self.scale) else { return };
        let side = self.pixels.width() as f32;
        let bounds = path.bounds();
        let [left, top] = [bounds.left(), bounds.top()].map(|v| v.floor().clamp(0.0, side));
        let [right, bottom] = [bounds.right(), bounds.bottom()].map(|v| v.ceil().clamp(0.0, side));
        let (width, height) = ((right - left) as u32, (bottom - top) as u32);
        let Some(mut fine) = Mask::new(width * FINE, height * FINE) else { return };
        let large = Transform::from_translate(-left, -top).post_scale(FINE as f32, FINE as f32);
        fine.fill_path(&path, FillRule::Winding, true, large);

        let mut cover = vec![0; (width * height) as usize];
        for (y, row) in (0..).zip(fine.data().chunks_exact((width * FINE) as usize)) {
            for (x, part) in (0..).zip(row) {
                cover[(y / FINE * width + x / FINE) as usize] += u32::from(*part);
            }
        }
        let cover: Vec<u8> = cover.iter().map(|sum| (sum / (FINE * FINE)) as u8).collect();
        self.mix((left as i32, top as i32), width, &cover, color);
    }

    /// Lays a colour over the pixels from `left`, `top` on, `cover` of it on each, row by
    /// row. Where it covers a part of one, the two colours are mixed by how much light they
    /// give, as a graphics card does it. Thin bright lines look bolder that way.
    fn mix(&mut self, (left, top): (i32, i32), width: u32, cover: &[u8], color: Rgb) {
        let (light, side) = (light_of(color), self.pixels.width() as i32);
        let pixels = self.pixels.pixels_mut();
        for (i, cover) in (0..).zip(cover).filter(|(_, cover)| **cover > 0) {
            let (x, y) = (left + i % width as i32, top + i / width as i32);
            if !(0..side).contains(&x) || !(0..side).contains(&y) {
                continue;
            }
            let pixel = &mut pixels[(y * side + x) as usize];
            let behind = light_of(Rgb(pixel.red(), pixel.green(), pixel.blue()));
            let part = f32::from(*cover) / 255.0;
            let [r, g, b] =
                std::array::from_fn(|i| shade_of(behind[i] + (light[i] - behind[i]) * part));
            *pixel = ColorU8::from_rgba(r, g, b, 255).premultiply();
        }
    }

    fn fill(&mut self, path: &Path, color: Rgb, clip: Option<[f32; 4]>) {
        // Such as the mark of a hold that has just begun. `tiny-skia` would put it in the log.
        let bounds = path.bounds();
        if bounds.width().min(bounds.height()) <= NOTHING {
            return;
        }
        let Ok(mask) = mask(&mut self.clip, clip, &self.pixels, self.scale) else { return };
        self.pixels.fill_path(path, &solid(color), FillRule::Winding, self.scale, mask);
    }

    fn stroke(&mut self, path: &Path, line: Line, clip: Option<[f32; 4]>) {
        // To tiny-skia, 0 is the thinnest line there is.
        if line.width.is_nan() || line.width <= 0.0 {
            return;
        }
        let Ok(mask) = mask(&mut self.clip, clip, &self.pixels, self.scale) else { return };
        let stroke = Stroke {
            width: near(line.width),
            line_cap: match line.cap {
                Cap::Butt => LineCap::Butt,
                Cap::Round => LineCap::Round,
            },
            line_join: match line.join {
                Join::Miter => LineJoin::Miter,
                Join::Round => LineJoin::Round,
            },
            ..Stroke::default()
        };
        self.pixels.stroke_path(path, &solid(line.color), &stroke, self.scale, mask);
    }
}

/// How much light red, green and blue give, from 0 to 1. The numbers of a colour go up
/// more evenly to the eye than that.
fn light_of(Rgb(r, g, b): Rgb) -> [f32; 3] {
    [r, g, b].map(|shade| {
        let shade = f32::from(shade) / 255.0;
        if shade <= 0.04045 { shade / 12.92 } else { ((shade + 0.055) / 1.055).powf(2.4) }
    })
}

/// The number of red, green or blue that gives this much light.
fn shade_of(light: f32) -> u8 {
    let shade =
        if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 };
    (shade * 255.0).round() as u8
}

/// A clip with nothing in it.
struct Nothing;

/// What lets only `clip` through. None lets everything through.
fn mask<'a>(
    last: &'a mut Option<([f32; 4], Mask)>,
    clip: Option<[f32; 4]>,
    pixels: &Pixmap,
    scale: Transform,
) -> Result<Option<&'a Mask>, Nothing> {
    let Some(clip) = clip else { return Ok(None) };
    if last.as_ref().is_none_or(|(has, _)| *has != clip) {
        let [x, y, w, h] = clip;
        let window = Rect::from_ltrb(near(x), near(y), near(x + w), near(y + h)).ok_or(Nothing)?;
        let mut mask = Mask::new(pixels.width(), pixels.height()).ok_or(Nothing)?;
        mask.fill_path(&PathBuilder::from_rect(window), FillRule::Winding, true, scale);
        *last = Some((clip, mask));
    }
    Ok(last.as_ref().map(|(_, mask)| mask))
}

fn solid(Rgb(r, g, b): Rgb) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    paint
}

/// A box with rounded corners. None if there is nothing left of it.
fn rounded(x: f32, y: f32, w: f32, h: f32, radii: [f32; 4]) -> Option<Path> {
    if !(w >= 0.0 && h >= 0.0) {
        return None;
    }
    let [a, b, c, d] = radii.map(|r| r.clamp(0.0, near(w.min(h)) / 2.0));
    let (right, bottom) = (near(x + w), near(y + h));
    let (x, y) = (near(x), near(y));
    let rest = 1.0 - QUARTER;
    let mut path = PathBuilder::new();
    path.move_to(x + a, y);
    path.line_to(right - b, y);
    if b > 0.0 {
        path.cubic_to(right - b * rest, y, right, y + b * rest, right, y + b);
    }
    path.line_to(right, bottom - c);
    if c > 0.0 {
        path.cubic_to(right, bottom - c * rest, right - c * rest, bottom, right - c, bottom);
    }
    path.line_to(x + d, bottom);
    if d > 0.0 {
        path.cubic_to(x + d * rest, bottom, x, bottom - d * rest, x, bottom - d);
    }
    path.line_to(x, y + a);
    if a > 0.0 {
        path.cubic_to(x, y + a * rest, x + a * rest, y, x + a, y);
    }
    path.close();
    finished(path)
}

fn path(segments: &[Seg]) -> Option<Path> {
    let mut path = PathBuilder::new();
    for segment in segments {
        match *segment {
            Seg::Move(x, y) => path.move_to(near(x), near(y)),
            Seg::Line(x, y) => path.line_to(near(x), near(y)),
            Seg::Arc { r, large, sweep, x, y } => {
                arc(&mut path, near(r), large, sweep, near(x), near(y));
            }
            Seg::Close => path.close(),
        }
    }
    finished(path)
}

/// None if a figure in it isn't a number. With one of those, tiny-skia can panic, or go on
/// without end and take all the memory there is.
fn finished(path: PathBuilder) -> Option<Path> {
    path.finish().filter(|path| path.points().iter().all(|point| point.is_finite()))
}

/// Goes round a circle to `x`, `y`, as SVG says: a radius that is too small to get there
/// grows until it isn't.
fn arc(path: &mut PathBuilder, r: f32, large: bool, sweep: bool, x: f32, y: f32) {
    let Some(from) = path.last_point() else { return path.move_to(x, y) };
    let (dx, dy) = ((x - from.x) / 2.0, (y - from.y) / 2.0);
    let half = dx * dx + dy * dy;
    if half == 0.0 {
        return;
    }
    if r <= 0.0 {
        return path.line_to(x, y);
    }
    let r = r.max(half.sqrt());
    // From the middle between the two ends to the middle of the circle.
    let side = if large == sweep { -1.0 } else { 1.0 };
    let away = ((r * r - half).max(0.0) / half).sqrt() * side;
    let (cx, cy) = (from.x + dx - away * dy, from.y + dy + away * dx);

    let start = (from.y - cy).atan2(from.x - cx);
    let mut turn = (y - cy).atan2(x - cx) - start;
    let round = std::f32::consts::TAU;
    if sweep && turn < 0.0 {
        turn += round;
    } else if !sweep && turn > 0.0 {
        turn -= round;
    }
    // One curve for each eighth of the circle, or less.
    let count = (turn.abs() / (round / 8.0)).ceil().max(1.0);
    let step = turn / count;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    for i in 0..count as u32 {
        let (sin_a, cos_a) = (start + step * i as f32).sin_cos();
        let (sin_b, cos_b) = (start + step * (i + 1) as f32).sin_cos();
        path.cubic_to(
            cx + r * (cos_a - handle * sin_a),
            cy + r * (sin_a + handle * cos_a),
            cx + r * (cos_b + handle * sin_b),
            cy + r * (sin_b - handle * cos_b),
            cx + r * cos_b,
            cy + r * sin_b,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::super::Font;
    use super::*;

    const BLACK: Rgb = Rgb(0, 0, 0);
    const RED: Rgb = Rgb(255, 0, 0);
    const BLUE: Rgb = Rgb(0, 0, 255);

    fn painted(shapes: Vec<Shape>) -> Pixmap {
        paint(&Picture { ground: BLACK, shapes }, 1.0)
    }

    fn at(pixels: &Pixmap, x: u32, y: u32) -> Rgb {
        let color = pixels.pixel(x, y).unwrap();
        assert_eq!(color.alpha(), 255);
        Rgb(color.red(), color.green(), color.blue())
    }

    /// The first and last column, and the first and last row, that aren't black.
    fn extent(pixels: &Pixmap) -> Option<[u32; 4]> {
        let side = pixels.width();
        let lit = (0..side * side)
            .map(|i| (i % side, i / side))
            .filter(|(x, y)| at(pixels, *x, *y) != BLACK);
        lit.fold(None, |all, (x, y)| {
            let [a, b, c, d] = all.unwrap_or([x, x, y, y]);
            Some([a.min(x), b.max(x), c.min(y), d.max(y)])
        })
    }

    fn boxed(x: f32, y: f32, w: f32, h: f32) -> Vec<Seg> {
        vec![
            Seg::Move(x, y),
            Seg::Line(x + w, y),
            Seg::Line(x + w, y + h),
            Seg::Line(x, y + h),
            Seg::Close,
        ]
    }

    /// Half the light of white is 188, not 128.
    #[test]
    fn colours_are_mixed_by_their_light() {
        for shade in 0..=255 {
            assert_eq!(shade_of(light_of(Rgb(shade, 0, 0))[0]), shade);
        }
        assert_eq!([shade_of(0.0), shade_of(0.5), shade_of(1.0)], [0, 188, 255]);
        let [_, half, _] = light_of(Rgb(0, 188, 0));
        assert!((half - 0.5).abs() < 0.01, "{half}");
    }

    #[test]
    fn a_box_keeps_its_line_inside() {
        let line = Some((4.0, BLUE));
        let pixels = painted(vec![Shape::Rect {
            x: 10.0,
            y: 20.0,
            w: 30.0,
            h: 40.0,
            radii: [0.0; 4],
            fill: Some(RED),
            line,
        }]);
        assert_eq!(extent(&pixels), Some([10, 39, 20, 59]));
        assert_eq!([at(&pixels, 10, 20), at(&pixels, 13, 40), at(&pixels, 39, 59)], [BLUE; 3]);
        assert_eq!([at(&pixels, 14, 24), at(&pixels, 35, 55)], [RED; 2]);
    }

    #[test]
    fn each_corner_has_its_own_radius() {
        let corners = [(100, 100), (199, 100), (199, 199), (100, 199)];
        for round in 0..4 {
            let mut radii = [0.0; 4];
            radii[round] = 20.0;
            let pixels = painted(vec![Shape::Rect {
                x: 100.0,
                y: 100.0,
                w: 100.0,
                h: 100.0,
                radii,
                fill: Some(RED),
                line: None,
            }]);
            for (i, (x, y)) in corners.into_iter().enumerate() {
                assert_eq!(at(&pixels, x, y), if i == round { BLACK } else { RED }, "{round}, {i}");
            }
        }
        // Too large a radius is a disc, and no more than that.
        let disc = painted(vec![Shape::Rect {
            x: 100.0,
            y: 100.0,
            w: 100.0,
            h: 100.0,
            radii: [900.0; 4],
            fill: Some(RED),
            line: None,
        }]);
        assert_eq!(extent(&disc), Some([100, 199, 100, 199]));
        assert_eq!([at(&disc, 113, 113), at(&disc, 115, 115)], [BLACK, RED]);
    }

    #[test]
    fn nothing_leaves_the_clip() {
        let all = boxed(0.0, 0.0, 768.0, 768.0);
        let line = Some(Line { width: 9.0, color: BLUE, cap: Cap::Round, join: Join::Round });
        let clipped =
            |clip| Shape::Path { d: all.clone(), fill: Some(RED), line, clip: Some(clip) };
        let pixels = painted(vec![clipped([100.0, 200.0, 50.0, 20.0])]);
        assert_eq!(extent(&pixels), Some([100, 149, 200, 219]));
        // Each shape has its own.
        let pixels =
            painted(vec![clipped([100.0, 200.0, 50.0, 20.0]), clipped([300.0, 300.0, 10.0, 10.0])]);
        assert_eq!(
            [at(&pixels, 120, 210), at(&pixels, 305, 305), at(&pixels, 305, 210)],
            [RED, RED, BLACK]
        );
        for empty in
            [[100.0, 100.0, 0.0, 50.0], [100.0, 100.0, -5.0, 50.0], [900.0, 0.0, 10.0, 10.0]]
        {
            assert_eq!(extent(&painted(vec![clipped(empty)])), None);
        }
    }

    #[test]
    fn an_arc_goes_the_way_it_is_told() {
        // From the top to the right end of a circle of 100 about the middle.
        let quarter = |large, sweep| {
            let to = Seg::Arc { r: 100.0, large, sweep, x: 484.0, y: 384.0 };
            let line = Some(Line { width: 4.0, color: RED, cap: Cap::Butt, join: Join::Miter });
            extent(&painted(vec![Shape::Path {
                d: vec![Seg::Move(384.0, 284.0), to],
                fill: None,
                line,
                clip: None,
            }]))
        };
        assert_eq!(quarter(false, true), Some([384, 485, 282, 383]));
        assert_eq!(quarter(false, false).map(|e| [e[0], e[3]]), Some([382, 385]));
        assert_eq!(quarter(true, true), Some([382, 585, 182, 385]));
        assert_eq!(quarter(true, false), Some([282, 485, 282, 485]));
    }

    #[test]
    fn a_text_is_where_it_should_be() {
        let write = |align, spacing| {
            let run = Run {
                text: "HHHH".into(),
                font: Font::TitilliumBold,
                size: 50.0,
                color: RED,
                spacing,
                equal_digits: false,
            };
            extent(&painted(vec![Shape::Text { x: 400.0, base: 300.0, align, runs: vec![run] }]))
                .unwrap()
        };
        let [left, center, right] =
            [Align::Left, Align::Center, Align::Right].map(|a| write(a, 0.0));
        assert!(left[0] >= 400 && left[0] < 410 && right[1] < 400 && right[1] >= 390);
        assert!((center[0] + center[1]).abs_diff(799) <= 1, "{center:?}");
        // Capitals stand on the line.
        assert_eq!(left[3], 299);
        assert_eq!(write(Align::Left, 10.0)[1], left[1] + 30);
    }

    fn classic(text: &str, x: f32, base: f32) -> Pixmap {
        let run = Run {
            text: text.into(),
            font: Font::CascadiaMono,
            size: 24.0,
            color: RED,
            spacing: 0.0,
            equal_digits: false,
        };
        painted(vec![Shape::Text { x, base, align: Align::Left, runs: vec![run] }])
    }

    /// Up and down they are on whole pixels, and across on quarters.
    #[test]
    fn letters_of_classic_are_sharp_wherever_they_are() {
        let [left, right, top, bottom] = extent(&classic("H", 100.0, 200.0)).unwrap();
        assert_eq!(bottom, 199);
        let there = classic("H", 100.0, 200.0);
        for (x, base) in [(100.1, 200.0), (99.9, 199.6), (100.0, 200.4)] {
            assert!(classic("H", x, base) == there, "{x} {base}");
        }
        assert!(classic("H", 100.25, 200.0) != there);
        assert_eq!(extent(&classic("H", 101.0, 201.0)), Some([left + 1, right + 1, top + 1, bottom + 1]));
        // What is off the edge isn't painted, nor does it come in on the other side.
        assert_eq!(extent(&classic("H", -30.0, 200.0)), None);
        assert_eq!(extent(&classic("H", 100.0, -5.0)), None);
        assert_eq!(extent(&classic("H", 760.0, 200.0)).map(|e| e[1]), Some(767));
    }

    /// Half of the light is more than half of the number.
    #[test]
    fn the_edge_of_a_symbol_is_mixed_by_light() {
        let symbol = Shape::Symbol { d: boxed(100.0, 100.5, 10.0, 10.0), fill: RED };
        let pixels = painted(vec![symbol]);
        assert_eq!(extent(&pixels), Some([100, 109, 100, 110]));
        assert_eq!(at(&pixels, 105, 105), RED);
        assert_eq!([at(&pixels, 105, 100), at(&pixels, 105, 110)], [Rgb(187, 0, 0); 2]);
        let far = Shape::Symbol { d: boxed(-20.0, 760.0, 30.0, 90.0), fill: RED };
        assert_eq!(extent(&painted(vec![far])), Some([0, 9, 760, 767]));
    }

    #[test]
    fn a_scale_makes_all_of_it_larger() {
        let run = Run {
            text: "H".into(),
            font: Font::GeistMedium,
            size: 50.0,
            color: RED,
            spacing: 0.0,
            equal_digits: false,
        };
        let shapes = vec![
            Shape::Path {
                d: boxed(100.0, 100.0, 200.0, 50.0),
                fill: Some(RED),
                line: None,
                clip: Some([100.0, 100.0, 20.0, 50.0]),
            },
            Shape::Text { x: 100.0, base: 300.0, align: Align::Left, runs: vec![run] },
        ];
        let picture = Picture { ground: BLACK, shapes };
        let (one, two) = (paint(&picture, 1.0), paint(&picture, 2.0));
        assert_eq!((two.width(), two.height()), (1536, 1536));
        let (one, two) = (extent(&one).unwrap(), extent(&two).unwrap());
        assert!(one.iter().zip(two).all(|(a, b)| (a * 2).abs_diff(b) <= 2), "{one:?} {two:?}");
    }

    /// Whatever a design works out from what the game says, near or far.
    #[test]
    fn any_shape_can_be_painted() {
        let mut seed = 1u64;
        for round in 0..1_500 {
            let reach = 10f32.powi(round % 13);
            let mut any = || {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                match seed >> 58 {
                    0 => f32::NAN,
                    1 => f32::INFINITY,
                    _ => ((seed >> 33) as f32 / (1u64 << 30) as f32 - 1.0) * reach,
                }
            };
            let mut d = vec![Seg::Move(any(), any())];
            for i in 0..6 {
                d.push(match i % 3 {
                    0 => Seg::Line(any(), any()),
                    1 => Seg::Arc { r: any(), large: any() > 0.0, sweep: any() > 0.0, x: any(), y: any() },
                    _ => Seg::Line(any(), 10.0),
                });
            }
            let clip = (round % 2 == 0).then(|| [any(), any(), any(), any()]);
            let line = Line { width: any(), color: BLUE, cap: Cap::Round, join: Join::Miter };
            let radii = [any(), any(), any(), any()];
            let run = Run {
                text: "R1".into(),
                font: Font::GeistMedium,
                size: any(),
                color: RED,
                spacing: any(),
                equal_digits: false,
            };
            let symbol = Shape::Symbol { d: d.clone(), fill: RED };
            painted(vec![
                Shape::Path { d, fill: Some(RED), line: Some(line), clip },
                Shape::Rect {
                    x: any(),
                    y: any(),
                    w: any(),
                    h: any(),
                    radii,
                    fill: Some(RED),
                    line: Some((any(), BLUE)),
                },
                Shape::Text {
                    x: any(),
                    base: any(),
                    align: Align::Center,
                    runs: vec![Run { font: Font::CascadiaMono, ..run.clone() }, run],
                },
                symbol,
            ]);
        }
    }

    /// A design works places out from what the game says, so anything can turn up.
    #[test]
    fn odd_figures_do_no_harm() {
        for odd in [0.0, -1.0, 1e9, -1e9, f32::MAX, f32::INFINITY, f32::NAN] {
            let run = |size, spacing| Run {
                text: "A 1".into(),
                font: Font::GeistLight,
                size,
                color: RED,
                spacing,
                equal_digits: true,
            };
            let stamps = |size, spacing| Run { font: Font::CascadiaMono, ..run(size, spacing) };
            let line =
                |width| Some(Line { width, color: BLUE, cap: Cap::Round, join: Join::Round });
            let arc = |r, x| {
                vec![Seg::Move(9.0, 9.0), Seg::Arc { r, large: true, sweep: true, x, y: 50.0 }]
            };
            painted(vec![
                Shape::Rect {
                    x: odd,
                    y: 0.0,
                    w: 10.0,
                    h: 10.0,
                    radii: [1.0; 4],
                    fill: Some(RED),
                    line: Some((2.0, BLUE)),
                },
                Shape::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: odd,
                    h: 10.0,
                    radii: [odd; 4],
                    fill: Some(RED),
                    line: Some((odd, BLUE)),
                },
                Shape::Path { d: arc(odd, 90.0), fill: Some(RED), line: line(odd), clip: None },
                Shape::Path {
                    d: arc(10.0, odd),
                    fill: Some(RED),
                    line: line(3.0),
                    clip: Some([odd; 4]),
                },
                Shape::Path {
                    d: vec![Seg::Close, arc(10.0, 90.0)[1]],
                    fill: Some(RED),
                    line: line(3.0),
                    clip: None,
                },
                Shape::Path { d: vec![], fill: Some(RED), line: line(3.0), clip: None },
                Shape::Text {
                    x: odd,
                    base: odd,
                    align: Align::Center,
                    runs: vec![run(odd, 0.0), run(20.0, odd)],
                },
                Shape::Text {
                    x: odd,
                    base: odd,
                    align: Align::Left,
                    runs: vec![stamps(odd, 0.0), stamps(20.0, odd)],
                },
                Shape::Symbol { d: arc(odd, 90.0), fill: RED },
                Shape::Symbol { d: arc(10.0, odd), fill: RED },
                Shape::Symbol { d: vec![], fill: RED },
            ]);
        }
    }
}
