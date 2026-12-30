//! The General section of the settings window: how Visr works, as opposed to how it looks.

use ui::row::setting_row;
use ui::select::{Select, SelectOption};
use ui::switch::Switch;

use super::appearance_view::{CHOSEN_NAME_WIDTH, Row, setting_note, text_button};
use super::explained::Explained;
use super::font_view::SELECT_WIDTH;
use super::settings::Settings;
use super::*;

impl Settings {
  /// The section's rows, flat, so the scrolling body can bring the focused one into view.
  pub(super) fn render_general(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let handles = &self.handles;
    let this = cx.entity();
    let graph_view = Switch::new(
      "general-graph-view",
      workspace.config.graph_view,
      move |on, _, cx| this.update(cx, |settings, cx| settings.set_graph_view(on, cx)),
    )
    .track_focus(&handles.graph_view);
    let this = cx.entity();
    let copy_on_select = Switch::new(
      "general-copy-on-select",
      workspace.config.copy_on_select,
      move |on, _, cx| {
        this.update(cx, |settings, cx| {
          settings.edit_workspace(cx, |workspace, cx| workspace.set_copy_on_select(on, cx));
        });
      },
    )
    .track_focus(&handles.copy_on_select);
    vec![
      self.render_editor(workspace, colors, window, cx),
      self.render_new_terminal_folder(workspace, colors, window, cx),
      self.explained_row(
        "Graph view",
        Explained::GraphView,
        graph_view,
        handles.graph_view.is_focused(window),
        window,
      ),
      self.explained_row(
        "Copy on select",
        Explained::CopyOnSelect,
        copy_on_select,
        handles.copy_on_select.is_focused(window),
        window,
      ),
    ]
  }

  /// Which of the code editors on this machine opens folders and files.
  fn render_editor(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Row {
    let Some(current) = workspace.editor() else {
      return Row::plain(setting_note(
        "No code editor was found. Install one and go back to Visr's window to pick it here.",
        colors,
      ));
    };
    let names: Vec<&'static str> = workspace.editors.iter().map(|editor| editor.name).collect();
    let options = workspace
      .editors
      .iter()
      .map(|editor| SelectOption::new(editor.name).icon(editor.logo.clone()))
      .collect();
    let selected = names.iter().position(|name| *name == current.name);
    let handle = &self.handles.editor;
    let this = cx.entity();
    let select = Select::new(
      "code-editor",
      options,
      selected,
      px(SELECT_WIDTH),
      move |index, _, cx| {
        let Some(name) = names.get(index).map(|name| name.to_string()) else {
          return;
        };
        this.update(cx, |settings, cx| {
          settings.edit_workspace(cx, |workspace, cx| workspace.set_editor(Some(name), cx));
        });
      },
    )
    .track_focus(handle);
    Row::new(
      setting_row("Code editor", select),
      handle.is_focused(window),
    )
  }

  /// The folder new terminals start in, by its name with the whole path on hover.
  fn render_new_terminal_folder(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Row {
    let handles = &self.handles;
    let folder = workspace.config.new_terminal_folder.as_ref();
    let name = div()
      .id("new-terminal-folder")
      .min_w_0()
      .max_w(px(CHOSEN_NAME_WIDTH))
      .truncate()
      .text_color(colors.text_muted)
      .map(|label| match folder {
        Some(folder) => {
          let path = folder.to_string_lossy().into_owned();
          // A drive or the root has no name of its own.
          let name = folder
            .file_name()
            .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
          label.child(name).tooltip(tooltip(path))
        }
        None => label.child("Home folder"),
      });
    let choose = text_button(
      "new-terminal-folder-choose",
      "Choose folder",
      &handles.choose_folder,
    )
    .on_click(cx.listener(|settings, _, _, cx| {
      settings.edit_workspace(cx, |workspace, cx| workspace.choose_new_terminal_folder(cx));
    }));
    let use_home = folder.map(|_| {
      text_button("new-terminal-folder-home", "Use home", &handles.use_home).on_click(cx.listener(
        |settings, _, _, cx| {
          settings.edit_workspace(cx, |workspace, cx| {
            workspace.set_new_terminal_folder(None, cx);
          });
        },
      ))
    });
    Row::new(
      setting_row(
        "Default terminal folder",
        div()
          .flex()
          .items_center()
          .gap_2()
          .min_w_0()
          .child(name)
          .child(choose)
          .children(use_home),
      ),
      handles.choose_folder.is_focused(window) || handles.use_home.is_focused(window),
    )
  }
}
