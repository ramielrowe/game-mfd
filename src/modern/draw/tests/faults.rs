//! What must never happen to a text, found by measuring.

use crate::canvas::{Align, Seg, Shape, drawn_width};

/// A line of text and the room that its capitals take.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub text: String,
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
}

/// How high a capital is, in parts of the size.
const CAPITAL: f64 = 0.692;

fn text(shape: &Shape) -> Option<Text> {
    let Shape::Text { x, base, align, runs } = shape else { return None };
    let (x, wide) = (f64::from(*x), f64::from(drawn_width(runs)));
    let x0 = match align {
        Align::Left => x,
        Align::Center => x - wide / 2.0,
        Align::Right => x - wide,
    };
    let size = runs.iter().map(|run| run.size).fold(0.0, f32::max);
    let (y0, y1) = (f64::from(*base) - CAPITAL * f64::from(size), f64::from(*base));
    let text: String = runs.iter().map(|run| run.text.as_str()).collect();
    (!text.trim().is_empty()).then_some(Text { text, x0, x1: x0 + wide, y0, y1 })
}

pub fn texts(shapes: &[Shape]) -> Vec<Text> {
    shapes.iter().filter_map(text).collect()
}

/// The lines of a path as short straight ones. An arc is a row of them.
fn straight(d: &[Seg]) -> Vec<[(f64, f64); 2]> {
    let (mut lines, mut at, mut start) = (Vec::new(), (0.0, 0.0), (0.0, 0.0));
    for seg in d {
        let point = |x: f32, y: f32| (f64::from(x), f64::from(y));
        match *seg {
            Seg::Move(x, y) => (at, start) = (point(x, y), point(x, y)),
            Seg::Line(x, y) => {
                lines.push([at, point(x, y)]);
                at = point(x, y);
            }
            Seg::Close => {
                lines.push([at, start]);
                at = start;
            }
            Seg::Arc { r, large, sweep, x, y } => {
                let ((x0, y0), (x1, y1), r) = (at, point(x, y), f64::from(r));
                let (dx, dy) = (x1 - x0, y1 - y0);
                let half = dx.hypot(dy) / 2.0;
                // The middle of the circle is beside the middle of the chord.
                let away = (r * r - half * half).max(0.0).sqrt() / (2.0 * half);
                let way = if large == sweep { -away } else { away };
                let (cx, cy) = ((x0 + x1) / 2.0 - dy * way, (y0 + y1) / 2.0 + dx * way);
                let turn = std::f64::consts::TAU;
                let from = (y0 - cy).atan2(x0 - cx);
                let mut by = (y1 - cy).atan2(x1 - cx) - from;
                if sweep && by <= 0.0 {
                    by += turn;
                } else if !sweep && by >= 0.0 {
                    by -= turn;
                }
                for step in 1..=16 {
                    let angle = from + by * f64::from(step) / 16.0;
                    let to = (cx + r * angle.cos(), cy + r * angle.sin());
                    lines.push([at, to]);
                    at = to;
                }
                at = (x1, y1);
            }
        }
    }
    lines
}

/// The left, top, right and bottom of all that `shape` paints.
pub fn shape_box(shape: &Shape) -> [f64; 4] {
    match shape {
        Shape::Text { .. } => {
            let it = text(shape).expect("an empty text");
            [it.x0, it.y0, it.x1, it.y1]
        }
        Shape::Rect { x, y, w, h, .. } => [*x, *y, x + w, y + h].map(f64::from),
        Shape::Symbol { .. } => unreachable!("only Classic has these"),
        Shape::Path { d, line, .. } => {
            let half = line.map_or(0.0, |line| f64::from(line.width) / 2.0);
            let mut all = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for [from, to] in straight(d) {
                // The ends are cut straight, so a line is no longer than it is.
                let (wide, high) = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
                let long = wide.hypot(high).max(0.001);
                let (px, py) = (half * high / long, half * wide / long);
                for (x, y) in [from, to] {
                    all = [
                        all[0].min(x - px),
                        all[1].min(y - py),
                        all[2].max(x + px),
                        all[3].max(y + py),
                    ];
                }
            }
            all
        }
    }
}

/// Whether the line of `frame`, a box or a path, comes nearer than `gap` to `other`.
pub fn line_meets(frame: &Shape, other: &Shape, gap: f64) -> bool {
    let [x0, y0, x1, y1] = shape_box(other);
    let near = [x0 - gap, y0 - gap, x1 + gap, y1 + gap];
    let lines = match frame {
        Shape::Path { d, .. } => straight(d),
        _ => {
            let [x0, y0, x1, y1] = shape_box(frame);
            let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
            corners.windows(2).map(|two| [two[0], two[1]]).collect()
        }
    };
    lines.into_iter().any(|line| enters(line, near))
}

