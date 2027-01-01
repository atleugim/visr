//! What the person can do: shortcuts, tabs, splits, the sidebar toggle and divider drags.

use std::path::Path;

use config::FontConfig;
use hc_client::chan::Receiver;

use super::document::keeps_document;
use super::more_menu::terminal_dir;
use super::*;
use crate::unshifted::unshifted;

impl Workspace {
  /// A new tab, its shell starting in `cwd` (the default one when `None`).
  pub(super) fn new_tab_in(
    &mut self,
    cwd: Option<String>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if self.open_tab(Vec::new(), cwd, cx) {
      // The More menu's new tab comes this way: it would open hidden behind the graph.
      self.close_graph();
      self.changed(window, cx);
    }
  }

  /// Opens a new tab in each folder the system hands over, and brings the window to the front.
  /// Anything that isn't a folder is left out.
  pub(super) fn open_folders(
    folders: Receiver<PathBuf>,
    window: &Window,
    cx: &mut Context<Self>,
  ) -> Task<()> {
    cx.spawn_in(window, async move |this, cx| {
      while let Ok(folder) = folders.recv_async().await {
        let opened = this.update_in(cx, |workspace, window, cx| {
          cx.activate(true);
          window.activate_window();
          if folder.is_dir() {
            workspace.open_folder(&folder, window, cx);
          }
        });
        if opened.is_err() {
          break;
        }
      }
    })
  }

  /// Starts a shell in `folder`, in a new tab outside the sidebar's folders: what comes from the
  /// system has nothing to do with the one that is active.
  fn open_folder(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
    let cwd = folder.to_string_lossy().into_owned();
    let size = self.new_tab_size(cx);
    if let Some(address) = self.start(Vec::new(), size, Some(cwd)) {
      self.layout.new_tab(&address);
      self.close_graph();
      self.changed(window, cx);
    }
  }

  /// What a new tab's program should first think its pane is.
  fn new_tab_size(&self, cx: &App) -> Option<(u16, u16)> {
    self
      .new_pane_cells(None, cx)
      .or_else(|| self.focused_size(cx))
  }

  /// Starts a shell in a new tab in the selected sidebar folder, where that folder's terminals are
  /// working. An empty folder has no such place, so it starts in the default one.
  pub(super) fn new_tab_in_folder(
    &mut self,
    folder: FolderId,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if self.layout.folder(folder).is_none() {
      return;
    }
    let cwd = self
      .layout
      .working_terminal(folder)
      .and_then(|address| terminal_dir(&self.client, address));
    let size = self.new_tab_size(cx);
    if let Some(address) = self.start(Vec::new(), size, cwd) {
      self.layout.new_tab_in_folder(&address, folder);
      self.close_graph();
      self.changed(window, cx);
    }
  }

  /// A new tab running `argv` (the shell when empty) in `cwd` (the default one when `None`),
  /// sized from the layout. Says whether it started.
  pub(super) fn open_tab(&mut self, argv: Vec<String>, cwd: Option<String>, cx: &App) -> bool {
    let size = self.new_tab_size(cx);
    let Some(address) = self.start(argv, size, cwd) else {
      return false;
    };
    self.layout.new_tab_in_active_folder(&address);
    true
  }

  /// The focused pane's size in cells, for when the layout's area is not measured yet.
  fn focused_size(&self, cx: &App) -> Option<(u16, u16)> {
    self.focused_view().map(|view| view.read(cx).size())
  }

