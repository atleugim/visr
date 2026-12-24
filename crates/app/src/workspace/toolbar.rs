//! The buttons under the panes, for the active terminal, and the menu that opens from them.

use gpui::Anchor;

use super::settings::{Section, open_settings_on};
use super::updates::update_dot;
use super::*;

/// The room under the panes: a button's height and a small gap above it. The window's own
/// padding goes below.
pub(super) const TOOLBAR_HEIGHT: f32 = BUTTON_HEIGHT + 4.0;
const BUTTON_HEIGHT: f32 = TITLEBAR_BUTTON;

/// The toolbar's menu, open at `position` for the folder the terminal was in when it opened.
pub(super) struct ToolbarMenu {
  position: Point<Pixels>,
  folder: Option<String>,
  /// How far open it is; heading for 0, it is closing.
  pub(super) shown: Tween,
}

/// Where a terminal is now, asked of the core since the app only hears of changes to a terminal's
/// program and status. Blocks on the core: call it off the UI thread, or from a single key press
/// or click.
pub(super) fn terminal_dir(client: &Client, address: &str) -> Option<String> {
  let params = TerminalParams {
    terminal: address.to_string(),
  };
  let terminal: Terminal = client.call("terminal.get", &params).ok()?;
  live_dir(&terminal)
}

/// A terminal's `cwd` is where it started; its foreground program's follows every `cd`.
fn live_dir(terminal: &Terminal) -> Option<String> {
  let foreground = terminal
    .foreground
    .as_ref()
    .map(|foreground| foreground.cwd.as_str())
    .filter(|cwd| !cwd.is_empty());
  let dir = foreground.unwrap_or(&terminal.cwd);
  (!dir.is_empty()).then(|| dir.to_string())
}

impl Workspace {
  /// Where the active terminal is now. A call to the core, so only for a single key press or
  /// click, as a new split or the toolbar menu; the panel looks it up on the background executor.
  pub(super) fn working_dir(&self) -> Option<String> {
    terminal_dir(&self.client, self.layout.focused()?)
  }

  /// Starts closing the toolbar's menu, if it is open.
  pub(super) fn close_toolbar_menu(&mut self) {
    if let Some(menu) = &mut self.toolbar_menu {
      close(&mut menu.shown);
    }
  }

