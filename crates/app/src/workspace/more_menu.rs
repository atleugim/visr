//! The menu in a pane's header for what to do with its terminal's folder.

use gpui::Anchor;
use ui::file_icons;

use super::keys_view::action_label;
use super::panes::measure;
use super::updates::update_dot;
use super::*;
use crate::instructions::{self, InstructionFile};

/// The gap between the button and its menu.
const MENU_GAP: f32 = 8.0;

/// The menu, for the folder the terminal was in when it opened.
pub(super) struct MoreMenu {
  /// The terminal whose header it opened from.
  address: String,
  /// Where it hangs from: its button's bottom right. `None` until the button is drawn.
  position: Option<Point<Pixels>>,
  folder: Option<String>,
  /// The instructions for agents that apply in it.
  instructions: Vec<InstructionFile>,
  /// The icon of the pane's Zoom button, which the menu offers when the header has no room for it.
  hidden_zoom: Option<&'static str>,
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
  /// click, as a new split or this menu; the panel looks it up on the background executor.
  pub(super) fn working_dir(&self) -> Option<String> {
    terminal_dir(&self.client, self.layout.focused()?)
  }

  /// Starts closing the menu, if it is open.
  pub(super) fn close_more_menu(&mut self) {
    if let Some(menu) = &mut self.more_menu {
      close(&mut menu.shown);
    }
  }

  /// Starts closing the menu when the pane it opened from is no longer the active one, as when its
  /// terminal ends: what it offers is for that terminal's folder.
  pub(super) fn retire_more_menu(&mut self) {
    let retired = self
      .more_menu
      .as_ref()
      .is_some_and(|menu| self.layout.focused() != Some(menu.address.as_str()));
    if retired {
      self.close_more_menu();
    }
  }

