//! The screen of one terminal: bytes from the core go in, a grid comes out.

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::grid::{Dimensions, GridCell};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionRange, SelectionType};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::Processor;

use crate::keyboard::Keyboard;
use crate::keys::KeyModes;
use crate::mouse::Encoding;
use crate::pixel_mouse::PixelMouse;

/// How much history a terminal keeps; the app asks the core for as much.
pub const SCROLLBACK_LINES: usize = 10_000;
const CLEAR_SCREEN: &[u8] = b"\x1b[2J";

/// Grid dimensions handed to the emulator.
struct Size {
  cols: usize,
  rows: usize,
}

impl Dimensions for Size {
  fn total_lines(&self) -> usize {
    self.rows
  }

  fn screen_lines(&self) -> usize {
    self.rows
  }

  fn columns(&self) -> usize {
    self.cols
  }
}

/// Mouse reporting a program turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseMode {
  /// Moves with a button held are reported too.
  pub drags: bool,
  pub encoding: Encoding,
}

/// One terminal's emulator state: the grid, its history, the modes and the selection.
pub struct Screen {
  // The core answers display queries itself, so nothing the emulator wants to write back is sent.
  term: Term<VoidListener>,
  parser: Processor,
  keyboard: Keyboard,
  pixel_mouse: PixelMouse,
  /// Where the current selection started, in grid coordinates, and on which half of that cell.
  anchor: Option<(Point, Half)>,
}

/// Which half of a cell the mouse is on. A selection takes in a cell at either end only when it
/// reaches past that cell's middle, as in other terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Half {
  Left,
  Right,
}

impl Half {
  fn side(self) -> Side {
    match self {
      Half::Left => Side::Left,
      Half::Right => Side::Right,
    }
  }
}

impl Screen {
  /// An empty screen of `cols` by `rows` cells, with `SCROLLBACK_LINES` of history.
  pub fn new(cols: u16, rows: u16) -> Self {
    let config = Config {
      scrolling_history: SCROLLBACK_LINES,
      ..Config::default()
    };
    let size = Size {
      cols: cols as usize,
      rows: rows as usize,
    };
    Self {
      term: Term::new(config, &size, VoidListener),
      parser: Processor::new(),
      keyboard: Keyboard::default(),
      pixel_mouse: PixelMouse::default(),
      anchor: None,
    }
  }

  /// Runs bytes from the program through the emulator.
  pub fn feed(&mut self, bytes: &[u8]) {
    self.keyboard.feed(bytes);
    self.pixel_mouse.feed(bytes);
    let mut rest = bytes;
    while let Some(at) = rest
      .windows(CLEAR_SCREEN.len())
      .position(|window| window == CLEAR_SCREEN)
    {
      self.parser.advance(&mut self.term, &rest[..at]);
      // alacritty pushes at least one line into history on every full clear, even a blank one;
      // that line later slides back into view when the pane grows. A blank screen with no
      // history looks the same cleared or not, so the clear is skipped.
      if !self.is_pristine() {
        self.parser.advance(&mut self.term, CLEAR_SCREEN);
      }
      rest = &rest[at + CLEAR_SCREEN.len()..];
    }
    self.parser.advance(&mut self.term, rest);
  }

  /// Nothing drawn and no history.
  fn is_pristine(&self) -> bool {
    let (cols, rows) = self.size();
    self.term.grid().history_size() == 0
      && (0..rows as usize).all(|row| (0..cols as usize).all(|col| self.cell(row, col).is_empty()))
  }

  /// Changes the grid size, reflowing as the emulator does.
  pub fn resize(&mut self, cols: u16, rows: u16) {
    self.term.resize(Size {
      cols: cols as usize,
      rows: rows as usize,
    });
  }

  /// `(cols, rows)`.
  pub fn size(&self) -> (u16, u16) {
    (self.term.columns() as u16, self.term.screen_lines() as u16)
  }

