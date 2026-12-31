//! The keyboard in the side panel: how it gets there and back to the terminal, the row it is on,
//! and what its keys do.

use std::hash::Hash;
use std::path::Path;

use gpui::{ScrollStrategy, UniformListScrollHandle};
use ui::tokens::COMPACT_ROW_HEIGHT;

use crate::tree::Row;

use super::*;

/// What a row of the panel is about, to find it again when the list changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RowKey {
  File(PathBuf),
  Change { path: String, staged: bool },
}

/// The row the keyboard is on, or would be. `index` is where it was last seen.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Picked {
  row: RowKey,
  index: usize,
}

/// The keyboard's places in the panel, and one picked row and scroll position for each view.
pub(super) struct PanelKeys {
  list: FocusHandle,
  tabs: [FocusHandle; 2],
  picked: [Option<Picked>; 2],
  scrolls: [UniformListScrollHandle; 2],
  /// The picked row may be out of sight: the next frame brings it back if the keyboard is on it.
  moved: bool,
}

impl PanelKeys {
  pub(super) fn new(cx: &App) -> Self {
    Self {
      list: cx.focus_handle(),
      tabs: [cx.focus_handle(), cx.focus_handle()],
      picked: [None, None],
      scrolls: Default::default(),
      moved: false,
    }
  }

  /// The place of the list, whichever view it shows.
  pub(super) fn list(&self) -> &FocusHandle {
    &self.list
  }

  pub(super) fn tab(&self, panel: Panel) -> &FocusHandle {
    &self.tabs[panel.order()]
  }

  pub(super) fn scroll(&self, panel: Panel) -> &UniformListScrollHandle {
    &self.scrolls[panel.order()]
  }

  /// The index of the row to mark in `panel`: only while the keyboard is on the list.
  pub(super) fn marked(&self, panel: Panel, window: &Window) -> Option<usize> {
    let picked = self.picked[panel.order()].as_ref()?;
    self.list.is_focused(window).then_some(picked.index)
  }

  /// Has the next frame bring the picked row into sight, if the keyboard is on it.
  pub(super) fn show(&mut self) {
    self.moved = true;
  }

  /// Moves the keyboard to the next of its places in reading order, going round at the end.
  fn step_focus(&self, back: bool, window: &mut Window, cx: &mut App) {
    let places = [&self.tabs[0], &self.tabs[1], &self.list];
    let at = places
      .iter()
      .position(|place| place.is_focused(window))
      .unwrap_or(0);
    let step = if back { places.len() - 1 } else { 1 };
    window.focus(places[(at + step) % places.len()], cx);
  }
}

/// What tells each row of the files from the others.
fn file_keys(rows: &[Row]) -> Vec<Option<&Path>> {
  rows.iter().map(|row| Some(row.path.as_path())).collect()
}

/// Where the row at `picked` of the list `before` is in the list `now`. When it is gone, where its
/// closest neighbor still there is, the one under it first. Headings are `None`.
fn closest_kept<K: Eq + Hash>(
  before: &[Option<K>],
  now: &[Option<K>],
  picked: usize,
) -> Option<usize> {
  let places: HashMap<&K, usize> = now
    .iter()
    .enumerate()
    .filter_map(|(index, key)| Some((key.as_ref()?, index)))
    .collect();
  let place = |index: usize| places.get(before.get(index)?.as_ref()?).copied();
  (0..before.len())
    .find_map(|away| place(picked + away).or_else(|| place(picked.checked_sub(away)?)))
}

/// The row that takes the keyboard when it should land on `from`: the closest one that can be
/// picked, looking ahead first, or behind first when `back`.
fn landing(len: usize, from: usize, back: bool, pickable: impl Fn(usize) -> bool) -> Option<usize> {
  let from = from.min(len.checked_sub(1)?);
  let ahead = (from..len).find(|index| pickable(*index));
  let behind = (0..=from).rev().find(|index| pickable(*index));
  if back {
    behind.or(ahead)
  } else {
    ahead.or(behind)
  }
}

