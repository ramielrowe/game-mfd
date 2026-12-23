//! The price list with its selected line, and text laid out in columns.
//!
//! As on the F-16, nothing is drawn around the text: no box and no title. A
//! filled line is the selected one.
//!
//! Columns are measured in *characters*, not pixels: the MFD font is monospace
//! (Cascadia Mono), so `render` can turn them into exact positions.

use crate::settings::ColorClass;

/// Lines on a page of the list.
pub const LINES: usize = 16;

/// Text that starts at a column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub column: usize,
    pub text: String,
    pub color: ColorClass,
}

impl Cell {
    pub fn new(column: usize, text: impl Into<String>) -> Self {
        Self { column, text: text.into(), color: ColorClass::Primary }
    }

    /// `text` against the right edge of a column that starts at `column`. It must
    /// fit in `width` characters.
    pub fn right(column: usize, width: usize, text: &str) -> Self {
        Self::new(column, format!("{text:>width$}"))
    }

    /// In the colour that sets a unit apart from its number.
    pub fn unit(mut self) -> Self {
        self.color = ColorClass::Secondary;
        self
    }

    /// In the colour for what needs attention, if `yes`.
    pub fn alert_if(mut self, yes: bool) -> Self {
        if yes {
            self.color = ColorClass::Highlight;
        }
        self
    }
}

/// One line of text.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// How many lines down from the top of the sheet.
    pub line: f32,
    pub cells: Vec<Cell>,
    /// Black on a filled background this many characters wide: selected.
    pub filled: Option<usize>,
}

impl Row {
    pub fn new(line: f32, cells: Vec<Cell>) -> Self {
        Self { line, cells, filled: None }
    }
}

/// Text in columns, in place of the usual centre of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// Where the columns start, in pixels from the left of the frame.
    pub left: f32,
    pub rows: Vec<Row>,
    /// In the middle, if there is nothing to list: why.
    pub empty: Option<&'static str>,
}

/// One commodity at one terminal, as text apart from the price.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The commodity as UEX names it, which tells the lines apart.
    pub id: String,
    pub commodity: String,
    pub terminal: String,
    pub system: String,
    /// What is in stock, or wanted.
    pub scu: String,
    /// Whether that is nearly nothing.
    pub scarce: bool,
    pub price: i64,
}

/// A list with a selected line, shown a page at a time.
#[derive(Debug, Clone, Default)]
pub struct List {
    offers: Vec<Offer>,
    line: usize,
    /// What the pilot has selected, so that it stays selected when the prices
    /// change. `None` at first: whatever is best.
    chosen: Option<String>,
}

impl List {
    pub fn offers(&self) -> &[Offer] {
        &self.offers
    }

    pub fn is_empty(&self) -> bool {
        self.offers.is_empty()
    }

    pub fn line(&self) -> usize {
        self.line
    }

    pub fn chosen(&self) -> Option<&str> {
        self.chosen.as_deref()
    }

    /// Whether the chosen commodity is in the list, or none is chosen.
    pub fn lists_chosen(&self) -> bool {
        self.chosen.is_none() || self.chosen == self.offers.get(self.line).map(|o| o.id.clone())
    }

    /// Replaces the offers. The line stays on what is chosen, wherever that has
    /// moved to. If it is gone, the line stays where it was, and forgets what was
    /// chosen unless told to `hold` on to it.
    pub fn refill(&mut self, offers: Vec<Offer>, hold: bool) {
        self.offers = offers;
        let chosen = self.chosen.as_deref();
        match self.offers.iter().position(|offer| Some(offer.id.as_str()) == chosen) {
            Some(line) => self.line = line,
            None => {
                self.line = self.line.min(self.offers.len().saturating_sub(1));
                if !hold {
                    self.chosen = None;
                }
            }
        }
    }

    /// Goes back to the best offer, whatever that is.
    pub fn rewind(&mut self) {
        self.line = 0;
        self.chosen = None;
    }

    /// Chooses what is on the selected line.
    pub fn choose(&mut self) {
        self.go(self.line);
    }