  /// The cells a new pane will hold once the layout settles: a split of the focused pane, or a
  /// whole tab when `split` is `None`. Worked out from the layout rather than read off the
  /// focused grid, which is stale while panes move or one is zoomed. A little under, never over:
  /// a shell that starts wider than its pane prints a stray `%` and a blank line.
  fn new_pane_cells(&self, split: Option<Axis>, cx: &App) -> Option<(u16, u16)> {
    let area = (*self.panes_area.borrow())?;
    // The area as it will be once the sidebar and the panel stop moving.
    let now = Instant::now();
    let still_to_go = |drawn: f32, shown: f32, open: bool| drawn * (shown - f32::from(open));
    let width = f32::from(area.size.width)
      + still_to_go(
        self.sidebar_drawn,
        self.sidebar.value(now),
        self.sidebar_open,
      )
      + still_to_go(
        self.panel_drawn,
        self.panel_motion.value(now),
        self.panel.is_some(),
      );
    let area = (width, f32::from(area.size.height));
    let (width, height) = match split {
      None => area,
      Some(axis) => {
        let focused = self.layout.focused()?;
        let (width, height) = self
          .layout
          .active()?
          .root
          .extent_of(focused, area, DIVIDER_WIDTH)?;
        match axis {
          Axis::Horizontal => ((width - DIVIDER_WIDTH) / 2.0, height),
          Axis::Vertical => (width, (height - DIVIDER_WIDTH) / 2.0),
        }
      }
    };
    let (cell_width, line_height) = self.focused_view()?.read(cx).cell_size();
    let cols = ((width - PANE_CHROME_WIDTH) / cell_width).floor() - 1.0;
    let rows = ((height - PANE_CHROME_HEIGHT) / line_height).floor();
    Some((cols.max(1.0) as u16, rows.max(1.0) as u16))
  }

  pub(super) fn focused_view(&self) -> Option<Entity<TerminalView>> {
    let focused = self.layout.focused()?;
    self.panes.get(focused).map(|pane| pane.view.clone())
  }

  /// The row a numbered shortcut opens, if it opens one: as a click on it, an ended terminal's
  /// row opens nothing.
  fn numbered_row(&self, number: usize) -> Option<Entry> {
    let items = self.sidebar_items();
    let entry = app_state::sidebar::numbered_row(&items, number)?;
    let opens = match entry {
      Entry::Tab { .. } => true,
      Entry::Loose(address) => self
        .terminals
        .get(address)
        .is_some_and(|terminal| terminal.state == TerminalState::Live),
    };
    opens.then(|| entry.clone())
  }