  /// Rows and cols are in the view: row 0 is the top line shown, which may be history.
  pub(crate) fn point(&self, row: usize, col: usize) -> Point {
    Point::new(Line(row as i32 - self.display_offset() as i32), Column(col))
  }

  /// The cell at a view row and col, with the same coordinates as `point`.
  pub(crate) fn cell(&self, row: usize, col: usize) -> &Cell {
    &self.term.grid()[self.point(row, col)]
  }

  /// `(row, col)`.
  fn cursor(&self) -> (usize, usize) {
    let point = self.term.grid().cursor.point;
    (point.line.0 as usize, point.column.0)
  }

  /// Where the cursor shows in the view, if it does.
  pub fn cursor_in_view(&self) -> Option<(usize, usize)> {
    let (row, col) = self.cursor();
    let row = row + self.display_offset();
    (self.cursor_visible() && row < self.term.screen_lines()).then_some((row, col))
  }

  /// The program has not hidden the cursor.
  fn cursor_visible(&self) -> bool {
    self.term.mode().contains(TermMode::SHOW_CURSOR)
  }

  /// How the program wants its keys.
  pub fn key_modes(&self) -> KeyModes {
    KeyModes {
      app_cursor: self.term.mode().contains(TermMode::APP_CURSOR),
      disambiguate: self.keyboard.disambiguates(),
      alternates: self.keyboard.alternates(),
    }
  }

  /// The program is on the alternate screen, which has no history.
  fn alt_screen(&self) -> bool {
    self.term.mode().contains(TermMode::ALT_SCREEN)
  }

  /// The program asked for pasted text to be wrapped in bracketed-paste markers.
  pub fn bracketed_paste(&self) -> bool {
    self.term.mode().contains(TermMode::BRACKETED_PASTE)
  }

