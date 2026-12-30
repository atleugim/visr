//! Selecting a terminal's text with the mouse, and whether that is worth copying on its own.

use term::screen::Screen;

/// Text being selected with the mouse, from the press to the release.
#[derive(Debug)]
pub(crate) struct SelectionDrag {
  /// The `(row, col)` of the view it was pressed on.
  start: (usize, usize),
  /// The mouse went to other text, even if it came back. A click with a shaky hand selects the
  /// character under it, but nobody meant to select that.
  deliberate: bool,
}

impl SelectionDrag {
  pub(crate) fn start(screen: &mut Screen, cell: (usize, usize)) -> Self {
    screen.select_start(cell.0, cell.1);
    Self {
      start: cell,
      deliberate: false,
    }
  }

  pub(crate) fn drag_to(&mut self, screen: &mut Screen, cell: (usize, usize)) {
    self.deliberate |= cell != self.start;
    screen.select_to(cell.0, cell.1);
  }

  /// The wheel moved the view, so the cell under a still mouse is other text now.
  pub(crate) fn scrolled(&mut self) {
    self.deliberate = true;
  }

  /// Ends the selection, which stays on the screen unless it is empty. Returns its text when it is
  /// worth copying: selected on purpose, and not only blanks.
  pub(crate) fn finish(self, screen: &mut Screen) -> Option<String> {
    let Some(text) = screen.selected_text() else {
      screen.clear_selection();
      return None;
    };
    (self.deliberate && !text.trim().is_empty()).then_some(text)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A view of 3 rows with "line 0" to "line 9" printed: the last 3 show.
  fn screen() -> Screen {
    let mut screen = Screen::new(20, 3);
    let lines: Vec<String> = (0..10).map(|line| format!("line {line}")).collect();
    screen.feed(lines.join("\r\n").as_bytes());
    screen
  }

  fn drag(screen: &mut Screen, from: (usize, usize), to: (usize, usize)) -> Option<String> {
    let mut drag = SelectionDrag::start(screen, from);
    drag.drag_to(screen, to);
    drag.finish(screen)
  }

  #[test]
  fn a_selection_is_copied_in_both_directions_and_stays() {
    let mut screen = screen();
    for (from, to) in [((0, 0), (1, 5)), ((1, 5), (0, 0))] {
      let copied = drag(&mut screen, from, to);
      assert_eq!(copied.as_deref(), Some("line 7\nline 8"));
      assert_eq!(screen.selected_text(), copied);
    }
  }

  #[test]
  fn a_selection_in_history_is_copied() {
    let mut screen = screen();
    assert!(screen.scroll(5));
    assert_eq!(drag(&mut screen, (0, 0), (0, 5)).as_deref(), Some("line 2"));
  }

  #[test]
  fn a_click_is_not_copied_even_with_a_shaky_hand() {
    let mut screen = screen();
    let click = SelectionDrag::start(&mut screen, (0, 0));
    assert_eq!(click.finish(&mut screen), None);
    assert_eq!(drag(&mut screen, (0, 0), (0, 0)), None);
  }

  #[test]
  fn coming_back_to_the_first_cell_copies_it() {
    let mut screen = screen();
    let mut drag = SelectionDrag::start(&mut screen, (0, 0));
    drag.drag_to(&mut screen, (0, 3));
    drag.drag_to(&mut screen, (0, 0));
    assert_eq!(drag.finish(&mut screen).as_deref(), Some("l"));
  }

  #[test]
  fn a_selection_made_with_the_wheel_is_copied() {
    let mut screen = screen();
    let mut drag = SelectionDrag::start(&mut screen, (0, 5));
    assert!(screen.scroll(1));
    drag.scrolled();
    drag.drag_to(&mut screen, (0, 5));
    assert_eq!(drag.finish(&mut screen).as_deref(), Some("6\nline 7"));
  }

  #[test]
  fn blank_lines_are_not_copied() {
    let mut screen = Screen::new(20, 5);
    assert_eq!(drag(&mut screen, (0, 0), (4, 3)), None);
    assert!(screen.selected_text().is_some());
  }
}
