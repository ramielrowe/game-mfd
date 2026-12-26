//! The middle of a page: the lines of the status, what is said during a hold, and the
//! prices in columns. And the warning lights, which are on every page.

use std::time::Duration;

use crate::canvas::Rgb;
use crate::input::{HoldPrompt, HoldStage};
use crate::ship::{ALERTS, Warning};
use crate::telemetry::Outcome;

use super::dials::{COMPASS_HEIGHT, GAUGE, compass, gauge};
use super::layout::UI_AREA;
use super::pen::{BLACK, CHAR, INSIDE, Pen, TEXT_HEIGHT, big_width, text_width};
use super::prompts;
use super::readout::{Line, MAX_CHARS};
use super::settings::ColorClass;
use super::trade_text::{ANSWER_TOP, Answer, ROW as SHEET_ROW, Row, Sheet};

/// From one line of text to the next. Comfortably more than its letters need.
pub const ROW: f32 = 30.0;

/// The column that status text goes in, clear of the labels on all four sides. It is
/// below the labels at the top, and ends at the alerts.
const LEFT: f32 = INSIDE + (UI_AREA - WIDTH) / 2.0;
const WIDTH: f32 = MAX_CHARS as f32 * CHAR;
const TOP: f32 = INSIDE + 100.0;
const HEIGHT: f32 = ALERTS_TOP - TOP;

/// Width of a warning light on the panel, with room for OFF after its name.
const LIGHT_WIDTH: f32 = 120.0;
const LIGHT_HEIGHT: f32 = ROW + 2.0;
const LIGHTS_IN_ROW: usize = 3;
const LIGHTS_GAP: f32 = 10.0;
/// Space above and below a row of them.
const LIGHTS_MARGIN: f32 = 4.0;

/// Top of the alerts, between the last line of a sheet and the format row.
pub(super) const ALERTS_TOP: f32 = INSIDE + 640.0;
/// Width of one, and the space between two. Together they end before the last
/// button of the bottom row, whose label can have a second line at their height.
pub(super) const ALERT_WIDTH: f32 = 74.0;
pub(super) const ALERTS_GAP: f32 = 6.0;
const ALERTS_LEFT: f32 = 187.0;

/// The bar that fills during a hold, and the space above and below it.
const BAR_HEIGHT: f32 = 18.0;
const BAR_MARGIN: f32 = 6.0;

/// How far the fill of a selected line reaches past its text on either side, and the box
/// of the answer past the columns.
const FILL_MARGIN: f32 = 4.0;
/// From the edge of that box to its texts, and the least between two of them.
const BOX_MARGIN: f32 = 14.0;
const BOX_GAP: f32 = 20.0;

/// How long a flashing light is lit, and then unlit: two flashes a second. More
/// than three can be harmful to people with photosensitive epilepsy.
const FLASH_HALF: Duration = Duration::from_millis(250);

/// Whether what flashes is lit at `now`, all in step.
pub fn flash_lit(now: Duration) -> bool {
    (now.as_millis() / FLASH_HALF.as_millis()).is_multiple_of(2)
}

/// What stands in the column, from the top down.
enum Part<'a> {
    Line(&'a Line),
    /// Three lights next to each other, or fewer.
    Lights(&'a [(&'static str, Warning)]),
    /// How much of a hold is over, from 0 to 1.
    Bar(f32),
}

impl Part<'_> {
    /// How high it is, and how low it can be made if there isn't room for everything.
    fn height(&self) -> (f32, f32) {
        let fixed = |height| (height, height);
        match self {
            Part::Bar(_) => fixed(BAR_HEIGHT + 2.0 * BAR_MARGIN),
            Part::Lights(_) => fixed(LIGHT_HEIGHT + 2.0 * LIGHTS_MARGIN),
            Part::Line(line) => match line {
                Line::Gap => (ROW / 2.0, 0.0),
                Line::Fill | Line::Warnings(_) => fixed(0.0),
                Line::Gauges(gauges) if gauges.is_empty() => fixed(0.0),
                Line::Gauges(_) => fixed(GAUGE + ROW),
                Line::Compass { .. } => fixed(COMPASS_HEIGHT),
                Line::Flanked { .. } => fixed(LIGHT_HEIGHT + 2.0 * LIGHTS_MARGIN),
                Line::Text { .. } | Line::Pair { .. } => (ROW, TEXT_HEIGHT),
            },
        }
    }
}

