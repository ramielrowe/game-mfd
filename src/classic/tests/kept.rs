//! What the screens said when somebody last looked at them, in two files beside this one:
//! `pages.txt` has the words of every scene of the picture tool, and `labels.txt` those at
//! the buttons in many states of the ship. Whoever changes something on purpose looks at
//! the pictures and at the lines that change, and writes them anew with
//!
//! ```sh
//! KEEP=1 cargo test --lib kept
//! ```

use std::collections::BTreeMap;
use std::fmt::Write;

use super::*;
use crate::classic::draw;
use crate::modern::kept::{compare, hash, legends};

#[path = "../../../examples/pictures/classic/scenes.rs"]
mod scenes;

/// The words of a picture, a line for each row of them. Those on a fill are in brackets.
/// What isn't in the first of the four colours has the name of its own after it.
fn rows(picture: &Picture, settings: &MfdSettings) -> String {
    let class = |color: Rgb| {
        let named = [
            (ColorClass::Primary, ""),
            (ColorClass::Secondary, " (second)"),
            (ColorClass::Highlight, " (highlight)"),
            (ColorClass::Negative, " (negative)"),
        ];
        named.into_iter().find(|(class, _)| settings.color(*class) == color).map(|(_, name)| name)
    };
    let mut rows: BTreeMap<i32, Vec<(f32, String)>> = BTreeMap::new();
    for text in written(picture) {
        let fill = round_text(picture, &text).into_iter().rev().find_map(|(fill, _)| fill);
        let said = match (class(text.color), fill) {
            // Black on black is a fault, and is told as one.
            (None, Some(fill)) => format!("[{}]{}", text.text, class(fill).unwrap_or(" (lost)")),
            (None, None) => format!("{} (lost)", text.text),
            (Some(class), None) => format!("{}{class}", text.text),
            (Some(class), Some(_)) => format!("{}{class} (cut out)", text.text),
        };
        rows.entry(text.base as i32).or_default().push((text.x, said));
    }
    rows.into_values().fold(String::new(), |mut all, mut row| {
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        let words: Vec<_> = row.into_iter().map(|(_, said)| said).collect();
        writeln!(all, "  {}", words.join(" | ")).unwrap();
        all
    })
}

/// All of a picture in a number. Its measures count to a tenth of a pixel, because the
/// last digits of a sine aren't the same on every computer.
fn number(picture: &Picture) -> u64 {
    let place = |seg: &Seg| match seg {
        Seg::Move(x, y) => format!("M{x:.1} {y:.1}"),
        Seg::Line(x, y) => format!("L{x:.1} {y:.1}"),
        Seg::Arc { r, large, sweep, x, y } => format!("A{r:.1} {large} {sweep} {x:.1} {y:.1}"),
        Seg::Close => "Z".into(),
    };
    let shape = |shape: &Shape| match shape {
        Shape::Symbol { d, fill } => {
            format!("{} {fill:?}", d.iter().map(place).collect::<String>())
        }
        other => format!("{other:?}"),
    };
    hash(&picture.shapes.iter().map(shape).collect::<Vec<_>>().join("\n"))
}

#[test]
fn every_scene_says_what_was_kept() {
    let mut now = String::new();
    for scene in scenes::scenes() {
        let picture = draw(&scene.stand.seen(), &scene.settings);
        writeln!(now, "{} {:016x}", scene.name, number(&picture)).unwrap();
        now += &rows(&picture, &scene.settings);
    }
    compare("classic/tests/pages.txt", &now);
}

#[test]
fn every_label_says_what_was_kept() {
    let now = legends(|stand| {
        let picture = draw(&stand.seen(), &MfdSettings::default());
        std::array::from_fn(|slot| {
            let label = label(&picture, slot as u8)?;
            let lit = if label.lit { " (lit)" } else { "" };
            Some(format!("{}{lit}", label.text.replace('\n', " / ")))
        })
    });
    compare("classic/tests/labels.txt", &now);
}
