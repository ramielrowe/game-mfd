//! What a script can draw with.

use std::sync::{Arc, Mutex};

use mlua::{FromLuaMulti, Lua, Table, Value};

use crate::canvas::{self, Align, Cap, Font, Join, Rgb, Run, Seg, Shape, width};

use super::host::wrong;

/// How much there may be in one picture: shapes, steps of paths, and letters in all texts.
/// Far more than any page needs.
const SHAPES: usize = 2000;
const STEPS: usize = 20_000;
const LETTERS: usize = 20_000;
/// How long it may take to paint, in microseconds. The buttons are a frame ahead of the
/// screen, and it must not be more.
const PAINTING: f32 = 100_000.0;
/// Pieces of one text.
const RUNS: usize = 200;
/// Letters in one text.
const TEXT: usize = 1000;
/// The furthest place, and the largest type.
const FAR: f32 = 10_000.0;
const LARGE: f32 = 500.0;
const SIZE: f32 = 768.0;

/// What a script has drawn so far.
#[derive(Default)]
pub struct Paper {
    shapes: Vec<Shape>,
    steps: usize,
    letters: usize,
    /// About how many microseconds it takes to paint.
    painting: f32,
    /// The last clip. Another one costs time.
    clip: Option<[f32; 4]>,
}

impl Paper {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn take(&mut self) -> Vec<Shape> {
        std::mem::take(self).shapes
    }

    fn add(&mut self, shape: Shape) -> mlua::Result<()> {
        self.painting += self.cost(&shape);
        self.steps += match &shape {
            Shape::Path { d, .. } | Shape::Symbol { d, .. } => d.len(),
            _ => 0,
        };
        self.letters += match &shape {
            Shape::Text { runs, .. } => runs.iter().map(|run| run.text.chars().count()).sum(),
            _ => 0,
        };
        self.shapes.push(shape);
        let too_many = [
            (self.shapes.len() > SHAPES, "shapes"),
            (self.steps > STEPS, "steps of paths"),
            (self.letters > LETTERS, "letters"),
            (self.painting > PAINTING, "large or complicated shapes"),
        ];
        match too_many.into_iter().find(|(is, _)| *is) {
            Some((_, what)) => Err(wrong(format!("there are too many {what} in the picture"))),
            None => Ok(()),
        }
    }
}

/// How much of the screen lies between two places across it, or down.
fn within(a: f32, b: f32) -> f32 {
    (a.max(b).min(SIZE) - a.min(b).max(0.0)).max(0.0)
}

/// Goes along a path: where each step begins and ends, and its radius, which is 0 for a line.
/// The canvas makes a circle larger that is too small to reach.
fn walk(d: &[Seg], mut each: impl FnMut([f32; 2], [f32; 2], f32)) {
    let (mut from, mut first) = ([0.0; 2], [0.0; 2]);
    for step in d {
        let (to, r) = match *step {
            Seg::Move(x, y) => {
                (from, first) = ([x, y], [x, y]);
                continue;
            }
            Seg::Line(x, y) => ([x, y], 0.0),
            Seg::Arc { x, y, r, .. } => ([x, y], r.max((x - from[0]).hypot(y - from[1]) / 2.0)),
            Seg::Close => (first, 0.0),
        };
        each(from, to, r);
        from = to;
    }
}

/// Left, top, right and bottom of a path, whose line reaches out this far.
fn edges(d: &[Seg], line: f32) -> [f32; 4] {
    let mut all = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    walk(d, |from, to, r| {
        for [x, y] in [from, to] {
            // An arc can go further out than its ends, by its width.
            let out = line + 2.0 * r;
            all = [all[0].min(x - out), all[1].min(y - out), all[2].max(x + out), all[3].max(y + out)];
        }
    });
    all
}

/// The pixels that all steps go up and down together, on the screen, and some more for each.
/// That is what costs time.
fn climbs(d: &[Seg]) -> f32 {
    let mut sum = 0.0;
    walk(d, |from, to, r| sum += 20.0 + within(from[1], to[1]).max((2.0 * r).min(SIZE)));
    sum
}

/// How long the line is, without what is far off the screen.
fn length(d: &[Seg]) -> f32 {
    let mut sum = 0.0;
    walk(d, |from, to, r| {
        let long = if r > 0.0 { 7.0 * r } else { (to[0] - from[0]).hypot(to[1] - from[1]) };
        sum += long.min(4.0 * SIZE);
    });
    sum
}