/// How high each part is made. If they are higher than the column together, each that can
/// gives up as large a part of its height as the others, down to its lowest.
fn heights(parts: &[Part]) -> Vec<f32> {
    let limits: Vec<_> = parts.iter().map(Part::height).collect();
    let mut heights: Vec<_> = limits.iter().map(|(height, _)| *height).collect();
    let mut gives: Vec<_> = limits.iter().map(|(height, lowest)| height > lowest).collect();
    loop {
        let of = |giving: bool| {
            let those = heights.iter().zip(&gives).filter(move |(_, gives)| **gives == giving);
            those.map(|(height, _)| height).sum::<f32>()
        };
        let (kept, given) = (of(false), of(true));
        if given == 0.0 || kept + given <= HEIGHT {
            return heights;
        }
        let share = ((HEIGHT - kept) / given).max(0.0);
        let mut low = false;
        for (i, (height, lowest)) in limits.iter().enumerate().filter(|(i, _)| gives[*i]) {
            if height * share < *lowest {
                (heights[i], low) = (*lowest, true);
            }
        }
        if !low {
            let shares = heights.iter().zip(&gives).map(|(h, gives)| if *gives { h * share } else { *h });
            return shares.collect();
        }
        for (i, (_, lowest)) in limits.iter().enumerate() {
            gives[i] &= heights[i] > *lowest;
        }
    }
}

fn parts(lines: &[Line]) -> Vec<Part<'_>> {
    let mut parts = Vec::new();
    for line in lines {
        match line {
            Line::Warnings(lights) => parts.extend(lights.chunks(LIGHTS_IN_ROW).map(Part::Lights)),
            line => parts.push(Part::Line(line)),
        }
    }
    parts
}

/// The lines of a page, in the middle of the column, or at its top if one of them fills
/// the rest.
pub fn lines(g: &mut Pen, lines: &[Line], lit: bool) {
    column(g, &parts(lines), lit);
}

fn column(g: &mut Pen, parts: &[Part], lit: bool) {
    let heights = heights(parts);
    let left = HEIGHT - heights.iter().sum::<f32>();
    let fills = parts.iter().any(|part| matches!(part, Part::Line(Line::Fill)));
    // What is too much sticks out as far at the top as at the bottom.
    let mut y = if fills && left > 0.0 { 0.0 } else { left / 2.0 };
    for (part, height) in parts.iter().zip(heights) {
        let (top, end) = (y.round(), (y + height).round());
        draw(g, TOP + top, end - top, part, lit);
        y += height;
    }
}

/// The whole pixel that is `x` from the left edge of the column, which begins on one too.
fn at(x: f32) -> f32 {
    LEFT.round() + x.round()
}

/// Where something of this width begins that is in the middle of the column.
fn middle(width: f32) -> f32 {
    at((WIDTH - width) / 2.0)
}

/// Where a text begins that ends at the right edge of the column.
fn right(text: &str) -> f32 {
    at(WIDTH - text_width(text))
}

