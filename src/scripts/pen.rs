//! What a script can draw with.

use std::sync::{Arc, Mutex};

use mlua::{Lua, Table, Value};

use crate::canvas::{self, Align, Cap, Font, Join, Rgb, Run, Seg, Shape, width};

use super::host::wrong;

/// How much there may be in one picture: shapes, steps of paths, letters in all texts, and
/// how often the whole screen may be painted over. Far more than any page needs.
const SHAPES: usize = 2000;
const STEPS: usize = 20_000;
const LETTERS: usize = 20_000;
const SCREENS: f32 = 30.0;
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
    painted: f32,
}

impl Paper {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn take(&mut self) -> Vec<Shape> {
        std::mem::take(self).shapes
    }

    fn add(&mut self, shape: Shape) -> mlua::Result<()> {
        let box_of = |[x0, y0, x1, y1]: [f32; 4]| {
            (x1.min(SIZE) - x0.max(0.0)).max(0.0) * (y1.min(SIZE) - y0.max(0.0)).max(0.0)
        };
        self.painted += match &shape {
            Shape::Rect { x, y, w, h, .. } => box_of([*x, *y, x + w, y + h]),
            Shape::Path { d, line, clip, .. } => {
                let (wide, all) = (line.map_or(0.0, |line| line.width), edges(d));
                let clip = clip.map_or([0.0, 0.0, SIZE, SIZE], |[x, y, w, h]| [x, y, x + w, y + h]);
                let out = [all[0] - wide, all[1] - wide, all[2] + wide, all[3] + wide];
                box_of([out[0].max(clip[0]), out[1].max(clip[1]), out[2].min(clip[2]), out[3].min(clip[3])])
            }
            Shape::Symbol { d, .. } => box_of(edges(d)),
            // The letters are counted.
            Shape::Text { .. } => 0.0,
        };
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
            (self.painted > SCREENS * SIZE * SIZE, "large shapes on top of each other"),
        ];
        match too_many.into_iter().find(|(is, _)| *is) {
            Some((_, what)) => Err(wrong(format!("there are too many {what} in the picture"))),
            None => Ok(()),
        }
    }
}

/// Left, top, right and bottom. An arc can go further out than its ends, by its width.
fn edges(d: &[Seg]) -> [f32; 4] {
    let mut all = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for step in d {
        let (x, y, out) = match *step {
            Seg::Move(x, y) | Seg::Line(x, y) => (x, y, 0.0),
            Seg::Arc { x, y, r, .. } => (x, y, 2.0 * r),
            Seg::Close => continue,
        };
        all = [all[0].min(x - out), all[1].min(y - out), all[2].max(x + out), all[3].max(y + out)];
    }
    all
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
        Some("geist light") => Font::GeistLight,
        Some("geist regular") => Font::GeistRegular,
        Some("geist medium") => Font::GeistMedium,
        Some("geist semibold") => Font::GeistSemiBold,
        Some(other) => return Err(wrong(format!("there is no font {other}"))),
    })
}

fn run(run: &Table) -> mlua::Result<Run> {
    Ok(Run {
        text: short(run.get("text")?)?,
        font: font(run.get::<Option<String>>("font")?.as_deref())?,
        size: type_size(run.get("size")?)?,
        color: color(run.get("color")?)?,
        spacing: some(run.get("spacing")?)?.unwrap_or(0.0),
        equal_digits: run.get::<Option<bool>>("steady")?.unwrap_or(false),
    })
}

/// `x, y, w, h, fill, width of the line, its colour, radii`.
type Rect = (f32, f32, f32, f32, Option<u32>, Option<f32>, Option<u32>, Option<Value>);
/// `steps, fill, width of the line, its colour, clip, its ends`. The ends are `round` or
/// `flat`.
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
    let cap = match ends.as_deref() {
        None | Some("round") => Cap::Round,
        Some("flat") => Cap::Butt,
        Some(other) => return Err(wrong(format!("a line can't end {other}"))),
    };
    let line = match wide.zip(line) {
        Some((wide, line)) => Some(canvas::Line {
            width: long(wide)?,
            color: color(line)?,
            cap,
            join: Join::Round,
        }),
        None => None,
    };
    if let Some([x, y, w, h]) = clip {
        (sane(x)?, sane(y)?, long(w)?, long(h)?);
    }
    Ok(Shape::Path { d: steps(&d)?, fill: fill.map(color).transpose()?, line, clip })
}

fn text((x, base, align, runs): (f32, f32, String, Vec<Table>)) -> mlua::Result<Shape> {
    let align = match align.as_str() {
        "left" => Align::Left,
        "center" => Align::Center,
        "right" => Align::Right,
        other => return Err(wrong(format!("a text can't be {other}"))),
    };
    let runs = runs.iter().map(run).collect::<mlua::Result<_>>()?;
    Ok(Shape::Text { x: sane(x)?, base: sane(base)?, align, runs })
}

/// The pen, and the paper that it draws on.
pub fn pen(lua: &Lua) -> mlua::Result<(Table, Arc<Mutex<Paper>>)> {
    let paper = Arc::new(Mutex::new(Paper::default()));
    let pen = lua.create_table()?;
    let to = paper.clone();
    pen.set("rect", lua.create_function(move |_, all: Rect| to.lock().unwrap().add(rect(all)?))?)?;
    let to = paper.clone();
    pen.set("path", lua.create_function(move |_, all: Path| to.lock().unwrap().add(path(all)?))?)?;
    // A filled shape beside letters of Cascadia Mono, with an edge like theirs.
    let to = paper.clone();
    pen.set("symbol", lua.create_function(move |_, (d, fill): (Table, u32)| {
        to.lock().unwrap().add(Shape::Symbol { d: steps(&d)?, fill: color(fill)? })
    })?)?;
    // One line of pieces, each with its own type and colour.
    let to = paper.clone();
    pen.set("text", lua.create_function(move |_, all| to.lock().unwrap().add(text(all)?))?)?;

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