impl Workspace {
  /// Whether the side panel has the keyboard.
  pub(super) fn panel_focused(&self, window: &Window) -> bool {
    let keys = &self.panel_keys;
    keys.list.is_focused(window) || keys.tabs.iter().any(|tab| tab.is_focused(window))
  }

  /// Moves the keyboard to the side panel's list, opening the panel when it is closed, or back to
  /// the terminal when the panel has it.
  pub(super) fn toggle_panel_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    if self.panel_focused(window) {
      self.focus_content(window, cx);
      return;
    }
    if self.panel.is_none() {
      self.toggle_panel(self.shown_panel, cx);
    }
    window.focus(&self.panel_keys.list, cx);
    self.panel_keys.show();
    cx.notify();
  }

  fn row_count(&self, panel: Panel) -> usize {
    match panel {
      Panel::Files => self.files.rows.len(),
      Panel::Changes => self.git.as_ref().map_or(0, |git| git.row_count()),
    }
  }

  /// What the row at `index` is about. `None` for a heading, which can't be picked.
  fn row_key(&self, panel: Panel, index: usize) -> Option<RowKey> {
    match panel {
      Panel::Files => {
        let row = self.files.rows.get(index)?;
        Some(RowKey::File(row.path.clone()))
      }
      Panel::Changes => {
        let change = self.git.as_ref()?.change_at(index)?;
        Some(RowKey::Change {
          path: change.path.clone(),
          staged: change.staged,
        })
      }
    }
  }

  /// Whether the row at `index` is about `key`. It copies nothing, as a list can be long.
  fn is_row(&self, index: usize, key: &RowKey) -> bool {
    match key {
      RowKey::File(path) => {
        let row = self.files.rows.get(index);
        row.is_some_and(|row| row.path == *path)
      }
      RowKey::Change { path, staged } => {
        let change = self.git.as_ref().and_then(|git| git.change_at(index));
        change.is_some_and(|change| change.path == *path && change.staged == *staged)
      }
    }
  }

  fn can_pick(&self, panel: Panel, index: usize) -> bool {
    match panel {
      Panel::Files => index < self.files.rows.len(),
      Panel::Changes => {
        let git = self.git.as_ref();
        git.is_some_and(|git| git.change_at(index).is_some())
      }
    }
  }

  /// Picks the row at `index`, or none when there is no such row.
  fn pick(&mut self, panel: Panel, index: Option<usize>) {
    self.panel_keys.picked[panel.order()] = index
      .and_then(|index| Some((self.row_key(panel, index)?, index)))
      .map(|(row, index)| Picked { row, index });
    self.panel_keys.show();
  }

  /// Picks the row that was clicked, so the keyboard goes on from it.
  pub(super) fn pick_row(&mut self, panel: Panel, key: &RowKey) {
    let index = (0..self.row_count(panel)).find(|index| self.is_row(*index, key));
    if index.is_some() {
      self.pick(panel, index);
    }
  }

  /// Shows `files` and keeps the picked row, wherever it went.
  pub(super) fn replace_files(&mut self, files: TreeState) {
    let before = std::mem::replace(&mut self.files, files).rows;
    self.follow_file(&before);
  }

  /// Makes the rows of the files again, after a folder opened or closed, and keeps the picked one.
  pub(super) fn rebuild_files(&mut self) {
    let before = std::mem::take(&mut self.files.rows);
    self.files.rebuild();
    self.follow_file(&before);
  }

  /// Shows `git` and keeps the picked row, wherever it went. A file staged or unstaged is still the
  /// same one, in the other group.
  pub(super) fn replace_git(&mut self, git: Option<GitView>) {
    let before = std::mem::replace(&mut self.git, git);
    let picked = self.panel_keys.picked[Panel::Changes.order()].as_ref();
    if picked.is_some_and(|picked| self.is_row(picked.index, &picked.row)) {
      return;
    }
    let before = before.as_ref().map(GitView::keys).unwrap_or_default();
    let now = self.git.as_ref().map(GitView::keys).unwrap_or_default();
    let index = picked.and_then(|picked| {
      let (path, staged) = (*before.get(picked.index)?)?;
      let find = |key| now.iter().position(|row| *row == Some(key));
      find((path, staged))
        .or_else(|| find((path, !staged)))
        .or_else(|| closest_kept(&before, &now, picked.index))
    });
    let index = index.or_else(|| landing(now.len(), 0, false, |index| now[index].is_some()));
    self.pick(Panel::Changes, index);
  }

  /// Keeps the picked file after its list, which was `before`, changed.
  fn follow_file(&mut self, before: &[Row]) {
    let picked = self.panel_keys.picked[Panel::Files.order()].as_ref();
    if picked.is_some_and(|picked| self.is_row(picked.index, &picked.row)) {
      return;
    }
    let index = picked.and_then(|picked| {
      closest_kept(
        &file_keys(before),
        &file_keys(&self.files.rows),
        picked.index,
      )
    });
    let index = index.or((!self.files.rows.is_empty()).then_some(0));
    self.pick(Panel::Files, index);
  }

  /// Brings the picked row into view when it moved and the keyboard is on it. The headings over
  /// the first row come with it, as no key could reach them.
  pub(super) fn show_picked(&mut self, window: &Window) {
    if !std::mem::take(&mut self.panel_keys.moved) {
      return;
    }
    let panel = self.shown_panel;
    let Some(index) = self.panel_keys.marked(panel, window) else {
      return;
    };
    let first = !(0..index).any(|above| self.can_pick(panel, above));
    let index = if first { 0 } else { index };
    let scroll = self.panel_keys.scroll(panel);
    scroll.scroll_to_item(index, ScrollStrategy::Nearest);
  }

  /// The panel's own keys. Tab goes from the tabs to the list, and Escape leaves. On the list, the
  /// arrows and the page keys move between rows, left and right close and open folders, and Enter
  /// and Space do what a click does. On a tab, GPUI makes Enter and Space click it.
  pub(super) fn on_panel_key(
    &mut self,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let modifiers = &event.keystroke.modifiers;
    if modifiers.control || modifiers.platform || modifiers.alt {
      return;
    }
    let panel = self.shown_panel;
    match event.keystroke.key.as_str() {
      "escape" => self.focus_content(window, cx),
      "tab" => {
        self.panel_keys.step_focus(modifiers.shift, window, cx);
        self.panel_keys.show();
      }
      _ if !self.panel_keys.list.is_focused(window) => return,
      "down" => self.step_picked(panel, 1),
      "up" => self.step_picked(panel, -1),
      "pagedown" => self.step_picked(panel, self.page_rows(panel)),
      "pageup" => self.step_picked(panel, -self.page_rows(panel)),
      "home" => self.step_picked(panel, isize::MIN),
      "end" => self.step_picked(panel, isize::MAX),
      "right" => self.unfold_picked(cx),
      "left" => self.fold_picked(cx),
      "enter" | "space" => self.open_picked(panel, window, cx),
      _ => return,
    }
    cx.stop_propagation();
    cx.notify();
  }

  /// How many rows of `panel` are in sight, at least one.
  fn page_rows(&self, panel: Panel) -> isize {
    let scroll = self.panel_keys.scroll(panel).0.borrow();
    let height = f32::from(scroll.base_handle.bounds().size.height);
    ((height / COMPACT_ROW_HEIGHT) as isize).max(1)
  }

  fn step_picked(&mut self, panel: Panel, by: isize) {
    let picked = self.panel_keys.picked[panel.order()].as_ref();
    let from = picked.map_or(0, |picked| picked.index);
    let index = landing(
      self.row_count(panel),
      from.saturating_add_signed(by),
      by < 0,
      |index| self.can_pick(panel, index),
    );
    self.pick(panel, index);
  }

  fn picked_file(&self) -> Option<&Row> {
    let picked = self.panel_keys.picked[Panel::Files.order()].as_ref()?;
    self.files.rows.get(picked.index)
  }

  /// Opens the picked folder, or goes into it when it is open.
  fn unfold_picked(&mut self, cx: &mut Context<Self>) {
    if self.shown_panel != Panel::Files {
      return;
    }
    let Some(row) = self.picked_file().filter(|row| row.is_dir) else {
      return;
    };
    if row.expanded {
      let inside = row.depth + 1;
      let next = self.panel_keys.picked[Panel::Files.order()]
        .as_ref()
        .map(|picked| picked.index + 1);
      let next = next.filter(|next| {
        let row = self.files.rows.get(*next);
        row.is_some_and(|row| row.depth == inside)
      });
      if next.is_some() {
        self.pick(Panel::Files, next);
      }
    } else {
      self.toggle_dir(row.path.clone(), cx);
    }
  }

  /// Closes the picked folder or, on anything else, goes to the folder it is in.
  fn fold_picked(&mut self, cx: &mut Context<Self>) {
    if self.shown_panel != Panel::Files {
      return;
    }
    let Some(row) = self.picked_file() else {
      return;
    };
    if row.expanded {
      self.toggle_dir(row.path.clone(), cx);
    } else if let Some(folder) = row.path.parent().map(Path::to_path_buf) {
      self.pick_row(Panel::Files, &RowKey::File(folder));
    }
  }

  fn open_picked(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
    let picked = self.panel_keys.picked[panel.order()].as_ref();
    match picked.map(|picked| picked.row.clone()) {
      Some(RowKey::File(path)) => {
        let is_dir = self.picked_file().is_some_and(|row| row.is_dir);
        self.open_file(path, is_dir, window, cx);
      }
      Some(RowKey::Change { .. }) => {
        let git = self.git.as_ref();
        let change = picked
          .zip(git)
          .and_then(|(picked, git)| git.change_at(picked.index).cloned());
        if let Some(change) = change {
          self.open_diff(change, window, cx);
        }
      }
      None => {}
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Two headings, as in Changes: over the rows 1 and 2, and over the rows 4 and 5.
  fn row(index: usize) -> bool {
    ![0, 3].contains(&index)
  }

  #[test]
  fn a_step_goes_over_a_heading_in_its_own_direction() {
    assert_eq!(landing(6, 3, false, row), Some(4));
    assert_eq!(landing(6, 3, true, row), Some(2));
  }

  #[test]
  fn a_step_past_an_end_stays_on_the_last_row_there() {
    assert_eq!(landing(6, 0, true, row), Some(1));
    assert_eq!(landing(6, usize::MAX, false, row), Some(5));
  }

  /// A list as `closest_kept` takes it, with `-` for a heading.
  fn list(rows: &str) -> Vec<Option<char>> {
    rows
      .chars()
      .map(|row| (row != '-').then_some(row))
      .collect()
  }

  #[test]
  fn a_row_is_followed_when_others_come_and_go_above_it() {
    assert_eq!(closest_kept(&list("abcd"), &list("-x-bcd"), 2), Some(4));
  }

  #[test]
  fn a_row_that_is_gone_leaves_the_pick_beside_it() {
    assert_eq!(closest_kept(&list("abcd"), &list("-abd"), 2), Some(3));
    assert_eq!(closest_kept(&list("abcd"), &list("-ab"), 3), Some(2));
    // The folder `b`, with all that was in it: not as many rows further down.
    assert_eq!(
      closest_kept(&list("ab123cdefg"), &list("acdefg"), 3),
      Some(1)
    );
  }

  #[test]
  fn a_list_with_nothing_in_common_keeps_no_row() {
    assert_eq!(closest_kept(&list("ab"), &list("xy"), 1), None);
    assert_eq!(closest_kept(&list("ab"), &list(""), 0), None);
  }

  #[test]
  fn a_list_with_no_rows_has_nowhere_to_land() {
    assert_eq!(landing(0, 0, false, |_| true), None);
    assert_eq!(landing(1, 0, false, |_| false), None);
  }
}