fn draw(g: &mut Pen, y: f32, height: f32, part: &Part, lit: bool) {
    let primary = g.primary();
    let line = match part {
        Part::Line(line) => line,
        Part::Lights(lights) => {
            let count = lights.len() as f32;
            let left = (WIDTH - count * LIGHT_WIDTH - (count - 1.0) * LIGHTS_GAP) / 2.0;
            for (i, (name, warning)) in lights.iter().enumerate() {
                let x = at(left + i as f32 * (LIGHT_WIDTH + LIGHTS_GAP));
                light(g, x, y + LIGHTS_MARGIN, LIGHT_WIDTH, name, *warning, lit);
            }
            return;
        }
        Part::Bar(done) => return bar(g, y + BAR_MARGIN, *done, primary),
    };
    match line {
        Line::Gap | Line::Fill | Line::Warnings(_) => {}
        Line::Text { text, inverse } => {
            g.in_row(middle(text_width(text)), y, height, text, *inverse, primary);
        }
        Line::Pair { name, value, unit, inverse_name } => {
            g.in_row(at(0.0), y, height, name, *inverse_name, primary);
            let wide = text_width(value) + text_width(unit);
            let x = at(WIDTH - wide);
            g.text(x, y, value, primary);
            g.text(x + text_width(value), y, unit, g.color(ColorClass::Secondary));
        }
        Line::Gauges(gauges) => {
            // As much space between two of them as at the ends.
            let count = gauges.len() as f32;
            let gap = (WIDTH - count * GAUGE) / (count + 1.0);
            for (i, it) in gauges.iter().enumerate() {
                gauge(g, at(gap + i as f32 * (GAUGE + gap)), y, it);
            }
        }
        Line::Compass { heading, corners } => {
            compass(g, (at(0.0), y, WIDTH), *heading, corners, primary);
        }
        Line::Flanked { left, light: it, right: beside } => {
            let y = y + LIGHTS_MARGIN;
            g.text(at(0.0), y, left, primary);
            g.text(right(beside), y, beside, primary);
            // In the middle, however long the words are.
            if let Some((name, warning)) = it {
                light(g, middle(LIGHT_WIDTH), y, LIGHT_WIDTH, name, *warning, lit);
            }
        }
    }
}

/// An outlined bar, filled from the left.
fn bar(g: &mut Pen, y: f32, done: f32, color: Rgb) {
    let (left, right) = (LEFT.round(), (LEFT + WIDTH).round());
    g.outlined([left, y, right - left, BAR_HEIGHT], None, color);
    let inside = left + 1.0;
    let end = (LEFT + 1.0 + done * (WIDTH - 2.0)).round();
    if end > inside {
        g.filled([inside, y + 1.0, end - inside, BAR_HEIGHT - 2.0], color);
    }
}

/// One warning light: outlined when normal, coloured by severity, filled when
/// major, and with OFF after its name when the system has no power. What flashes
/// is the fill of a major light, and the outline of a minor one.
fn light(g: &mut Pen, x: f32, y: f32, width: f32, name: &str, warning: Warning, lit: bool) {
    let (minor, major) = (g.color(ColorClass::Highlight), g.color(ColorClass::Negative));
    let primary = g.primary();
    let (fill, border, color) = match warning {
        Warning::Nominal => (None, Some(primary), primary),
        Warning::Off => (None, None, primary),
        Warning::MinorFlashing if !lit => (None, None, minor),
        Warning::Minor | Warning::MinorFlashing => (None, Some(minor), minor),
        Warning::MajorFlashing if !lit => (None, Some(major), major),
        Warning::Major | Warning::MajorFlashing => (Some(major), Some(major), BLACK),
    };
    g.framed([x, y, width, LIGHT_HEIGHT], fill, border);
    let text = if warning == Warning::Off { format!("{name} OFF") } else { name.to_string() };
    let left = 1.0 + ((width - 2.0 - text_width(&text)) / 2.0).round();
    g.text(x + left, y + 1.0, &text, color);
}

/// Where a warning on every page is, if it is one of those.
fn alert_place(name: &str) -> Option<f32> {
    let i = ALERTS.into_iter().position(|place| place == name)?;
    Some(ALERTS_LEFT + i as f32 * (ALERT_WIDTH + ALERTS_GAP))
}