    fn go(&mut self, line: usize) {
        self.line = line.min(self.offers.len().saturating_sub(1));
        // An empty list has nothing else to choose.
        if let Some(offer) = self.offers.get(self.line) {
            self.chosen = Some(offer.id.clone());
        }
    }

    /// Moves the line by `by`, or onto the list if what is chosen isn't on it.
    pub fn step(&mut self, by: i32) {
        let by = if self.lists_chosen() { by } else { 0 };
        self.go(self.line.saturating_add_signed(by as isize));
    }

    /// Goes to the top of the page `by` pages on. The first and last page are
    /// the ends.
    pub fn turn(&mut self, by: i32) {
        let page = self.page().saturating_add_signed(by as isize).min(self.pages() - 1);
        if page != self.page() {
            self.go(page * LINES);
        }
    }

    /// The page the selected line is on, from 0.
    pub fn page(&self) -> usize {
        self.line / LINES
    }

    /// At least 1.
    pub fn pages(&self) -> usize {
        self.offers.len().div_ceil(LINES).max(1)
    }

    /// The offers on this page, each with whether it is selected.
    pub fn visible(&self) -> impl Iterator<Item = (&Offer, bool)> {
        let lines = self.offers.iter().enumerate();
        let page = lines.skip(self.page() * LINES).take(LINES);
        page.map(|(line, offer)| (offer, line == self.line))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn offers(ids: impl IntoIterator<Item = usize>) -> Vec<Offer> {
        let offer = |id: usize| Offer {
            id: id.to_string(),
            commodity: format!("COMMODITY {id}"),
            terminal: "SHOP".into(),
            system: "STANTON".into(),
            scu: "1".into(),
            scarce: false,
            price: 1,
        };
        ids.into_iter().map(offer).collect()
    }

    fn list(count: usize) -> List {
        let mut list = List::default();
        list.refill(offers(0..count), false);
        list
    }

    #[test]
    fn the_line_stops_at_the_ends_and_takes_the_page_along() {
        let mut list = list(40);
        list.step(-1);
        assert_eq!((list.line(), list.page(), list.pages()), (0, 0, 3));
        (0..16).for_each(|_| list.step(1));
        assert_eq!((list.line(), list.page()), (16, 1));
        list.turn(1);
        assert_eq!(list.line(), 32);
        list.step(7);
        list.turn(1);
        assert_eq!(list.line(), 39, "there is no page after the last");
        list.step(1);
        assert_eq!(list.line(), 39);
        assert_eq!(list.visible().map(|(_, on)| on).filter(|on| *on).count(), 1);
        list.turn(-9);
        assert_eq!(list.line(), 0);
    }

    #[test]
    fn an_empty_list_can_be_worked_without_harm() {
        let mut list = list(0);
        list.step(1);
        list.turn(1);
        list.choose();
        assert_eq!((list.line(), list.page(), list.pages(), list.chosen()), (0, 0, 1, None));
    }

    #[test]
    fn the_line_follows_what_was_chosen_but_not_the_best_offer() {
        let mut list = list(5);
        list.refill(offers([3, 1, 0]), false);
        assert_eq!(list.line(), 0, "nothing chosen: still the best");
        list.step(1);
        list.refill(offers([4, 3, 0, 1]), false);
        assert_eq!((list.line(), list.chosen()), (3, Some("1")));
        // Gone: the line stays, and what comes back later doesn't pull it away.
        list.refill(offers([4, 3]), false);
        assert_eq!((list.line(), list.chosen()), (1, None));
        list.refill(offers([1, 4, 3]), false);
        assert_eq!(list.line(), 1);
    }

    #[test]
    fn what_is_held_on_to_can_be_off_the_list_and_stepping_goes_back_on() {
        let mut list = list(5);
        list.step(2);
        list.refill(offers([0, 1, 3]), true);
        assert_eq!((list.chosen(), list.lists_chosen()), (Some("2"), false));
        list.step(1);
        assert_eq!((list.chosen(), list.lists_chosen()), (Some("3"), true));
        list.refill(vec![], true);
        list.step(1);
        assert_eq!((list.chosen(), list.lists_chosen()), (Some("3"), false));
    }
}