impl Paper {
    /// Measured on a computer that is a few years old, and rounded up. Only roughly, as much
    /// depends on the shape. That is why the real time counts too, see `Host::painted`.
    fn cost(&mut self, shape: &Shape) -> f32 {
        match shape {
            Shape::Rect { x, y, w, h, radii, .. } => {
                let area = within(*x, x + w) * within(*y, y + h);
                60.0 + area * if radii.iter().any(|r| *r > 0.0) { 0.002 } else { 0.0005 }
            }
            Shape::Path { d, fill, line, clip } => {
                let clips = clip.is_some() && *clip != self.clip;
                self.clip = clip.or(self.clip);
                let area = |out| {
                    let [mut x0, mut y0, mut x1, mut y1] = edges(d, out);
                    if let Some([x, y, w, h]) = *clip {
                        (x0, y0, x1, y1) = (x0.max(x), y0.max(y), x1.min(x + w), y1.min(y + h));
                    }
                    if x0 < x1 && y0 < y1 { within(x0, x1) * within(y0, y1) } else { 0.0 }
                };
                // A clip is looked up for each pixel.
                let pixel = if clip.is_some() { 0.012 } else { 0.001 };
                let mut sum = if clips { 200.0 } else { 0.0 };
                if fill.is_some() {
                    sum += 0.03 * climbs(d) + pixel * area(0.0);
                }
                if let Some(line) = line {
                    // Each step has two sides, and a corner as wide as the line.
                    let corners = d.len() as f32 * 2.0 * line.width.min(SIZE);
                    sum += 0.09 * (climbs(d) + corners);
                    sum += pixel * area(line.width).min(length(d) * line.width);
                }
                sum
            }
            Shape::Symbol { d, .. } => {
                let [x0, y0, x1, y1] = edges(d, 0.0);
                0.08 * climbs(d) + 0.07 * within(x0, x1) * within(y0, y1)
            }
            Shape::Text { runs, .. } => {
                // Large letters are drawn anew each time.
                let letter = |size: f32| 2.0 + 0.5 * size + 4.0 * (size - 40.0).max(0.0);
                runs.iter().map(|run| run.text.chars().count() as f32 * letter(run.size)).sum()
            }
        }
    }
}

/// A place or a size that is a number, and not beyond all measure.
fn sane(n: f32) -> mlua::Result<f32> {
    if n.is_finite() && n.abs() <= FAR { Ok(n) } else { Err(wrong(format!("{n} is no place on the screen"))) }
}

fn some(n: Option<f32>) -> mlua::Result<Option<f32>> {
    n.map(sane).transpose()
}

/// The width of a line, or a length.
fn long(n: f32) -> mlua::Result<f32> {
    if (0.0..=FAR).contains(&n) { Ok(n) } else { Err(wrong(format!("{n} is no size"))) }
}

fn type_size(n: f32) -> mlua::Result<f32> {
    if n > 0.0 && n <= LARGE { Ok(n) } else { Err(wrong(format!("{n} is no size for letters"))) }
}

fn short(text: String) -> mlua::Result<String> {
    // Letters have at most four bytes each.
    if text.len() > 4 * TEXT || text.chars().count() > TEXT {
        return Err(wrong(format!("a text can have {TEXT} letters")));
    }
    Ok(text)
}

pub fn color(c: u32) -> mlua::Result<Rgb> {
    if c <= 0xff_ffff { Ok(Rgb::hex(c)) } else { Err(wrong(format!("{c:#x} is no colour like 0xffffff"))) }
}

/// One step of a path.
fn step(s: &Table) -> mlua::Result<Seg> {
    let n = |i: i32| sane(s.raw_get::<f32>(i)?);
    Ok(match s.raw_get::<String>(1)?.as_str() {
        "move" => Seg::Move(n(2)?, n(3)?),
        "line" => Seg::Line(n(2)?, n(3)?),
        "arc" => Seg::Arc {
            x: n(2)?,
            y: n(3)?,
            r: long(n(4)?)?,
            sweep: s.raw_get::<Option<bool>>(5)?.unwrap_or(false),
            large: s.raw_get::<Option<bool>>(6)?.unwrap_or(false),
        },
        "close" => Seg::Close,
        other => return Err(wrong(format!("a path has no {other}"))),
    })
}

/// The steps are read one by one, so that too many are known before they take room.
fn steps(steps: &Table) -> mlua::Result<Vec<Seg>> {
    let count = steps.raw_len();
    if count > STEPS {
        return Err(wrong("there are too many steps in the path"));
    }
    (1..=count).map(|i| step(&steps.raw_get(i)?)).collect()
}

fn font(name: Option<&str>) -> mlua::Result<Font> {
    Ok(match name {
        None | Some("cascadia mono") => Font::CascadiaMono,
        Some("titillium semibold") => Font::TitilliumSemiBold,
        Some("titillium bold") => Font::TitilliumBold,
        Some("geist light") => Font::GeistLight,
        Some("geist regular") => Font::GeistRegular,
        Some("geist medium") => Font::GeistMedium,
        Some("geist semibold") => Font::GeistSemiBold,
        Some(other) => return Err(wrong(format!("there is no font {other}"))),
    })
}

fn run(run: &Table) -> mlua::Result<Run> {
    Ok(Run {
        text: short(run.raw_get("text")?)?,
        font: font(run.raw_get::<Option<String>>("font")?.as_deref())?,
        size: type_size(run.raw_get("size")?)?,
        color: color(run.raw_get("color")?)?,
        spacing: some(run.raw_get("spacing")?)?.unwrap_or(0.0),
        equal_digits: run.raw_get::<Option<bool>>("steady")?.unwrap_or(false),
    })
}

