//! The change of one file from the Changes tab, drawn side by side in place of the panes.

use ui::diff::{DiffLine, DiffRow, DiffStyle, char_width, diff_row, gutter_width};

use super::super::changes::{split_path, status_mark};
use super::*;

/// Which sides of a diff move sideways.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sides {
  Before,
  After,
  Both,
}

impl Sides {
  fn has(self, index: usize) -> bool {
    match self {
      Sides::Before => index == 0,
      Sides::After => index == 1,
      Sides::Both => true,
    }
  }
}

impl DocumentView {
  fn unfold(&mut self, start: usize) {
    self.unfolded.extend(self.fold_key(start));
    self.refold();
  }

  pub(super) fn unfold_all(&mut self) {
    let starts: Vec<usize> = self
      .items
      .iter()
      .filter_map(|item| match item {
        diff::Item::Fold { start, .. } => Some(*start),
        diff::Item::Row(_) | diff::Item::Skipped(_) => None,
      })
      .collect();
    let keys: Vec<usize> = starts
      .into_iter()
      .filter_map(|start| self.fold_key(start))
      .collect();
    self.unfolded.extend(keys);
    self.refold();
  }

  /// What tells the fold at row `start` from the others across reloads.
  fn fold_key(&self, start: usize) -> Option<usize> {
    let Content::Diff(diff::Diff::Rows { rows, .. }) = &self.content else {
      return None;
    };
    diff::fold_key(rows.get(start)?)
  }

  /// Lays the rows out again after a fold opened, keeping what is at the top where it is.
  fn refold(&mut self) {
    let Content::Diff(diff::Diff::Rows { rows, total, .. }) = &self.content else {
      return;
    };
    let top = self.list.logical_scroll_top();
    // The first row or fold from the top, and how many items above it the top is: a mark of
    // skipped lines stays just above the row it was above.
    let anchor =
      self
        .items
        .iter()
        .skip(top.item_ix)
        .enumerate()
        .find_map(|(ahead, item)| match item {
          diff::Item::Row(row) | diff::Item::Fold { start: row, .. } => Some((ahead, *row)),
          diff::Item::Skipped(_) => None,
        });
    self.items = diff::fold(rows, *total, &self.unfolded);
    self.list.reset(self.items.len());
    // The row, or the fold it is still the first of.
    let index = anchor.and_then(|(ahead, row)| {
      let mut items = self.items.iter();
      let found = items.position(|item| match item {
        diff::Item::Row(other) | diff::Item::Fold { start: other, .. } => *other == row,
        diff::Item::Skipped(_) => false,
      });
      found.map(|found| found.saturating_sub(ahead))
    });
    if let Some(item_ix) = index {
      self.list.scroll_to(ListOffset {
        item_ix,
        offset_in_item: top.offset_in_item,
      });
    }
  }
}

impl Workspace {
  /// Shows the change of a file from the Changes tab in place of the panes.
  pub(in crate::workspace) fn open_diff(
    &mut self,
    change: git::Change,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let Some(git) = &self.git else {
      return;
    };
    let Some(repo) = git.repo().cloned() else {
      return;
    };
    let path = git.file_of(&change).filter(|_| change.on_disk);
    self.show_document(path, Source::Diff { repo, change }, window, cx);
  }

  /// Moves `sides` of the open diff `by` sideways, as far as their longest line goes.
  pub(super) fn scroll_diff(&mut self, sides: Sides, by: Pixels, window: &Window) {
    let font = self.drawn_font();
    let size = px(font.size);
    let char_width = char_width(font.family.into(), size, window);
    let Some(view) = self.open_view() else {
      return;
    };
    let Content::Diff(diff::Diff::Rows { rows, widest, .. }) = &view.content else {
      return;
    };
    let limits = scroll_limits(&view.list, rows, *widest, char_width, size);
    for (index, scroll) in view.scroll_x.iter_mut().enumerate() {
      if sides.has(index) {
        // It may be past the limit, which only showed as the limit, since the window grew.
        *scroll = ((*scroll).min(limits[index]) + by)
          .max(px(0.0))
          .min(limits[index]);
      }
    }
  }

  /// The file's name and folder in the header, colored and marked by what happened to it.
  pub(super) fn diff_title(&self, change: &git::Change, cx: &mut Context<Self>) -> AnyElement {
    let colors = self.colors(cx);
    let (letter, color) = status_mark(change.status, colors);
    let (name, folder) = split_path(&change.path);
    let full = match &change.from {
      Some(from) => format!("{from} → {}", change.path),
      None => change.path.clone(),
    };
    div()
      .id("diff-title")
      .flex_1()
      .min_w_0()
      .flex()
      .items_center()
      .gap_2()
      .child(file_icons::file_icon(file_icons::file(name)))
      .child(
        div()
          .min_w_0()
          .truncate()
          .text_ellipsis_middle()
          .text_color(color)
          .when(change.status == git::Status::Deleted, |name| {
            name.line_through()
          })
          .child(name.to_string()),
      )
      .child(
        caption(folder.to_string(), colors)
          .min_w_0()
          .truncate()
          .text_ellipsis_middle(),
      )
      .children(change.staged.then(|| caption("Staged", colors).flex_none()))
      .child(
        div()
          .flex_none()
          .text_size(px(TEXT_XS))
          .text_color(color)
          .child(letter),
      )
      .tooltip(tooltip(full))
      .into_any_element()
  }