/// Clears the places of these warnings, whatever a script has drawn there.
pub fn blank_alerts(g: &mut Pen, alerts: &[(&'static str, Warning)]) {
    for x in alerts.iter().filter_map(|(name, _)| alert_place(name)) {
        g.framed([x, ALERTS_TOP, ALERT_WIDTH, LIGHT_HEIGHT], Some(BLACK), None);
    }
}

/// The warnings shown on every page, each in a place of its own, so that none
/// moves when another comes or goes.
pub fn alerts(g: &mut Pen, alerts: &[(&'static str, Warning)], lit: bool) {
    for (name, warning) in alerts {
        let Some(x) = alert_place(name) else { continue };
        light(g, x, ALERTS_TOP, ALERT_WIDTH, name, *warning, lit);
    }
}

/// Clears the middle for [`prompt`], whatever a script has drawn there. It is as wide as what
/// is said there, as some labels reach into the column. Only the bar takes all of it.
pub fn blank(g: &mut Pen, stage: HoldStage) {
    let wide = 20.0 * CHAR;
    g.framed([middle(wide), TOP, wide, HEIGHT], Some(BLACK), None);
    if stage == HoldStage::Holding {
        let middle = TOP + HEIGHT / 2.0;
        g.framed([LEFT, middle - 2.0 * BAR_HEIGHT, WIDTH, 4.0 * BAR_HEIGHT], Some(BLACK), None);
    }
}

/// What takes over the middle while a button is held.
pub fn prompt(g: &mut Pen, prompt: &HoldPrompt, now: Duration) {
    let words = prompts::words(prompt.what);
    let head = [Line::text(words.heading), Line::inverse(words.title), Line::Gap];
    let mut below = Vec::new();
    let mut bar = None;
    match prompt.stage {
        HoldStage::Holding => {
            let held = now.saturating_sub(prompt.since);
            bar = Some(Part::Bar(held.div_duration_f32(prompt.hold).min(1.0)));
            let late = prompt.tap.is_some() && !prompt.can_tap(now);
            below = vec![Line::text("LET GO TO"), Line::text(if late { "CANCEL" } else { words.let_go })];
        }
        // Let go early: gone again as soon as that is confirmed.
        HoldStage::Due { at } if at < prompt.since + prompt.hold => {}
        HoldStage::Due { .. } => below = vec![Line::text("STAND BY")],
        HoldStage::Ended { outcome, .. } => {
            // REL is the F-16's word for "a release signal was sent".
            let (word, detail) = match outcome {
                Outcome::Accepted => ("REL", "COMMAND SENT"),
                Outcome::Cancelled => ("CANCELLED", ""),
                Outcome::NotConnected => ("NOT SENT", "NO CONNECTION"),
                Outcome::TooSoon => ("NOT SENT", "TOO SOON"),
                Outcome::Refused => ("NOT SENT", "GAME REFUSED"),
                Outcome::NoAnswer => ("NO ANSWER", "MAY HAVE BEEN SENT"),
            };
            below = vec![Line::text(word), Line::text(detail)];
        }
    }
    let all: Vec<_> = parts(&head).into_iter().chain(bar).chain(parts(&below)).collect();
    column(g, &all, true);
}

/// The answer in its box, from `x` on.
fn answer(g: &mut Pen, x: f32, width: f32, answer: &Answer) {
    let primary = g.primary();
    let top = INSIDE + ANSWER_TOP;
    g.boxed([x, top, width, answer.height()], primary);
    let (left, right) = (x + BOX_MARGIN, x + width - BOX_MARGIN);

    // The name and the figure stand on one line. Beside a long name the figure is only as
    // large as that. If that isn't enough, the name is cut.
    let line = top + 19.0;
    let mut room = right - left;
    if let Some(figure) = &answer.figure {
        if text_width(&answer.name) + BOX_GAP + big_width(figure) <= room {
            g.big(right, line, figure, primary);
        } else {
            room -= BOX_GAP + text_width(figure);
            g.text((right - text_width(figure)).round(), line, figure, primary);
        }
    }
    let name: String = answer.name.chars().take((room / CHAR) as usize).collect();
    g.text(left, line, name.trim_end(), primary);

    for (i, line) in answer.lines.iter().enumerate() {
        let top = INSIDE + Answer::line_top(i);
        g.text(left, top, line.word, primary);
        let column = if line.word.is_empty() { 0 } else { Answer::PLACES };
        g.text((left + column as f32 * CHAR).round(), top, &line.text, primary);
        g.text((right - text_width(&line.right)).round(), top, &line.right, g.color(line.color));
    }
}

/// Draws text in columns straight onto the page. Every cell is placed by its
/// column, so nothing can push the rest of a line aside.
pub fn sheet(g: &mut Pen, sheet: &Sheet) {
    let left = INSIDE + (sheet.left - FILL_MARGIN).round();
    if let Some(it) = &sheet.answer {
        answer(g, left, (sheet.width as f32 * CHAR + 2.0 * FILL_MARGIN).round(), it);
    }
    for Row { top, cells, filled } in &sheet.rows {
        let top = INSIDE + top;
        if let Some(chars) = filled {
            let width = (*chars as f32 * CHAR + 2.0 * FILL_MARGIN).round();
            g.filled([left, top, width, SHEET_ROW], g.primary());
        }
        for cell in cells {
            // What needs attention keeps its colour, cut out of the fill.
            let cut_out = filled.is_some() && cell.color != ColorClass::Primary;
            let color = if filled.is_some() && !cut_out { BLACK } else { g.color(cell.color) };
            // Padding on the left isn't part of what to cut out.
            let text = cell.text.trim_start();
            let column = cell.column + cell.text.chars().count() - text.chars().count();
            let x = left + (FILL_MARGIN + column as f32 * CHAR).round();
            if cut_out {
                g.filled([x, top, text_width(text), SHEET_ROW], BLACK);
            }
            g.text(x, top, text, color);
        }
    }
    if let Some(why) = sheet.empty {
        lines(g, &[Line::text(why)], true);
    }
}

#[cfg(test)]
mod tests {
    use super::super::trade_text::LAST;
    use super::*;

    #[test]
    fn a_sheet_ends_above_the_alerts() {
        let bottom = INSIDE + LAST + SHEET_ROW;
        assert!(ALERTS_TOP >= bottom, "{bottom}");
    }

    /// Three to a row, inside the middle of the page.
    #[test]
    fn a_row_of_lights_fits() {
        let gaps = (LIGHTS_IN_ROW - 1) as f32 * LIGHTS_GAP;
        let width = LIGHTS_IN_ROW as f32 * LIGHT_WIDTH + gaps;
        assert!(width <= WIDTH, "{width}");
    }

    #[test]
    fn a_column_without_room_gives_up_its_gaps_first() {
        let made = |lines: &[Line]| heights(&parts(lines));
        let text = || Line::text("A");
        assert_eq!(made(&[text(), Line::Gap, text()]), [30.0, 15.0, 30.0]);
        // 17 lines leave 30 for four gaps.
        let mut lines: Vec<Line> = (0..17).map(|_| text()).collect();
        lines.extend([const { Line::Gap }; 4]);
        let some = made(&lines);
        assert!((some.iter().sum::<f32>() - HEIGHT).abs() < 0.01, "{some:?}");
        assert!(some[..17].iter().all(|height| *height == TEXT_HEIGHT));
        assert!(some[17..].iter().all(|gap| *gap == some[17] && *gap > 0.0 && *gap < 15.0));
        // Then nothing is left to give.
        lines.extend((0..4).map(|_| text()));
        let none = made(&lines);
        assert!(none[17..21].iter().all(|gap| *gap == 0.0), "{none:?}");
        assert_eq!(none.iter().sum::<f32>(), 21.0 * TEXT_HEIGHT);
    }
}