/// `x, y, w, h, fill, width of the line, its colour, radii`.
type Rect = (f32, f32, f32, f32, Option<u32>, Option<f32>, Option<u32>, Option<Value>);
/// `steps, fill, width of the line, its colour, clip, its ends`. The ends are `round`,
/// `flat`, or `sharp`, which has sharp corners too.
type Path = (Table, Option<u32>, Option<f32>, Option<u32>, Option<[f32; 4]>, Option<String>);

fn rect((x, y, w, h, fill, wide, line, radii): Rect) -> mlua::Result<Shape> {
    let line = match wide.zip(line) {
        Some((wide, line)) => Some((long(wide)?, color(line)?)),
        None => None,
    };
    let radii = match radii {
        None => [0.0; 4],
        Some(Value::Table(t)) => [t.raw_get(1)?, t.raw_get(2)?, t.raw_get(3)?, t.raw_get(4)?],
        Some(Value::Integer(r)) => [r as f32; 4],
        Some(Value::Number(r)) => [r as f32; 4],
        Some(other) => return Err(wrong(format!("{} is no radius", other.type_name()))),
    };
    for r in radii {
        long(r)?;
    }
    let fill = fill.map(color).transpose()?;
    Ok(Shape::Rect { x: sane(x)?, y: sane(y)?, w: long(w)?, h: long(h)?, radii, fill, line })
}

fn path((d, fill, wide, line, clip, ends): Path) -> mlua::Result<Shape> {
    let (cap, join) = match ends.as_deref() {
        None | Some("round") => (Cap::Round, Join::Round),
        Some("flat") => (Cap::Butt, Join::Round),
        Some("sharp") => (Cap::Butt, Join::Miter),
        Some(other) => return Err(wrong(format!("a line can't end {other}"))),
    };
    let line = match wide.zip(line) {
        Some((wide, line)) => Some(canvas::Line {
            width: long(wide)?,
            color: color(line)?,
            cap,
            join,
        }),
        None => None,
    };
    if let Some([x, y, w, h]) = clip {
        (sane(x)?, sane(y)?, long(w)?, long(h)?);
    }
    Ok(Shape::Path { d: steps(&d)?, fill: fill.map(color).transpose()?, line, clip })
}

fn text((x, base, align, runs): (f32, f32, String, Table)) -> mlua::Result<Shape> {
    let count = runs.raw_len();
    if count > RUNS {
        return Err(wrong(format!("a text can have {RUNS} pieces")));
    }
    let align = match align.as_str() {
        "left" => Align::Left,
        "center" => Align::Center,
        "right" => Align::Right,
        other => return Err(wrong(format!("a text can't be {other}"))),
    };
    let runs = (1..=count).map(|i| run(&runs.raw_get(i)?)).collect::<mlua::Result<_>>()?;
    Ok(Shape::Text { x: sane(x)?, base: sane(base)?, align, runs })
}

/// The pen, and the paper that it draws on.
pub fn pen(lua: &Lua) -> mlua::Result<(Table, Arc<Mutex<Paper>>)> {
    let paper = Arc::new(Mutex::new(Paper::default()));
    let pen = lua.create_table()?;
    // The shape is made before the paper is taken: reading a table can run a script, which
    // may draw too.
    let on = |shape: fn(Lua, mlua::MultiValue) -> mlua::Result<Shape>| {
        let paper = paper.clone();
        lua.create_function(move |lua, all| {
            let shape = shape(lua.clone(), all)?;
            paper.lock().unwrap().add(shape)
        })
    };
    pen.set("rect", on(|lua, all| rect(FromLuaMulti::from_lua_multi(all, &lua)?))?)?;
    pen.set("path", on(|lua, all| path(FromLuaMulti::from_lua_multi(all, &lua)?))?)?;
    // A filled shape beside letters of Cascadia Mono, with an edge like theirs.
    pen.set("symbol", on(|lua, all| {
        let (d, fill): (Table, u32) = FromLuaMulti::from_lua_multi(all, &lua)?;
        Ok(Shape::Symbol { d: steps(&d)?, fill: color(fill)? })
    })?)?;
    // One line of pieces, each with its own type and colour.
    pen.set("text", on(|lua, all| text(FromLuaMulti::from_lua_multi(all, &lua)?))?)?;

    pen.set("baseline", lua.create_function(|_, (name, size, top, height): (String, f32, f32, f32)| {
        Ok(canvas::baseline(font(Some(&name))?, type_size(size)?, sane(top)?, sane(height)?))
    })?)?;
    pen.set("width", lua.create_function(|_, (text, size, name): (String, f32, Option<String>)| {
        // Letters are also measured at a size of 1000, for figures that don't round.
        Ok(width(&short(text)?, font(name.as_deref())?, long(size)?))
    })?)?;
    // Those of Luau know only the letters of English.
    pen.set("upper", lua.create_function(|_, text: String| Ok(text.to_uppercase()))?)?;
    pen.set("lower", lua.create_function(|_, text: String| Ok(text.to_lowercase()))?)?;
    pen.set_readonly(true);
    Ok((pen, paper))
}