  /// Does what a shortcut or a button asks for. With the keyboard in the side panel, it stays there
  /// unless `action` is about being somewhere else.
  pub(super) fn run_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
    if keeps_panel_focus(action) && self.panel_focused(window) {
      self.keep_overlay_focus(window, cx, |workspace, window, cx| {
        workspace.act(action, window, cx);
      });
    } else {
      self.act(action, window, cx);
    }
  }

  fn act(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
    // A number with no row to open changes nothing, not even the graph over the panes.
    if let Action::SelectTab(number) = action
      && self.numbered_row(number).is_none()
    {
      return;
    }
    // The panes are hidden behind the graph or a document: nothing may act on one the person
    // can't see.
    if self.cover_open() {
      match graph_effect(action) {
        GraphEffect::CloseGraphOnly => {
          // Only what is on top.
          if self.graph_open() {
            self.close_graph();
          } else {
            self.close_document();
          }
          self.changed(window, cx);
          return;
        }
        GraphEffect::CloseGraphFirst => {
          if keeps_document(action) {
            self.close_graph();
          } else {
            self.close_cover();
          }
          // Not every action below ends in `changed`: the window redraws without the graph, and the
          // terminal takes the keyboard back.
          cx.notify();
          self.sync_panes(window, cx);
        }
        GraphEffect::Ignored => return,
        GraphEffect::Unaffected => {}
      }
    }
    match action {
      Action::Copy => {
        if let Some(view) = self.focused_view() {
          view.update(cx, |view, cx| view.copy(cx));
        }
        return;
      }
      Action::Paste => {
        if let Some(view) = self.focused_view() {
          view.update(cx, |view, cx| view.paste(cx));
        }
        return;
      }
      Action::IncreaseFontSize => {
        self.zoom_font(self.font_zoom + 1.0, window, cx);
        return;
      }
      Action::DecreaseFontSize => {
        self.zoom_font(self.font_zoom - 1.0, window, cx);
        return;
      }
      Action::ResetFontSize => {
        self.zoom_font(0.0, window, cx);
        return;
      }
      Action::ReloadTheme => {
        self.reload_theme(window, cx);
        return;
      }
      Action::ToggleFiles => {
        self.toggle_panel(Panel::Files, cx);
        return;
      }
      Action::ToggleChanges => {
        self.toggle_panel(Panel::Changes, cx);
        return;
      }
      Action::ToggleInstructions => {
        self.toggle_instructions(window, cx);
        return;
      }
      Action::OpenInEditor => {
        self.open_document_in_editor();
        return;
      }
      Action::FocusPanel => {
        self.toggle_panel_focus(window, cx);
        return;
      }
      Action::OpenMoreMenu => {
        self.toggle_more_menu(window, cx);
        return;
      }
      Action::OpenTabMenu => {
        self.toggle_tab_menu(window, cx);
        return;
      }
      Action::FocusNotifications => {
        self.toggle_notices_focus(window, cx);
        return;
      }
      Action::OpenNotification => {
        self.open_latest_notice(window, cx);
        return;
      }
      Action::OpenSettings => {
        // Deferred: a window can't be opened or brought forward while this one is being updated.
        cx.defer(open_settings);
        return;
      }
      Action::Quit => {
        cx.quit();
        return;
      }
      Action::NewTab => {
        self.open_tab(Vec::new(), None, cx);
      }
      Action::SplitRight | Action::SplitDown => {
        // A new pane belongs beside the others, so the tab shows them all again.
        self.zoom = None;
        let axis = if action == Action::SplitRight {
          Axis::Horizontal
        } else {
          Axis::Vertical
        };
        let size = self
          .new_pane_cells(Some(axis), cx)
          .or_else(|| self.focused_size(cx).map(|size| split_size(size, axis)));
        if let Some(address) = self.start(Vec::new(), size, self.working_dir()) {
          self.layout.split(axis, &address);
          // The new pane grows out of the one it splits.
          let path = self
            .layout
            .active()
            .and_then(|tab| tab.root.path_to(&address));
          if let Some(mut path) = path
            && path.pop().is_some()
          {
            let tween = Tween::new(1.0, 0.5, Instant::now(), motion::duration());
            self.split_motion = Some((address, path, tween));
          }
        }
      }
      Action::ClosePane => {
        self.close_focused(window, cx);
        return;
      }
      Action::CloseTab => {
        self.close_active_tab(window, cx);
        return;
      }
      Action::FocusNext => self.layout.focus_next(),
      Action::FocusPrev => self.layout.focus_prev(),
      Action::SelectTab(number) => match self.numbered_row(number) {
        Some(Entry::Tab { index, .. }) => self.layout.select_tab(index),
        Some(Entry::Loose(address)) => self.layout.show(&address),
        None => {}
      },
      Action::ToggleSidebar => self.toggle_sidebar(),
      Action::ToggleGraph => self.toggle_graph(window, cx),
      Action::ZoomPane => {
        if let Some(focused) = self.layout.focused().map(str::to_string) {
          self.toggle_zoom(&focused, window, cx);
        }
      }
      Action::MoveTabUp | Action::MoveTabDown => {
        if let Some(row) = self.layout.focused().map(str::to_string) {
          let direction = if action == Action::MoveTabUp {
            Direction::Up
          } else {
            Direction::Down
          };
          self.move_row(&row, direction);
        }
      }
      Action::MoveToNewFolder => {
        if let Some(row) = self.layout.focused().map(str::to_string) {
          // The new folder's name is edited in the sidebar, so it has to be in sight.
          if !self.sidebar_open {
            self.toggle_sidebar();
          }
          self.move_to_new_folder(&row, window, cx);
        }
      }
      Action::NewFolder => {
        if !self.sidebar_open {
          self.toggle_sidebar();
        }
        self.new_folder(window, cx);
      }
      Action::TogglePin => {
        if let Some(row) = self.active_row() {
          self.toggle_pin(&SidebarKey::Row(row));
        }
      }
      Action::ToggleFolder => {
        if let Some(id) = self.active_folder() {
          self.layout.toggle_folder(id);
        }
      }
      Action::RemoveFromFolder => {
        if let Some(row) = self.layout.focused().map(str::to_string) {
          self.remove_from_folder(&row);
        }
      }
    }
    self.changed(window, cx);
  }

  /// The terminals' font as drawn: the config's, at the size the shortcuts left it.
  pub(super) fn drawn_font(&self) -> FontConfig {
    self.config.font.resized(self.font_zoom)
  }

  /// Draws every terminal, in sight or not, in the current font.
  pub(super) fn show_font(&self, window: &mut Window, cx: &mut Context<Self>) {
    let font = self.drawn_font();
    for pane in self.panes.values() {
      pane
        .view
        .update(cx, |view, cx| view.set_font(&font, window, cx));
    }
  }

  /// Draws the terminals `pixels` away from the config's font size, as far as sizes go.
  pub(super) fn zoom_font(&mut self, pixels: f32, window: &mut Window, cx: &mut Context<Self>) {
    // What was really added, so the way back from a limit starts at once.
    self.font_zoom = self.config.font.resized(pixels).size - self.config.font.size;
    self.show_font(window, cx);
    cx.notify();
  }

  /// Comes in from a curtain of the window's color, for the setup to hand over to it.
  pub(crate) fn fade_in(&mut self) {
    self.entrance = Tween::new(0.0, 1.0, Instant::now(), motion::duration());
  }

  pub(super) fn toggle_sidebar(&mut self) {
    self.sidebar_open = !self.sidebar_open;
    let target = if self.sidebar_open { 1.0 } else { 0.0 };
    self.sidebar = self
      .sidebar
      .retarget(target, Instant::now(), motion::duration());
  }

  /// Runs before the focused terminal sees the key, so shortcuts never reach the program.
  pub(super) fn on_key_down(
    &mut self,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    // A row or folder being renamed is a text field: cmd-c, cmd-v and the rest are its own.
    if self.renaming.is_some() {
      return;
    }
    let keys = &self.config.keys;
    let keystroke = &event.keystroke;
    let base = input::shifted_base(keystroke, window.modifiers(), unshifted);
    let action = keys
      .action(&input::bound_press(keystroke, base, keys))
      // With the graph view off its keys are the terminal's.
      .filter(|action| *action != Action::ToggleGraph || self.config.graph_view);
    if let Some(action) = action {
      cx.stop_propagation();
      // These two close a menu themselves, or a second press would open it again.
      if !matches!(action, Action::OpenMoreMenu | Action::OpenTabMenu) {
        self.close_menus();
        cx.notify();
      }
      self.run_action(action, window, cx);
      return;
    }
    // Shift is let through, as it types + on many keyboards.
    let modifiers = gpui::Modifiers {
      shift: false,
      ..keystroke.modifiers
    };
    if self.cover_open()
      && !self.overlay_focused(window, cx)
      && !modifiers.modified()
      && (if self.graph_open() {
        self.graph_key(&keystroke.key, window, cx)
      } else {
        self.document_key(keystroke, window, cx)
      })
    {
      cx.stop_propagation();
    }
  }

  pub(super) fn on_drag_move(
    &mut self,
    event: &MouseMoveEvent,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if self.drag_edge(event, f32::from(window.viewport_size().width), cx) {
      return;
    }
    let Some((path, axis)) = &self.dragging else {
      return;
    };
    if event.pressed_button != Some(MouseButton::Left) {
      self.dragging = None;
      cx.notify();
      return;
    }
    let Some(bounds) = self.split_bounds.borrow().get(path).copied() else {
      return;
    };
    let ratio = match axis {
      Axis::Horizontal => (event.position.x - bounds.origin.x) / bounds.size.width,
      Axis::Vertical => (event.position.y - bounds.origin.y) / bounds.size.height,
    };
    let path = path.clone();
    self.layout.set_ratio(&path, ratio);
    cx.notify();
  }

  pub(super) fn on_drag_end(
    &mut self,
    _event: &MouseUpEvent,
    _window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if self.edge_drag.take().is_some() {
      cx.notify();
    }
    if self.dragging.take().is_some() {
      self.save();
      cx.notify();
    }
  }
}

/// Whether `action` leaves the keyboard in the side panel when it is there: it changes how things
/// look or where they are, and doesn't go to a terminal, a name to type or anything it opens.
fn keeps_panel_focus(action: Action) -> bool {
  matches!(
    action,
    Action::ToggleSidebar
      | Action::TogglePin
      | Action::ToggleFolder
      | Action::RemoveFromFolder
      | Action::MoveTabUp
      | Action::MoveTabDown
      | Action::ZoomPane
      | Action::IncreaseFontSize
      | Action::DecreaseFontSize
      | Action::ResetFontSize
      | Action::ReloadTheme
  )
}