  /// Opens the menu upward from the button, its right edge on the button's, or closes it when it is
  /// already open. Without a terminal there is no button, and so no menu.
  pub(super) fn toggle_toolbar_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    if self.layout.focused().is_none() {
      return;
    }
    let is_open = self
      .toolbar_menu
      .as_ref()
      .is_some_and(|menu| menu.shown.target() > 0.0);
    if is_open {
      self.close_toolbar_menu();
      cx.notify();
      return;
    }
    let Some(button) = *self.more_bounds.borrow() else {
      return;
    };
    let position = point(button.right(), button.top() - px(8.0));
    self.close_menu();
    window.focus(&self.menu_focus, cx);
    self.toolbar_menu = Some(ToolbarMenu {
      position,
      folder: self.working_dir(),
      shown: Tween::new(0.0, 1.0, Instant::now(), motion::duration()),
    });
    cx.notify();
  }

  /// Only while a terminal is active.
  pub(super) fn render_toolbar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
    self.layout.focused()?;
    let colors = self.colors(cx);
    let bounds = Rc::clone(&self.more_bounds);
    let more = icon_button("toolbar-more", colors)
      .child(icon(ICON_ELLIPSIS, colors.text_muted, IconSize::Small))
      .tooltip(tooltip("More"))
      .child(
        canvas(
          move |measured, _, _| {
            *bounds.borrow_mut() = Some(measured);
          },
          |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
      )
      // An update of herdr-core is waiting in the menu.
      .when(self.core_update().is_some(), |button| {
        button.child(update_dot(colors).absolute().top_0p5().right_0p5())
      })
      .on_click(cx.listener(|workspace, _, window, cx| {
        workspace.toggle_toolbar_menu(window, cx);
      }));
    let panel_button = |id: &'static str,
                        panel: Panel,
                        path: &'static str,
                        label: &'static str,
                        cx: &mut Context<Self>| {
      ghost_button(id, self.panel == Some(panel), colors)
        // The icon's box has room around its drawing and the text does not, so the icon side
        // takes less to look the same as the other.
        .pl_1()
        .pr_2()
        .child(icon(
          path,
          if self.panel == Some(panel) {
            colors.text
          } else {
            colors.text_muted
          },
          IconSize::Small,
        ))
        .child(label)
        .on_click(cx.listener(move |workspace, _, _, cx| {
          workspace.toggle_panel(panel, cx);
        }))
    };
    let files = panel_button("toolbar-files", Panel::Files, ICON_FOLDER, "Files", cx);
    let git = panel_button(
      "toolbar-changes",
      Panel::Changes,
      ICON_SOURCE_CONTROL,
      "Changes",
      cx,
    );
    // Over the window's bottom right, whether or not the panel is open: it does not move.
    Some(
      div()
        .absolute()
        .bottom(px(WINDOW_GAP))
        .right(px(WINDOW_GAP))
        .h(px(BUTTON_HEIGHT))
        .flex()
        .items_center()
        // Enough that one button's highlight does not run into the next one's.
        .gap_1()
        .child(files)
        .child(git)
        .child(more),
    )
  }

  pub(super) fn render_toolbar_menu(
    &self,
    now: Instant,
    cx: &mut Context<Self>,
  ) -> Option<impl IntoElement> {
    let menu = self.toolbar_menu.as_ref()?;
    let folder = menu.folder.clone();
    let has_folder = folder.is_some();
    let editor = self.editors.first().cloned();
    let open_folder = folder.clone();
    let open_editor = folder.clone();
    let new_terminal = folder;
    let colors = self.colors(cx);
    let menu_colors = menu_colors(colors);
    let panel = menu_panel(self.menu_opacity(), colors)
      .w(px(MENU_MIN_WIDTH))
      .when(menu.shown.target() > 0.0, |panel| {
        panel.track_focus(&self.menu_focus).tab_group()
      })
      .on_key_down(cx.listener(Self::on_overlay_key))
      // A press on the button itself is the button's: it closes the menu with its own click.
      .on_mouse_down_out(cx.listener(|workspace, event: &MouseDownEvent, _, cx| {
        let on_button = workspace
          .more_bounds
          .borrow()
          .is_some_and(|button| button.contains(&event.position));
        if !on_button {
          workspace.close_toolbar_menu();
          cx.notify();
        }
      }))
      .child(
        menu_item_icon(
          "open-folder",
          icon(ICON_FOLDER_OPENED, colors.text_muted, IconSize::Small).into_any_element(),
          "Open folder",
          has_folder,
          menu_colors,
        )
        .when(has_folder, |item| {
          item.on_click(cx.listener(move |workspace, _, _, cx| {
            workspace.close_toolbar_menu();
            if let Some(folder) = &open_folder {
              editors::open_folder(std::path::Path::new(folder));
            }
            cx.notify();
          }))
        }),
      )
      .children(editor.map(|editor| {
        let label = format!("Open with {}", editor.name);
        let logo = editor.logo.clone().unwrap_or(ICON_CODE.into());
        let logo = icon(logo, colors.text_muted, IconSize::Small).into_any_element();
        menu_item_icon("open-editor", logo, &label, has_folder, menu_colors).when(
          has_folder,
          |item| {
            item.on_click(cx.listener(move |workspace, _, _, cx| {
              workspace.close_toolbar_menu();
              if let Some(folder) = &open_editor {
                editor.open(std::path::Path::new(folder));
              }
              cx.notify();
            }))
          },
        )
      }))
      .child(menu_separator(menu_colors))
      .child(
        menu_item_icon(
          "new-terminal",
          icon(ICON_TERMINAL, colors.text_muted, IconSize::Small).into_any_element(),
          "New terminal",
          has_folder,
          menu_colors,
        )
        .when(has_folder, |item| {
          item.on_click(cx.listener(move |workspace, _, window, cx| {
            workspace.close_toolbar_menu();
            workspace.new_tab_in(new_terminal.clone(), window, cx);
          }))
        }),
      )
      .child(menu_separator(menu_colors))
      .child(
        menu_item_icon(
          "settings",
          icon(ICON_SETTINGS, colors.text_muted, IconSize::Small).into_any_element(),
          "Settings",
          true,
          menu_colors,
        )
        .on_click(cx.listener(|workspace, _, _, cx| {
          workspace.close_toolbar_menu();
          cx.notify();
          cx.defer(open_settings);
        })),
      )
      .children(self.core_update().map(|plan| {
        menu_item("update-core", "Update herdr-core", true, menu_colors)
          .child(caption(plan.version.clone(), colors))
          .on_click(cx.listener(|workspace, _, _, cx| {
            workspace.close_toolbar_menu();
            cx.notify();
            cx.defer(|cx| open_settings_on(Section::Updates, cx));
          }))
      }));
    Some(deferred(
      anchored()
        .position(menu.position)
        .anchor(Anchor::BottomRight)
        .snap_to_window()
        .child(popup(
          panel,
          menu.shown.value(now),
          menu.shown.target() == 0.0,
          PopupSide::Above,
        )),
    ))
  }
}
