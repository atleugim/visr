//! Files on their way to a terminal, dragged from the side panel or from another app: what a drag
//! from the panel carries, the edge of the terminal under the pointer, and the drop.

use std::path::Path;

use gpui::{Div, ExternalPaths, PlatformInput, Stateful};

use super::drag::{DragPreview, preview};
use super::*;

/// A file or folder of the side panel on its way to a terminal: what the drag carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DraggedPath(PathBuf);

impl DraggedPath {
  /// The full path of what a row shows. It is built from its parts, as git writes `/` on Windows
  /// too, where cmd takes it for an option, and ends a folder with one.
  pub(super) fn new(path: &Path) -> Self {
    Self(path.components().collect())
  }

  fn preview(&self, grab: Point<Pixels>, _: &mut Window, cx: &mut App) -> Entity<DragPreview> {
    let name = self.0.file_name().unwrap_or(self.0.as_os_str());
    preview(name.to_string_lossy().into_owned().into(), grab, cx)
  }
}

/// Lets a row of the side panel be dragged to a terminal.
pub(super) fn draggable(row: Stateful<Div>, path: &Path) -> Stateful<Div> {
  row.on_drag(DraggedPath::new(path), DraggedPath::preview)
}

impl Workspace {
  /// Makes a pane's card take the files let go on it. While they are over it, it has the edge of
  /// the focused pane.
  pub(super) fn takes_files(&self, card: Div, address: &str, cx: &mut Context<Self>) -> Div {
    let lit = Colors::active(cx).border_focused;
    let (from_panel, from_outside) = (address.to_string(), address.to_string());
    card
      .drag_over::<DraggedPath>(move |card, _, _, _| card.border_color(lit))
      .drag_over::<ExternalPaths>(move |card, _, _, _| card.border_color(lit))
      .on_drop(
        cx.listener(move |workspace, dragged: &DraggedPath, window, cx| {
          let path = std::slice::from_ref(&dragged.0);
          workspace.drop_files(&from_panel, path, window, cx);
        }),
      )
      .on_drop(
        cx.listener(move |workspace, files: &ExternalPaths, window, cx| {
          workspace.drop_files(&from_outside, files.paths(), window, cx);
        }),
      )
  }

  fn drop_files(
    &mut self,
    address: &str,
    paths: &[PathBuf],
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if let Some(pane) = self.panes.get(address) {
      pane
        .view
        .update(cx, |view, cx| view.drop_files(paths, window, cx));
    }
  }

  /// Hears that a row of the side panel is being dragged.
  pub(super) fn on_path_dragged(
    &mut self,
    _: &DragMoveEvent<DraggedPath>,
    _: &mut Window,
    _: &mut Context<Self>,
  ) {
    self.files_dragged = true;
  }

  /// Hears that files from another app are over the window, and lets them be dropped right after
  /// typing. From a key press until the mouse moves, GPUI takes nothing as under the pointer, and
  /// it doesn't count a drag from another app as the mouse moving: it would ignore the drop.
  pub(super) fn on_files_over(
    &mut self,
    event: &DragMoveEvent<ExternalPaths>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    self.files_dragged = true;
    if window.last_input_was_keyboard() {
      let moved = PlatformInput::MouseMove(event.event.clone());
      window.defer(cx, move |window, cx| {
        window.dispatch_event(moved, cx);
      });
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_folder_loses_the_slash_git_ends_it_with() {
    // One name alone, as its separators depend on the platform.
    let dragged = DraggedPath::new(Path::new("new folder/"));
    assert_eq!(dragged.0.as_os_str(), "new folder");
  }

  #[cfg(windows)]
  #[test]
  fn a_path_from_git_gets_the_separators_of_windows() {
    let dragged = DraggedPath::new(&Path::new("C:/repo").join("src/lib.rs"));
    assert_eq!(dragged.0.to_str(), Some(r"C:\repo\src\lib.rs"));
  }
}