  pub(super) fn diff_body(
    &self,
    view: &DocumentView,
    diff: &diff::Diff,
    window: &Window,
    cx: &mut Context<Self>,
  ) -> AnyElement {
    let colors = self.colors(cx);
    let message = |text: &'static str| {
      empty_state(text, colors)
        .px_6()
        .text_center()
        .into_any_element()
    };
    let (rows, widest) = match diff {
      diff::Diff::Rows { rows, widest, .. } => (rows, *widest),
      diff::Diff::Binary => return message("Binary file, no lines to show."),
      diff::Diff::TooLarge => {
        return message(
          "This change is too large to show. Open the file in your editor to see it.",
        );
      }
      diff::Diff::NoLines => return message("No lines changed in this file."),
      diff::Diff::Gone => {
        return message(
          "This change is no longer here. It may have been staged, committed or undone.",
        );
      }
      diff::Diff::Conflict => {
        return message("This file has a merge conflict. Open it in your editor to resolve it.");
      }
      diff::Diff::Failed => {
        return message("git could not show this change. Check that git works in this folder.");
      }
    };
    let font = self.drawn_font();
    let size = px(font.size);
    let family = SharedString::from(font.family);
    let char_width = char_width(family.clone(), size, window);
    // The window may have grown, or the longest line gone, since the sides were moved.
    let limits = scroll_limits(&view.list, rows, widest, char_width, size);
    let style = DiffStyle {
      colors,
      font: family,
      size,
      line_height: px(font.line_height),
      gutter: gutter_width(digits(last_number(rows)), char_width, size),
      scroll: [0, 1].map(|index| view.scroll_x[index].min(limits[index])),
    };
    let list = gpui::list(
      view.list.clone(),
      cx.processor(move |workspace, index: usize, _, cx| {
        let Some(view) = workspace.document() else {
          return div().into_any_element();
        };
        let Content::Diff(diff::Diff::Rows { rows, .. }) = &view.content else {
          return div().into_any_element();
        };
        match view.items.get(index) {
          Some(diff::Item::Row(row)) => match rows.get(*row) {
            Some(row) => {
              let row = DiffRow {
                before: row.before.as_ref().map(diff_line),
                after: row.after.as_ref().map(diff_line),
                changed: row.changed,
              };
              diff_row(row, &style).into_any_element()
            }
            None => div().into_any_element(),
          },
          Some(&diff::Item::Fold { start, len }) => {
            list_row(("diff-fold", start), RowSize::Compact, false, colors)
              .w_full()
              .justify_center()
              .child(caption(format!("Show {len} more lines"), colors))
              .on_click(cx.listener(move |workspace, _, _, cx| {
                if let Some(view) = workspace.open_view() {
                  view.unfold(start);
                  cx.notify();
                }
              }))
              .into_any_element()
          }
          Some(&diff::Item::Skipped(count)) => row_frame(RowSize::Compact)
            .w_full()
            .justify_center()
            .child(caption(skipped_label(count), colors))
            .into_any_element(),
          None => div().into_any_element(),
        }
      }),
    );
    let line_height = px(font.line_height);
    div()
      .id("diff")
      .flex_1()
      .min_h_0()
      .flex()
      .flex_col()
      .on_scroll(
        cx.listener(move |workspace, event: &ScrollEvent, window, cx| {
          let delta = event.delta.pixel_delta(line_height);
          if delta.x.abs() <= delta.y.abs() {
            return;
          }
          let Some(view) = workspace.document() else {
            return;
          };
          let middle = view.list.viewport_bounds().center().x;
          let sides = if event.position.x < middle {
            Sides::Before
          } else {
            Sides::After
          };
          workspace.scroll_diff(sides, -delta.x, window);
          cx.notify();
        }),
      )
      .child(list.flex_1().w_full().min_h_0())
      .into_any_element()
  }
}

fn diff_line(line: &diff::Line) -> DiffLine {
  DiffLine {
    number: line.number,
    text: SharedString::from(Arc::clone(&line.text)),
    changed: line.changed.clone(),
  }
}

/// How far each side can move sideways: until the end of its longest line, and one character more
/// so that it doesn't touch the edge.
fn scroll_limits(
  list: &ListState,
  rows: &[diff::Row],
  widest: [usize; 2],
  char_width: Pixels,
  size: Pixels,
) -> [Pixels; 2] {
  let gutter = gutter_width(digits(last_number(rows)), char_width, size);
  let room = list.viewport_bounds().size.width / 2.0 - gutter;
  widest.map(|widest| (char_width * (widest + 1) as f32 - room).max(px(0.0)))
}

fn skipped_label(count: usize) -> String {
  match count {
    1 => "1 unchanged line not shown".to_string(),
    count => format!("{count} unchanged lines not shown"),
  }
}

/// The biggest line number of either side. Rows are in order, so it is in the last row that has
/// a line on that side.
fn last_number(rows: &[diff::Row]) -> usize {
  let last = |side: fn(&diff::Row) -> Option<&diff::Line>| {
    rows
      .iter()
      .rev()
      .find_map(side)
      .map_or(0, |line| line.number)
  };
  last(|row| row.before.as_ref()).max(last(|row| row.after.as_ref()))
}

/// How many digits `number` has.
fn digits(number: usize) -> usize {
  number.max(1).ilog10() as usize + 1
}
