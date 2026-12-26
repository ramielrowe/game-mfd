//! The page of the app itself, for all designs: which of them there are, what is wrong with
//! the scripts of the one that is on, and the way to close the app.

use crate::buttons::AppKey;
use crate::design::Design;
use crate::seen::Seen;

use super::readout::Line;

/// How many letters go beside a button, and how many lines.
const LETTERS: usize = 10;
const LINES: usize = 3;
/// How many letters there is room for between the buttons.
const MIDDLE: usize = 24;
/// How many lines there are for what is wrong.
const ROOM: usize = 12;

/// The words of a button, and whether it is on. `None` leaves its place blank.
pub fn label(seen: &Seen, key: AppKey) -> Option<(String, bool)> {
    let (names, on) = seen.scripts.names(seen.design);
    Some(match key {
        AppKey::Design(place) => (beside(names.get(place)?), place == on),
        AppKey::Back => ("BACK".into(), false),
        // Once it is done there is nothing more to forget.
        AppKey::Forget => {
            let kept = seen.memory.get(seen.scripts.which(seen.design));
            kept.iter().next()?;
            ("FORGET".into(), false)
        }
        AppKey::Close => ("EXIT".into(), false),
    })
}

/// The name in short lines.
fn beside(name: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for word in name.to_uppercase().split_whitespace() {
        let letters: Vec<char> = word.chars().collect();
        for part in letters.chunks(LETTERS) {
            let part: String = part.iter().collect();
            let fits = |line: &&mut String| line.chars().count() + 1 + part.chars().count() <= LETTERS;
            match lines.last_mut().filter(fits) {
                Some(line) => *line += &format!(" {part}"),
                None => lines.push(part),
            }
        }
    }
    lines.truncate(LINES);
    lines.join("\n")
}

pub fn lines(seen: &Seen) -> Vec<Line> {
    let (names, on) = seen.scripts.names(seen.design);
    let name = names.get(on).copied().unwrap_or(Design::default().name());
    let mut lines = vec![
        Line::text(format!("GAME MFD {}", env!("CARGO_PKG_VERSION"))),
        Line::Gap,
        Line::inverse(name.to_uppercase()),
    ];
    let wrongs = seen.scripts.wrongs(seen.design);
    let mut room = ROOM;
    for (i, wrong) in wrongs.iter().enumerate() {
        let left = wrongs.len() - i;
        if room < 2 {
            lines.push(Line::text(format!("AND {left} MORE")));
            break;
        }
        // Each gets some lines, and the last one all that are left.
        let said = Line::wrapped_to(MIDDLE, wrong, if left == 1 { room } else { room.min(4) });
        room = room.saturating_sub(said.len());
        lines.push(Line::Gap);
        lines.extend(said);
    }
    lines
}
