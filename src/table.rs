//! Paginated monospace text-table widget — the Rust port of `actors/table.py`.
//!
//! A [`Table`] is plain data: a grid of [`Cell`]s plus pagination state. It is
//! mounted on a [`Page`](crate::pages::Page) via `Page::table` and rendered by
//! `render::rebuild_pages` into the page's content frame. Scrolling is driven
//! by the GAIN up/down controls, which dispatch
//! [`ButtonAction::ScrollTable`](crate::buttons::ButtonAction::ScrollTable)
//! into [`Page::apply_action`](crate::pages::Page::apply_action).
//!
//! Columns are measured in *characters*, not pixels: the MFD font is monospace
//! (Cascadia Mono), so a fixed character advance turns the character counts
//! into exact pixel widths at render time.

use crate::settings::ColorClass;

/// One table cell: its text and the colour class it renders in — the Rust
/// counterpart of the Python `Cell` dataclass.
#[derive(Debug, Clone)]
pub struct Cell {
    pub content: String,
    pub color: ColorClass,
}

impl Cell {
    pub fn new(content: impl Into<String>, color: ColorClass) -> Self {
        Self { content: content.into(), color }
    }
}

/// A paginated grid of monospace text cells.
///
/// `column_widths` / `column_spacing` are in characters; `rows_per_page`
/// splits `rows` into pages, with `None` placing every row on a single page.
/// `rows` is private so the only way to change the contents is
/// [`update_rows`](Table::update_rows), which keeps `current_page` in range.
#[derive(Debug, Clone)]
pub struct Table {
    rows: Vec<Vec<Cell>>,
    /// Rows shown per page; `None` shows every row on one page.
    pub rows_per_page: Option<usize>,
    /// Gap between the outer box border and the cell grid, in pixels.
    pub padding: f32,
    /// Per-column width, in characters.
    pub column_widths: Vec<usize>,
    /// Gap between adjacent columns, in characters.
    pub column_spacing: usize,
    /// Top-left position of the outer box, relative to the content frame, px.
    pub left: f32,
    pub top: f32,
    /// 0-based index of the currently visible page.
    current_page: usize,
}

impl Table {
    /// Builds an empty table. Rows are filled later by [`update_rows`](Table::update_rows).
    pub fn new(
        padding: f32,
        column_widths: Vec<usize>,
        column_spacing: usize,
        rows_per_page: Option<usize>,
    ) -> Self {
        Self {
            rows: Vec::new(),
            rows_per_page,
            padding,
            column_widths,
            column_spacing,
            left: 0.0,
            top: 0.0,
            current_page: 0,
        }
    }

    /// Positions the table's outer box at `(left, top)` within the content
    /// frame — the Rust counterpart of the position Python passes to `draw_at`.
    pub fn at(mut self, left: f32, top: f32) -> Self {
        self.left = left;
        self.top = top;
        self
    }

    /// Number of pages — `ceil(rows / rows_per_page)`, at least 1. An
    /// unpaginated table (`rows_per_page == None`) is always a single page.
    pub fn page_count(&self) -> usize {
        match self.rows_per_page {
            Some(rpp) if rpp > 0 => self.rows.len().div_ceil(rpp).max(1),
            _ => 1,
        }
    }

    /// The currently visible page index (0-based).
    pub fn current_page(&self) -> usize {
        self.current_page
    }

    /// Replaces every row, clamping `current_page` so it stays in range — the
    /// Python `Table.update_rows`.
    pub fn update_rows(&mut self, rows: Vec<Vec<Cell>>) {
        self.rows = rows;
        self.current_page = self.current_page.min(self.page_count() - 1);
    }

    /// Goes back to the first page.
    pub fn rewind(&mut self) {
        self.current_page = 0;
    }

    /// Scrolls by `delta` pages (negative scrolls back), clamped to the valid
    /// range — the combined Python `next_page` / `previous_page`.
    pub fn scroll(&mut self, delta: i32) {
        let last = self.page_count() as i32 - 1;
        self.current_page = (self.current_page as i32 + delta).clamp(0, last) as usize;
    }

    /// The rows on the current page.
    pub fn visible_rows(&self) -> &[Vec<Cell>] {
        let Some(rpp) = self.rows_per_page else {
            return &self.rows;
        };
        let start = (self.current_page * rpp).min(self.rows.len());
        let end = (start + rpp).min(self.rows.len());
        &self.rows[start..end]
    }

    /// Number of row slots a page reserves — `rows_per_page`, or the total row
    /// count when unpaginated. Rendering draws this many rows (padding short
    /// pages with blanks) so the outer box keeps a stable height.
    pub fn page_row_count(&self) -> usize {
        self.rows_per_page.unwrap_or(self.rows.len())
    }
}