  /// How the program wants the mouse reported, if it does.
  pub fn mouse(&self) -> Option<MouseMode> {
    let mode = self.term.mode();
    let drags = mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION);
    let encoding = if self.pixel_mouse.on() {
      Encoding::SgrPixels
    } else if mode.contains(TermMode::SGR_MOUSE) {
      Encoding::Sgr
    } else {
      Encoding::Legacy
    };
    mode
      .intersects(TermMode::MOUSE_MODE)
      .then_some(MouseMode { drags, encoding })
  }

  /// The program expects the wheel as arrow keys rather than scrolling history.
  pub fn alternate_scroll(&self) -> bool {
    self.alt_screen() && self.term.mode().contains(TermMode::ALTERNATE_SCROLL)
  }

  /// Positive goes back into history. Returns whether the view moved: it stops at either end.
  pub fn scroll(&mut self, lines: i32) -> bool {
    let before = self.display_offset();
    self.term.scroll_display(Scroll::Delta(lines));
    self.display_offset() != before
  }

  /// Returns the view to the live screen.
  pub fn scroll_to_bottom(&mut self) {
    self.term.scroll_display(Scroll::Bottom);
  }

  /// How many lines of history sit above the live screen in the view.
  fn display_offset(&self) -> usize {
    self.term.grid().display_offset()
  }

  /// Starts a selection at `half` of the view cell, replacing any previous one.
  pub fn select_start(&mut self, row: usize, col: usize, half: Half) {
    self.anchor = Some((self.point(row, col), half));
    self.term.selection = None;
  }

  /// Extends the selection begun by `select_start` to `half` of the view cell.
  pub fn select_to(&mut self, row: usize, col: usize, half: Half) {
    let Some((anchor, anchor_half)) = self.anchor else {
      return;
    };
    // Both edges are read from the grid as it is now: output may have changed the cell pressed, and
    // a resize may have left it outside the grid.
    let anchor = self.edge(self.clamped(anchor), anchor_half);
    let edge = self.edge(self.point(row, col), half);
    let key = |(point, side): (Point, Side)| (point, side == Side::Right);
    let (low, high) = if key(edge) < key(anchor) {
      (edge, anchor)
    } else {
      (anchor, edge)
    };
    // The cells between the two edges. They are handed over whole, as alacritty's own trimming of
    // an edge's cell goes wrong across a wrapped line.
    let first = match low.1 {
      Side::Left if !self.is_wrap_room(low.0) => Some(low.0),
      _ => self.next_cell(low.0),
    };
    let last = match high.1 {
      Side::Right if !self.is_wrap_room(high.0) => Some(high.0),
      _ => self.previous_cell(high.0),
    };
    self.term.selection = match (first, last) {
      (Some(first), Some(last)) if first <= last => {
        let mut selection = Selection::new(SelectionType::Simple, first, Side::Left);
        selection.update(last, Side::Right);
        Some(selection)
      }
      _ => None,
    };
  }

  /// Whether `point` is the room a wide character left at a line's end when it wrapped, which
  /// holds no character.
  fn is_wrap_room(&self, point: Point) -> bool {
    let flags = self.term.grid()[point].flags;
    flags.contains(Flags::LEADING_WIDE_CHAR_SPACER)
  }

  /// The nearest point in the grid.
  fn clamped(&self, point: Point) -> Point {
    let grid = self.term.grid();
    let line = point
      .line
      .clamp(grid.topmost_line(), grid.bottommost_line());
    Point::new(line, point.column.min(grid.last_column()))
  }

  /// The cell after `point` in reading order, past the room a wide character left at a line's
  /// end when it wrapped. `None` after the last.
  fn next_cell(&self, mut point: Point) -> Option<Point> {
    let grid = self.term.grid();
    loop {
      point = if point.column < grid.last_column() {
        Point::new(point.line, point.column + 1)
      } else {
        Point::new(point.line + 1, Column(0))
      };
      if point.line > grid.bottommost_line() {
        return None;
      }
      if !self.is_wrap_room(point) {
        return Some(point);
      }
    }
  }

  /// The cell before `point` in reading order, like `next_cell`. `None` before the first.
  fn previous_cell(&self, mut point: Point) -> Option<Point> {
    let grid = self.term.grid();
    loop {
      point = if point.column > Column(0) {
        Point::new(point.line, point.column - 1)
      } else {
        Point::new(point.line - 1, grid.last_column())
      };
      if point.line < grid.topmost_line() {
        return None;
      }
      if !self.is_wrap_room(point) {
        return Some(point);
      }
    }
  }

  /// Where a selection's end is for `half` of the view cell. A wide character is one character
  /// over two cells, so its halves are its cells: its first cell is before it and its second after
  /// it. Ends never fall inside it, so what is highlighted and what is copied agree.
  fn edge(&self, point: Point, half: Half) -> (Point, Side) {
    let flags = self.term.grid()[point].flags;
    let side = if flags.contains(Flags::WIDE_CHAR) {
      Side::Left
    } else if flags.contains(Flags::WIDE_CHAR_SPACER) {
      Side::Right
    } else {
      half.side()
    };
    (point, side)
  }

  /// Drops the selection.
  pub fn clear_selection(&mut self) {
    self.anchor = None;
    self.term.selection = None;
  }

  /// The selected text, if any is selected.
  pub fn selected_text(&self) -> Option<String> {
    self
      .term
      .selection_to_string()
      .filter(|text| !text.is_empty())
  }

  /// The selection as a range of grid points, if one is active.
  pub(crate) fn selection_range(&self) -> Option<SelectionRange> {
    self
      .term
      .selection
      .as_ref()
      .and_then(|selection| selection.to_range(&self.term))
  }

  /// Colors the program changed with OSC sequences.
  pub(crate) fn colors(&self) -> &Colors {
    self.term.colors()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn endless_keyboard_requests_leave_the_screen_working() {
    let mut screen = Screen::new(80, 24);
    screen.feed("\x1b[>1u".repeat(10_000).as_bytes());
    assert!(screen.key_modes().disambiguate);
    screen.feed(b"\x1b[<65535u");
    assert!(!screen.key_modes().disambiguate);
  }

  #[test]
  fn a_wide_character_is_highlighted_when_it_is_copied() {
    let mut screen = Screen::new(20, 1);
    screen.feed("\u{754c}ab".as_bytes());
    // Its first cell is before it and its second after it, as the start and as the end.
    for (cell, taken) in [(0, true), (1, false)] {
      for (from, to) in [(cell, 3), (3, cell)] {
        // On the wide character the half doesn't count; on the "b" the right one takes it in.
        screen.select_start(0, from, Half::Right);
        screen.select_to(0, to, Half::Right);
        let copied = screen.selected_text().unwrap_or_default();
        let lit = screen
          .selection_range()
          .is_some_and(|range| range.contains(screen.point(0, 0)));
        assert_eq!(copied.contains('\u{754c}'), taken, "{from} to {to}");
        assert_eq!(lit, taken, "{from} to {to}");
      }
    }
  }

  #[test]
  fn edges_are_read_from_the_grid_as_it_is_when_the_mouse_moves() {
    let mut screen = Screen::new(80, 2);
    screen.feed(b"xyab");
    screen.select_start(0, 0, Half::Right);
    screen.feed("\r\u{754c}ab".as_bytes());
    screen.select_to(0, 3, Half::Right);
    assert_eq!(screen.selected_text().as_deref(), Some("\u{754c}ab"));
    assert!(
      screen
        .selection_range()
        .is_some_and(|range| range.contains(screen.point(0, 0)))
    );

    screen.select_start(1, 79, Half::Left);
    screen.resize(40, 2);
    screen.select_to(0, 0, Half::Left);
    assert!(screen.selected_text().is_some());
  }

  fn selected(screen: &mut Screen, from: (usize, usize, Half), to: (usize, usize, Half)) -> String {
    screen.select_start(from.0, from.1, from.2);
    screen.select_to(to.0, to.1, to.2);
    screen.selected_text().unwrap_or_default()
  }

  #[test]
  fn edges_on_both_sides_of_a_wrap_select_nothing() {
    let mut screen = Screen::new(4, 2);
    screen.feed(b"abcdE");
    let (after_d, before_e) = ((0, 3, Half::Right), (1, 0, Half::Left));
    assert_eq!(selected(&mut screen, after_d, before_e), "");
    assert_eq!(selected(&mut screen, before_e, after_d), "");
    assert!(screen.selection_range().is_none());
  }

  #[test]
  fn a_wide_character_wrapped_to_the_next_line_takes_nothing_above_it() {
    let mut screen = Screen::new(4, 3);
    screen.feed("Q\r\nabc\u{754c}x".as_bytes());
    let before_a = (1, 0, Half::Left);
    assert_eq!(selected(&mut screen, before_a, (2, 0, Half::Right)), "abc");
    assert_eq!(selected(&mut screen, (2, 0, Half::Right), before_a), "abc");
    assert_eq!(
      selected(&mut screen, before_a, (2, 1, Half::Left)),
      "abc\u{754c}"
    );
    // Past the end of the row, on the room the wide character left there.
    let row_end = (1, 3, Half::Right);
    assert_eq!(selected(&mut screen, before_a, row_end), "abc");
    assert_eq!(selected(&mut screen, row_end, before_a), "abc");
  }

  #[test]
  fn pixels_win_over_cells_only_while_the_program_wants_the_mouse() {
    let mut screen = Screen::new(80, 2);
    let encoding = |screen: &Screen| screen.mouse().map(|mode| mode.encoding);
    screen.feed(b"\x1b[?1000;1006;1016h");
    assert_eq!(encoding(&screen), Some(Encoding::SgrPixels));
    screen.feed(b"\x1b[?1006h");
    assert_eq!(encoding(&screen), Some(Encoding::Sgr));
    screen.feed(b"\x1b[?1016h\x1b[?1000l");
    assert_eq!(encoding(&screen), None);
  }
}