  /// Opens the active terminal's menu under its button, their right edges in line, or closes it
  /// when it is already open. Without a terminal there is no button, and so no menu.
  pub(super) fn toggle_more_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let Some(address) = self.layout.focused().map(str::to_string) else {
      return;
    };
    let is_open = self
      .more_menu
      .as_ref()
      .is_some_and(|menu| menu.shown.target() > 0.0);
    if is_open {
      self.close_more_menu();
      cx.notify();
      return;
    }
    self.close_menu();
    window.focus(&self.menu_focus, cx);
    let folder = self.working_dir();
    let instructions = folder
      .as_ref()
      .map(|folder| instructions::find(std::path::Path::new(folder)))
      .unwrap_or_default();
    self.more_menu = Some(MoreMenu {
      address,
      position: None,
      folder,
      instructions,
      hidden_zoom: None,
      shown: Tween::new(0.0, 1.0, Instant::now(), motion::duration()),
    });
    cx.notify();
  }

  /// Puts a menu that was just asked for under its button. When something covered the panes, the
  /// button is not drawn yet, or is still moving to its place: then it waits for the next frame.
  pub(super) fn place_more_menu(&mut self, now: Instant, window: &Window) {
    // Opened over a menu still waiting, what covers the panes would keep its button from ever
    // being drawn.
    if self.cover_open() {
      self.close_more_menu();
    }
    let zoom_icon = if self.zoomed().is_some() {
      ICON_RESTORE
    } else {
      ICON_EXPAND
    };
    let Some(menu) = self
      .more_menu
      .as_mut()
      .filter(|menu| menu.position.is_none() && menu.shown.target() > 0.0)
    else {
      return;
    };
    let moving = !self.panel_motion.done(now) || !self.sidebar.done(now);
    let button = self.more_bounds.borrow().get(&menu.address).copied();
    let Some(button) = button.filter(|_| !moving) else {
      window.request_animation_frame();
      return;
    };
    // The buttons that don't fit wrap to a row below, out of sight.
    menu.hidden_zoom = self
      .zoom_bounds
      .borrow()
      .get(&menu.address)
      .is_some_and(|zoom| zoom.top() > button.top())
      .then_some(zoom_icon);
    menu.position = Some(point(button.right(), button.bottom() + px(MENU_GAP)));
    menu.shown = Tween::new(0.0, 1.0, now, motion::duration());
  }

  /// The button in a pane's header that opens the menu for its terminal.
  pub(super) fn more_button(&self, address: &str, cx: &mut Context<Self>) -> AnyElement {
    let colors = self.colors(cx);
    let places = Rc::clone(&self.more_bounds);
    let measured = address.to_string();
    let target = address.to_string();
    icon_button(SharedString::from(format!("more-{address}")), colors)
      .child(icon(ICON_ELLIPSIS, colors.text_muted, IconSize::Small))
      .tooltip(tooltip("More"))
      .child(measure(move |bounds| {
        places.borrow_mut().insert(measured, bounds);
      }))
      .on_click(cx.listener(move |workspace, _, window, cx| {
        cx.stop_propagation();
        workspace.focus_pane(&target, window, cx);
        workspace.toggle_more_menu(window, cx);
      }))
      .into_any_element()
  }

  pub(super) fn render_more_menu(
    &self,
    now: Instant,
    cx: &mut Context<Self>,
  ) -> Option<impl IntoElement> {
    let menu = self.more_menu.as_ref()?;
    let position = menu.position?;
    let address = menu.address.clone();
    let folder = menu.folder.clone();
    let has_folder = folder.is_some();
    let editor = self.editor().cloned();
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
      .on_mouse_down_out(
        cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
          let on_button = workspace
            .more_bounds
            .borrow()
            .get(&address)
            .is_some_and(|button| button.contains(&event.position));
          if !on_button {
            workspace.close_more_menu();
            cx.notify();
          }
        }),
      )
      .when_some(menu.hidden_zoom, |panel, zoom_icon| {
        panel
          .child(
            menu_item_icon(
              "zoom-pane",
              icon(zoom_icon, colors.text_muted, IconSize::Small).into_any_element(),
              &action_label(Action::ZoomPane),
              true,
              menu_colors,
            )
            .on_click(cx.listener(|workspace, _, window, cx| {
              workspace.close_more_menu();
              workspace.run_action(Action::ZoomPane, window, cx);
              cx.notify();
            })),
          )
          .child(menu_separator(menu_colors))
      })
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
            workspace.close_more_menu();
            if let Some(folder) = &open_folder {
              editors::open_folder(std::path::Path::new(folder));
            }
            cx.notify();
          }))
        }),
      )
      .children(editor.map(|editor| {
        let label = format!("Open with {}", editor.name);
        let logo = icon(editor.logo.clone(), colors.text_muted, IconSize::Small).into_any_element();
        menu_item_icon("open-editor", logo, &label, has_folder, menu_colors).when(
          has_folder,
          |item| {
            item.on_click(cx.listener(move |workspace, _, _, cx| {
              workspace.close_more_menu();
              if let Some(folder) = &open_editor {
                editor.open(std::path::Path::new(folder));
              }
              cx.notify();
            }))
          },
        )
      }))
      .when(!menu.instructions.is_empty(), |panel| {
        let files = menu.instructions.clone();
        let file_icon = file_icons::file_icon(file_icons::file("AGENTS.md"));
        panel.child(
          menu_item_icon(
            "instructions",
            file_icon.into_any_element(),
            "Project instructions",
            true,
            menu_colors,
          )
          .on_click(cx.listener(move |workspace, _, window, cx| {
            workspace.close_more_menu();
            workspace.open_instructions(files.clone(), window, cx);
          })),
        )
      })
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
            workspace.close_more_menu();
            workspace.new_tab_in(new_terminal.clone(), window, cx);
          }))
        }),
      )
      // Its place is the foot of the sidebar; with the sidebar hidden, it is still in reach here.
      .when(!self.sidebar_open, |panel| {
        panel.child(menu_separator(menu_colors)).child(
          menu_item_icon(
            "settings",
            icon(ICON_SETTINGS, colors.text_muted, IconSize::Small).into_any_element(),
            "Settings",
            true,
            menu_colors,
          )
          .when(self.core_update().is_some(), |item| {
            item.child(update_dot(colors))
          })
          .on_click(cx.listener(|workspace, _, _, cx| {
            workspace.close_more_menu();
            cx.notify();
            workspace.open_settings_for_dot(cx);
          })),
        )
      });
    Some(deferred(
      anchored()
        .position(position)
        .anchor(Anchor::TopRight)
        .snap_to_window()
        .child(popup(
          panel,
          menu.shown.value(now),
          menu.shown.target() == 0.0,
          PopupSide::Below,
        )),
    ))
  }
}
