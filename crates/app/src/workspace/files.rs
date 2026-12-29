//! The files panel: the tree of the folder the active terminal is in.

use std::ops::Range;
use std::path::PathBuf;

use ui::file_icons;
use ui::icons::{ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT};
use ui::row::row_ring;

use crate::markdown;
use crate::tree;

use super::file_drop::draggable;
use super::panel::{PanelView, panel_note};
use super::panel_keys::RowKey;
use super::*;

const INDENT: f32 = 14.0;

impl Workspace {
  /// Opens or closes a folder. It opens at once and its entries follow as soon as the background
  /// listing is back. A folder whose listing is still in `files.listings` shows its old entries
  /// meanwhile; one opened for the first time, or after a refresh dropped the listings of closed
  /// folders, shows no children until the listing arrives. Closing drops a listing still under
  /// way, so it can't open the folder again.
  pub(super) fn toggle_dir(&mut self, path: PathBuf, cx: &mut Context<Self>) {
    if self.files.expanded.remove(&path) {
      self.listing_tasks.remove(&path);
    } else {
      self.files.expanded.insert(path.clone());
      let listed = path.clone();
      let task = cx.spawn(async move |this, cx| {
        let entries = cx
          .background_executor()
          .spawn({
            let listed = listed.clone();
            async move { tree::list(&listed) }
          })
          .await;
        let _ = this.update(cx, |workspace, cx| {
          workspace.listing_tasks.remove(&listed);
          if workspace.files.expanded.contains(&listed) {
            workspace.files.listings.insert(listed, entries);
            workspace.rebuild_files();
            cx.notify();
          }
        });
      });
      self.listing_tasks.insert(path, task);
    }
    self.rebuild_files();
    cx.notify();
  }

  /// What a click on a row does. A folder opens, and so does a Markdown file, to read it here; any
  /// other file opens in the editor, when there is one.
  pub(super) fn open_file(
    &mut self,
    path: PathBuf,
    is_dir: bool,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if is_dir {
      self.toggle_dir(path, cx);
    } else if markdown::is_markdown(&path) {
      self.open_document(path, window, cx);
    } else {
      self.open_in_editor(&path);
    }
  }

  fn file_rows(&self, range: Range<usize>) -> Vec<tree::Row> {
    let rows = &self.files.rows;
    let end = range.end.min(rows.len());
    rows[range.start.min(end)..end].to_vec()
  }

  fn file_row(&self, row: tree::Row, marked: bool, cx: &mut Context<Self>) -> AnyElement {
    let colors = self.colors(cx);
    let icon = if row.is_dir {
      file_icons::folder(&row.name)
    } else {
      file_icons::file(&row.name)
    };
    let chevron = row.is_dir.then_some(if row.expanded {
      ICON_CHEVRON_DOWN
    } else {
      ICON_CHEVRON_RIGHT
    });
    let path = row.path.clone();
    let acts = row.is_dir || markdown::is_markdown(&row.path) || !self.editors.is_empty();
    let is_dir = row.is_dir;
    let id = SharedString::from(row.path.to_string_lossy().into_owned());
    let line = if acts {
      list_row(id, RowSize::Compact, false, colors).on_click(cx.listener(
        move |workspace, _, window, cx| {
          workspace.pick_row(Panel::Files, &RowKey::File(path.clone()));
          workspace.open_file(path.clone(), is_dir, window, cx);
        },
      ))
    } else {
      row_frame(RowSize::Compact).id(id).relative()
    };
    draggable(line, &row.path)
      .w_full()
      .pl(px(ROW_INSET + INDENT * row.depth as f32))
      .pr(px(ROW_INSET))
      .gap_1()
      // A faint line under each ancestor's chevron, to follow deep nesting.
      .children((0..row.depth).map(|level| {
        div()
          .absolute()
          .top_0()
          .h_full()
          .left(px(ROW_INSET + INDENT * level as f32 + 6.0))
          .w(px(1.0))
          .bg(colors.border)
      }))
      .child(
        div()
          .w(px(12.0))
          .flex_none()
          .children(chevron.map(|path| small_icon(path, colors.text_muted, IconSize::Tiny))),
      )
      .child(file_icons::file_icon(icon))
      .child(div().min_w_0().truncate().child(row.name))
      .children(row_ring(marked, RowSize::Compact, colors))
      .into_any_element()
  }

  pub(super) fn render_files(&self, cx: &mut Context<Self>) -> PanelView {
    let colors = Colors::active(cx);
    let folder = self
      .files
      .root
      .as_ref()
      .and_then(|root| root.file_name())
      .map(|name| name.to_string_lossy().into_owned())
      .map(|name| {
        caption(name, colors)
          .min_w_0()
          .truncate()
          .into_any_element()
      });
    let body = if self.files.root.is_some() {
      gpui::uniform_list(
        "files-list",
        self.files.rows.len(),
        cx.processor(|workspace, range: Range<usize>, window, cx| {
          let marked = workspace.panel_keys.marked(Panel::Files, window);
          let mut rows = Vec::new();
          for (index, row) in range.clone().zip(workspace.file_rows(range)) {
            rows.push(workspace.file_row(row, marked == Some(index), cx));
          }
          rows
        }),
      )
      .track_scroll(self.panel_keys.scroll(Panel::Files))
      .pt_1()
      .flex_1()
      .w_full()
      .min_h_0()
      .into_any_element()
    } else if self.layout.focused().is_none() {
      panel_note("No terminal open.", colors)
    } else {
      // Nothing to show until the first listing comes back.
      div().into_any_element()
    };
    PanelView {
      count: None,
      about: folder,
      body,
    }
  }
}