/// Whether the line from `a` to `b` enters the box.
fn enters([a, b]: [(f64, f64); 2], [x0, y0, x1, y1]: [f64; 4]) -> bool {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (start, way, low, high) in [(a.0, b.0 - a.0, x0, x1), (a.1, b.1 - a.1, y0, y1)] {
        if way.abs() < 1e-9 {
            if start <= low || start >= high {
                return false;
            }
            continue;
        }
        let (one, other) = ((low - start) / way, (high - start) / way);
        (from, to) = (from.max(one.min(other)), to.min(one.max(other)));
    }
    from < to
}

/// Everything that is wrong with the texts among `shapes`, in words.
pub fn faults(shapes: &[Shape]) -> Vec<String> {
    let mut faults = Vec::new();
    let texts = texts(shapes);
    for (i, a) in texts.iter().enumerate() {
        if a.x0 < 19.0 || a.x1 > 749.0 || a.y0 < 19.0 || a.y1 > 749.0 {
            faults.push(format!("\"{}\" is off the glass", a.text));
        }
        let figure = a.text.trim_end_matches('.');
        let digits = |c: char| c.is_ascii_digit() || "+-,.".contains(c);
        if figure != a.text && figure.chars().all(digits) {
            faults.push(format!("the figure \"{}\" at {:.0},{:.0} is cut", a.text, a.x0, a.y1));
        }
        for b in &texts[i + 1..] {
            let beside = a.x1 + 3.0 <= b.x0 || b.x1 + 3.0 <= a.x0;
            let below = a.y1 + 2.0 <= b.y0 || b.y1 + 2.0 <= a.y0;
            if !beside && !below {
                faults.push(format!("\"{}\" runs into \"{}\"", a.text, b.text));
            }
        }
    }
    for shape in shapes {
        // How near a text may come to the edge, and the edge.
        let (near, lines) = match shape {
            Shape::Text { .. } => continue,
            Shape::Symbol { .. } => unreachable!("only Classic has these"),
            Shape::Rect { x, y, w, h, line, .. } => {
                let [x0, y0, x1, y1] = [*x, *y, x + w, y + h].map(f64::from);
                let near = if line.is_some() { 2.0 } else { 1.0 };
                let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
                (near, corners.windows(2).map(|two| [two[0], two[1]]).collect::<Vec<_>>())
            }
            Shape::Path { d, line, .. } => {
                let half = line.map_or(0.0, |line| f64::from(line.width) / 2.0);
                // A slanting line that comes near the corner of a text is still clear of
                // the letter, as on the compass card.
                let slants =
                    |[a, b]: &[(f64, f64); 2]| (a.0 - b.0).abs() > 1.0 && (a.1 - b.1).abs() > 1.0;
                let lines = straight(d);
                (if lines.iter().any(slants) { 0.0 } else { half + 1.0 }, lines)
            }
        };
        let (dx, dy) = (near, near);
        for it in &texts {
            let room = [it.x0 - dx, it.y0 - dy, it.x1 + dx, it.y1 + dy];
            if lines.iter().any(|line| enters(*line, room)) {
                let [x0, y0, x1, y1] = shape_box(shape).map(f64::round);
                let of = format!("the edge of {x0},{y0} to {x1},{y1}");
                faults.push(format!("\"{}\" is on {of}", it.text));
            }
        }
    }
    faults
}

#[test]
fn faults_are_found() {
    use super::super::super::look::Ink;
    use super::super::super::pen::{Pen, along, arc, figure};
    let found = |draw: &dyn Fn(&mut Pen)| {
        let mut g = Pen::new(crate::modern::Light::Standard);
        g.text(384.0, 384.0, "WORD", figure(28.0).center());
        draw(&mut g);
        faults(&g.finish().shapes).len()
    };
    assert_eq!(found(&|_| ()), 0);
    assert_eq!(found(&|g| g.text(384.0, 390.0, "WORD", figure(28.0))), 1);
    assert_eq!(found(&|g| g.text(740.0, 90.0, "WORD", figure(28.0))), 1);
    assert_eq!(found(&|g| g.text(90.0, 90.0, "1,23.", figure(28.0))), 1);
    assert_eq!(found(&|g| g.stroke(along(&[(300.0, 384.0), (500.0, 384.0)]), 2.0, Ink::Rule)), 1);
    assert_eq!(found(&|g| g.stroke(arc(384.0, 384.0, 20.0, 0.0, 90.0), 2.0, Ink::Rule)), 1);
    assert_eq!(found(&|g| g.stroke(arc(384.0, 384.0, 90.0, 0.0, 360.0), 2.0, Ink::Rule)), 0);
    assert_eq!(found(&|g| g.fill([370.0, 300.0, 90.0, 90.0], Ink::Lit)), 1);
    assert_eq!(found(&|g| g.fill([330.0, 360.0, 108.0, 48.0], Ink::Lit)), 0);
}
