//! The sidebar: its rows and folders, the context menus, renaming and reordering.

use ui::button::{IconButtonStyle, icon_button_with_style};
use ui::row::RowReveal;
use ui::status::{StatusDot, StatusMark};
use ui::text_field::field_frame;
use ui::tokens::{ControlSize, SIDEBAR_ACTION_SIZE};

use super::keys_view::action_label;
use super::update_watch::update_dot;
use super::*;

/// The name a folder starts with, until its rename ends.
const NEW_FOLDER_NAME: &str = "New folder";

/// What a row does when opened, with the workspace it acts on.
type OnOpen = Box<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// One sidebar line's content, a row's or a folder's: what `sidebar_row` draws.
struct SidebarRow {
  key: SidebarKey,
  icon: AnyElement,
  name: String,
  /// `None` keeps the dot's room empty.
  dot: Option<Indicator>,
  /// How many rows need a person, shown before the dot as a second cue besides its color. Only
  /// folders set it.
  blocked: Option<String>,
  is_active: bool,
  is_live: bool,
  /// Indents the row under its folder's name.
  in_folder: bool,
  /// What clicking the row does.
  on_open: Option<OnOpen>,
  /// Drawn before a folder's graph button.
  add_button: Option<AnyElement>,
  /// Drawn just before a session's dot, or before a folder's.
  graph_button: Option<AnyElement>,
}

fn indicator_mark(indicator: Indicator) -> StatusMark {
  match indicator {
    Indicator::Quiet => StatusMark::Idle,
    Indicator::Working => StatusMark::Working,
    Indicator::NeedsYou => StatusMark::NeedsYou,
    Indicator::Done => StatusMark::Done,
    Indicator::Finished => StatusMark::Ended,
  }
}

/// The sidebar's lines, including the rows inside closed folders.
pub(super) fn sidebar_keys(items: &[SidebarItem]) -> HashSet<SidebarKey> {
  let mut keys = HashSet::new();
  for item in items {
    match item {
      SidebarItem::Row { entry, .. } => keys.extend(row_key(entry)),
      SidebarItem::Folder(folder) => {
        keys.insert(SidebarKey::Folder(folder.id));
        keys.extend(folder.rows.iter().filter_map(row_key));
      }
    }
  }
  keys
}

impl Workspace {
  /// Where subagents show: in the sidebar when there is no graph to find them in.
  pub(super) fn subagents(&self) -> Subagents {
    if self.config.graph_view {
      Subagents::InGraph
    } else {
      Subagents::Listed
    }
  }

  /// The sidebar's lines, in order.
  pub(super) fn sidebar_items(&self) -> Vec<SidebarItem> {
    sidebar_items(
      &self.layout,
      &self.terminals,
      self.subagents(),
      graph::runs_agent,
    )
  }

  /// The active tab's row: its first terminal, or the session its subagent works for when the
  /// subagent has no row.
  pub(super) fn active_row(&self) -> Option<String> {
    if self.subagents() == Subagents::InGraph
      && let Some(owner) = active_owner(&self.layout, &self.terminals, graph::runs_agent)
    {
      return Some(owner.to_string());
    }
    let tab = self.layout.active()?;
    tab.root.leaves().first().map(|first| first.to_string())
  }

  /// The row a terminal is in, at the top level or in a folder.
  pub(super) fn find_row(&self, row: &str) -> Option<Entry> {
    find_row(&self.sidebar_items(), row).cloned()
  }

  /// The folder the active tab is in, if any.
  pub(super) fn active_folder(&self) -> Option<FolderId> {
    let row = self.active_row()?;
    folder_of(&self.sidebar_items(), &row)
  }

  /// Pins the top-level line that is or holds `line`, so a row in a folder pins its folder, or
  /// unpins it.
  pub(super) fn toggle_pin(&mut self, line: &SidebarKey) {
    let items = self.sidebar_items();
    let holds = |entry: &Entry| matches!(line, SidebarKey::Row(row) if entry.terminals().contains(&row.as_str()));
    let top = items.iter().find(|item| match item {
      SidebarItem::Row { entry, .. } => holds(entry),
      SidebarItem::Folder(folder) => {
        *line == SidebarKey::Folder(folder.id) || folder.rows.iter().any(holds)
      }
    });
    if let Some(top) = top {
      self.layout.set_pinned(top, !top.pinned());
    }
  }

  /// Moves a row one step, into and out of folders as it meets their edges; nothing when it
  /// can't move.
  pub(super) fn move_row(&mut self, row: &str, direction: Direction) {
    self.edit_sidebar_row(row, |items| moved_row(items, row, direction));
  }

  /// Moves a row into a new folder and starts naming the folder. The folder takes the row's
  /// place, or goes right after its folder when the row is already in one.
  pub(super) fn move_to_new_folder(
    &mut self,
    row: &str,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let id = self.layout.next_folder_id();
    if self.edit_sidebar_row(row, |items| {
      moved_to_new_folder(items, row, id, NEW_FOLDER_NAME)
    }) {
      self.start_rename(SidebarKey::Folder(id), window, cx);
    }
  }

  /// Adds an empty folder at the end of the sidebar, and starts naming it.
  pub(super) fn new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let id = self.layout.next_folder_id();
    self.edit_sidebar(|items| Some(with_new_folder(items, id, NEW_FOLDER_NAME)));
    self.start_rename(SidebarKey::Folder(id), window, cx);
  }

  /// Moves a row to the end of a folder, and opens it.
  pub(super) fn move_to_folder(&mut self, row: &str, id: FolderId) {
    self.edit_sidebar(|items| moved_to_folder(items, row, id));
  }

  /// Moves a row out of its folder, to right below it.
  pub(super) fn remove_from_folder(&mut self, row: &str) {
    self.edit_sidebar_row(row, |items| removed_from_folder(items, row));
  }

  /// Swaps a folder with the line next to it at the top level.
  pub(super) fn move_folder(&mut self, id: FolderId, direction: Direction) {
    self.edit_sidebar(|items| moved_folder(items, id, direction));
  }

  /// Lays out the sidebar as `edit` rearranges it; says whether the edit could happen. The
  /// caller runs `changed`, which saves it.
  pub(super) fn edit_sidebar(
    &mut self,
    edit: impl FnOnce(&[SidebarItem]) -> Option<Vec<SidebarItem>>,
  ) -> bool {
    let subagents = self.subagents();
    app_state::sidebar::edit_sidebar(
      &mut self.layout,
      &self.terminals,
      subagents,
      graph::runs_agent,
      edit,
    )
  }

  /// Keyboard edits of the active hidden tab use its own saved row, not its visible owner's.
  fn edit_sidebar_row(
    &mut self,
    row: &str,
    edit: impl FnOnce(&[SidebarItem]) -> Option<Vec<SidebarItem>>,
  ) -> bool {
    let subagents = self.subagents();
    app_state::sidebar::edit_sidebar_row(
      &mut self.layout,
      &self.terminals,
      subagents,
      graph::runs_agent,
      row,
      edit,
    )
  }

  /// Puts a field over a row's or a folder's name, starting from that name. The field keeps the
  /// keyboard until the rename ends, through any `changed` in between.
  pub(super) fn start_rename(
    &mut self,
    key: SidebarKey,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let text = match &key {
      SidebarKey::Row(row) => self
        .find_row(row)
        .map(|entry| entry_label(&self.layout, &self.terminals, &entry)),
      SidebarKey::Folder(id) => self.layout.folder(*id).map(|folder| folder.name.clone()),
    };
    let Some(text) = text else {
      return;
    };
    // The sidebar's own font, not the terminal's.
    let family = crate::ui_font_family(window, cx);
    let colors = Colors::active(cx);
    let field_colors = TextFieldColors {
      text: colors.text,
      selection: colors.selection,
      cursor: colors.text,
    };
    let field = cx.new(|cx| TextField::new(&text, family, field_colors, cx));
    field.update(cx, |field, cx| field.focus(window, cx));
    let events = cx.subscribe_in(&field, window, |workspace, _, event, window, cx| {
      let name = match event {
        FieldEvent::Submit(name) => Some(name.clone()),
        FieldEvent::Cancel => None,
      };
      workspace.finish_rename(name, window, cx);
    });
    self.renaming = Some(Renaming {
      key,
      field,
      _events: events,
    });
    cx.notify();
  }

  /// Ends the rename, keeping `name` if there is one, and hands the keyboard back to the pane.
  pub(super) fn finish_rename(
    &mut self,
    name: Option<String>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let Some(renaming) = self.renaming.take() else {
      return;
    };
    if let Some(name) = name {
      match renaming.key {
        SidebarKey::Row(row) => {
          if let Some(entry) = self.find_row(&row) {
            self.layout.rename(&entry, &name);
          }
        }
        SidebarKey::Folder(id) => self.layout.rename_folder(id, &name),
      }
    }
    self.changed(window, cx);
  }

  /// Opens a sidebar menu at `position`, fading in.
  fn open_menu(
    &mut self,
    position: Point<Pixels>,
    target: MenuTarget,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    self.close_menus();
    window.focus(&self.menu_focus, cx);
    self.menu = Some(SidebarMenu {
      position,
      target,
      shown: Tween::new(0.0, 1.0, Instant::now(), motion::duration()),
      scroll: ScrollHandle::new(),
      lines: RefCell::default(),
    });
    cx.notify();
  }

  /// Opens the menu of the active tab's row, or closes it. The row is brought in sight first, as
  /// its name is edited there.
  pub(super) fn toggle_tab_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let is_open = self
      .menu
      .as_ref()
      .is_some_and(|menu| menu.shown.target() > 0.0);
    if is_open {
      self.close_menu();
      cx.notify();
      return;
    }
    if self.active_tab_key().is_none() {
      return;
    }
    if !self.sidebar_open {
      self.toggle_sidebar();
    }
    if let Some(folder) = self.active_folder().filter(|id| self.is_collapsed(*id)) {
      self.layout.toggle_folder(folder);
      self.save();
    }
    self.close_menus();
    self.tab_menu_wanted = true;
    // Keys pressed until the menu opens are for it, not for the terminal.
    window.focus(&self.menu_focus, cx);
    cx.notify();
  }

  /// Opens the menu that [`Self::toggle_tab_menu`] asked for, under its row and with the row in
  /// view. Until the row is drawn where it will stay, it waits for the next frame.
  pub(super) fn open_wanted_tab_menu(
    &mut self,
    now: Instant,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if !self.tab_menu_wanted {
      return;
    }
    let hidden = !self.sidebar_open
      || self
        .active_folder()
        .is_some_and(|folder| self.is_collapsed(folder));
    let Some(key) = self.active_tab_key().filter(|_| !hidden) else {
      self.tab_menu_wanted = false;
      return;
    };
    let moving = self.folder_motion.values().any(|tween| !tween.done(now));
    let row = *self.active_row_bounds.borrow();
    let Some(row) = row.filter(|_| !moving) else {
      window.request_animation_frame();
      return;
    };
    let view = self.sidebar_scroll.bounds();
    let shift = shift_into_view((row.top(), row.bottom()), (view.top(), view.bottom()));
    let offset = self.sidebar_scroll.offset();
    self
      .sidebar_scroll
      .set_offset(point(offset.x, offset.y + shift));
    let position = point(row.left() + px(HEADER_PADDING), row.bottom() + shift);
    self.open_menu(position, MenuTarget::Line(key), window, cx);
  }

  /// The active tab's row, known as its line in the sidebar is.
  fn active_tab_key(&self) -> Option<SidebarKey> {
    row_key(&self.find_row(&self.active_row()?)?)
  }

  fn is_collapsed(&self, folder: FolderId) -> bool {
    self
      .layout
      .folder(folder)
      .is_some_and(|folder| folder.collapsed)
  }

  /// Draws the parts every sidebar line shares, with its menu and its name to edit. Only a row
  /// has a close button; a folder's line has its graph button there, or else its + button, so
  /// the last one always lines up.
  fn sidebar_row(&self, content: SidebarRow, cx: &mut Context<Self>) -> AnyElement {
    let colors = self.colors(cx);
    let SidebarRow {
      key,
      icon,
      name,
      dot: indicator,
      blocked,
      is_active,
      is_live,
      in_folder,
      on_open,
      add_button,
      graph_button,
    } = content;
    let (id, row) = match &key {
      SidebarKey::Row(row) => (format!("row-{row}"), Some(row.clone())),
      SidebarKey::Folder(folder) => (format!("folder-{folder}"), None),
    };
    let id = ElementId::Name(SharedString::from(id));
    let dim = colors.text_muted;
    let renaming = self
      .renaming
      .as_ref()
      .filter(|renaming| renaming.key == key);
    // The line being renamed stays put, so the mouse can select text in its field.
    let dragged = renaming.is_none().then(|| DraggedLine {
      key: key.clone(),
      name: name.clone().into(),
    });
    let marker = match self.shown_drop_spot(cx) {
      Some(DropSpot::Before(line)) if *line == key => {
        Some(drop_marker(DropEdge::Top, in_folder, colors))
      }
      Some(DropSpot::After(line)) if *line == key => {
        Some(drop_marker(DropEdge::Bottom, in_folder, colors))
      }
      Some(DropSpot::Into(folder)) if key == SidebarKey::Folder(*folder) => {
        Some(drop_outline(colors))
      }
      _ => None,
    };
    let over = key.clone();
    let hovering = key.clone();
    let label = match renaming {
      Some(renaming) => {
        let field = renaming.field.clone();
        field_frame("rename", ControlSize::Small, true, colors)
          .on_mouse_down_out(cx.listener(move |workspace, _, window, cx| {
            let name = field.read(cx).text().to_string();
            workspace.finish_rename(Some(name), window, cx);
          }))
          .flex_1()
          .min_w_0()
          // The row's own text size, so the name doesn't change as it is edited.
          .text_size(px(TEXT_SM))
          .child(div().flex_1().h_full().py_1().child(renaming.field.clone()))
          .into_any_element()
      }
      None => div()
        .flex_1()
        .min_w_0()
        .truncate()
        .when(!is_live, |name| name.text_color(dim))
        .child(name)
        .into_any_element(),
    };
    let has_dot = indicator.is_some();
    let status = StatusDot::new((id.clone(), "dot"), indicator.map(indicator_mark));
    // A session's dot and graph button sit where its close button goes while that is hidden. A
    // folder's dot comes last, so it lines up with theirs, and its buttons sit in its place while
    // it has none.
    let trailing = match row {
      Some(closing) => {
        let button = icon_button_with_style(
          SharedString::from(format!("close-{closing}")),
          IconButtonStyle::Sidebar { selected: false },
          colors,
        )
        .tooltip(tooltip(if is_live {
          "Close"
        } else {
          "Remove from the list"
        }))
        .child(small_icon(ICON_CLOSE, dim, IconSize::Small))
        .on_click(cx.listener(move |workspace, _, window, cx| {
          cx.stop_propagation();
          workspace.close_row(&closing, window, cx);
        }));
        // A live row shows its close button on hover only; a finished one always offers it.
        let shown = !is_live || self.hovered_line.as_ref() == Some(&key);
        let reveal = RowReveal::new(
          (id.clone(), "close-room"),
          SIDEBAR_ACTION_SIZE,
          shown,
          button,
        )
        .children(graph_button)
        .child(status);
        reveal.into_any_element()
      }
      None => {
        // The graph button's room is kept, so the + doesn't move when an agent starts.
        let graph = graph_button.or_else(|| {
          self
            .config
            .graph_view
            .then(|| action_slot().into_any_element())
        });
        let add = add_button.unwrap_or_else(|| action_slot().into_any_element());
        let reveal = RowReveal::new(
          (id.clone(), "dot-room"),
          SIDEBAR_ACTION_SIZE,
          has_dot,
          status,
        )
        .child(add)
        .children(graph);
        reveal.into_any_element()
      }
    };
    let blocked = matches!(key, SidebarKey::Folder(_)).then(|| {
      action_slot()
        .flex()
        .justify_end()
        .children(blocked.map(|count| badge(count, BadgeTone::NeedsYou, colors)))
    });
    let is_active_tab = is_active && matches!(key, SidebarKey::Row(_));
    let measured = is_active_tab.then(|| {
      let store = Rc::clone(&self.active_row_bounds);
      panes::measure(move |bounds| *store.borrow_mut() = Some(bounds))
    });
    list_row(id, RowSize::Regular, is_active, colors)
      .mx_2()
      .group("row")
      .when_some(on_open, |line, on_open| {
        line.on_click(cx.listener(move |workspace, _, window, cx| on_open(workspace, window, cx)))
      })
      .on_hover(cx.listener(move |workspace, hovered: &bool, _, cx| {
        workspace.hover_line(&hovering, *hovered, cx);
      }))
      .when_some(dragged, |line, dragged| line.on_drag(dragged, drag_preview))
      .on_drag_move(cx.listener(
        move |workspace, event: &DragMoveEvent<DraggedLine>, _, cx| {
          workspace.aim_over(&over, event, cx);
        },
      ))
      .on_mouse_down(
        MouseButton::Right,
        cx.listener(move |workspace, event: &MouseDownEvent, window, cx| {
          // This line's menu only: the sidebar's own is for the space around the lines.
          cx.stop_propagation();
          workspace.open_menu(event.position, MenuTarget::Line(key.clone()), window, cx);
        }),
      )
      .children(measured)
      .when(in_folder, |line| line.child(indent()))
      .child(icon)
      .child(label)
      .children(blocked)
      .child(trailing)
      .children(marker)
      .into_any_element()
  }

  /// Records that the pointer entered or left a sidebar line, so the line shows its close button
  /// only while the pointer is over it.
  fn hover_line(&mut self, key: &SidebarKey, hovered: bool, cx: &mut Context<Self>) {
    let next = hovered_after(self.hovered_line.as_ref(), key, hovered);
    if self.hovered_line != next {
      self.hovered_line = next;
      cx.notify();
    }
  }

  /// The dot a row shows; see `row_indicator` and `shown_dot`. A subagent that needs a person
  /// shows on its session's row while it has none of its own.
  fn row_dot(&self, entry: &Entry) -> Option<Indicator> {
    if self.subagents() == Subagents::InGraph && has_blocked_subagent(entry, &self.terminals) {
      return Some(Indicator::NeedsYou);
    }
    let indicator = row_indicator(entry, &self.terminals);
    let runs_agent = || {
      let members = entry.terminals().into_iter();
      members
        .filter_map(|address| self.terminals.get(address))
        .any(graph::runs_agent)
    };
    shown_dot(indicator, runs_agent)
  }

  /// Whether the row is the active tab's, or the session's whose subagent is open.
  fn is_active_row(&self, entry: &Entry) -> bool {
    self
      .active_row()
      .is_some_and(|row| entry.terminals().contains(&row.as_str()))
  }

  /// The graph button of a row whose session has subagents.
  fn row_graph_button(&self, entry: &Entry, cx: &mut Context<Self>) -> Option<AnyElement> {
    let first = entry.terminals().first()?.to_string();
    let shown = self.config.graph_view && has_subagents(entry, &self.terminals);
    shown.then(|| self.graph_button(Scope::Row(first), cx))
  }

  /// The graph button of a folder with an agent to show, or whose graph is open, so it can be
  /// closed from here.
  fn folder_graph_button(
    &self,
    folder: &SidebarFolder,
    cx: &mut Context<Self>,
  ) -> Option<AnyElement> {
    let scope = Scope::Folder(folder.id);
    let shown = self.shows_graph_of(&scope)
      || app_state::graph::has_agents(&folder.rows, &self.terminals, graph::runs_agent);
    shown.then(|| self.graph_button(scope, cx))
  }

  pub(super) fn render_tab_row(
    &self,
    entry: &Entry,
    index: usize,
    in_folder: bool,
    cx: &mut Context<Self>,
  ) -> AnyElement {
    let colors = Colors::active(cx);
    let members = entry.terminals();
    let icon = if members.len() > 1 {
      stack_icon(StackColors {
        shell: shell_colors(colors),
        behind: colors.border_focused,
        outline: colors.surface,
      })
    } else {
      shell_icon(shell_colors(colors)).into_any_element()
    };
    let content = SidebarRow {
      key: SidebarKey::Row(
        members
          .first()
          .map(|first| first.to_string())
          .unwrap_or_default(),
      ),
      icon,
      name: entry_label(&self.layout, &self.terminals, entry),
      dot: self.row_dot(entry),
      blocked: None,
      is_active: self.is_active_row(entry),
      is_live: true,
      in_folder,
      on_open: Some(Box::new(move |workspace, window, cx| {
        workspace.close_graph();
        workspace.layout.select_tab(index);
        workspace.changed(window, cx);
      })),
      add_button: None,
      graph_button: self.row_graph_button(entry, cx),
    };
    self.sidebar_row(content, cx)
  }

  pub(super) fn render_loose_row(
    &self,
    entry: &Entry,
    terminal: &Terminal,
    in_folder: bool,
    cx: &mut Context<Self>,
  ) -> AnyElement {
    let colors = Colors::active(cx);
    let address = terminal.address.clone();
    let is_live = terminal.state == TerminalState::Live;
    let content = SidebarRow {
      key: SidebarKey::Row(address.clone()),
      icon: shell_icon(shell_colors(colors)).into_any_element(),
      name: entry_label(&self.layout, &self.terminals, entry),
      dot: self.row_dot(entry),
      blocked: None,
      is_active: self.is_active_row(entry),
      is_live,
      in_folder,
      on_open: is_live.then(|| -> OnOpen {
        Box::new(move |workspace, window, cx| {
          workspace.close_graph();
          workspace.layout.show(&address);
          workspace.changed(window, cx);
        })
      }),
      add_button: None,
      graph_button: self.row_graph_button(entry, cx),
    };
    self.sidebar_row(content, cx)
  }

  /// A folder's line; a click opens or collapses it. Collapsed, it stands in for its rows: it
  /// shows their most urgent dot (none when none of them has one besides ended), and the active
  /// tab's highlight when that tab is one of them.
  fn render_folder_row(&self, folder: &SidebarFolder, cx: &mut Context<Self>) -> AnyElement {
    let colors = Colors::active(cx);
    let icon = if folder.collapsed {
      ICON_FOLDER
    } else {
      ICON_FOLDER_OPENED
    };
    // An ended row shows on its own line, which stays listed; it isn't news of the folder.
    let dots = || {
      let rows = folder.rows.iter().filter_map(|entry| self.row_dot(entry));
      rows.filter(|dot| *dot != Indicator::Finished)
    };
    let (dot, blocked) = match folder.collapsed && dots().next().is_some() {
      true => (Some(most_urgent(dots())), blocked_label(dots())),
      false => (None, None),
    };
    let holds_active_tab = folder.rows.iter().any(|entry| self.is_active_row(entry));
    let id = folder.id;
    let content = SidebarRow {
      key: SidebarKey::Folder(id),
      icon: ui::icons::icon(icon, colors.text_muted, IconSize::Small).into_any_element(),
      name: folder.name.clone(),
      dot,
      blocked,
      is_active: folder.collapsed && holds_active_tab,
      is_live: true,
      in_folder: false,
      on_open: Some(Box::new(move |workspace, window, cx| {
        workspace.layout.toggle_folder(id);
        workspace.changed(window, cx);
      })),
      add_button: Some(
        icon_button_with_style(
          SharedString::from(format!("new-shell-{id}")),
          IconButtonStyle::Sidebar { selected: false },
          colors,
        )
        .opacity(0.0)
        .group_hover("row", |button| button.opacity(1.0))
        .tooltip(tooltip("New terminal in folder"))
        .child(small_icon(ICON_ADD, colors.text_muted, IconSize::Small))
        .on_click(cx.listener(move |workspace, _, window, cx| {
          cx.stop_propagation();
          workspace.new_tab_in_folder(id, window, cx);
        }))
        .into_any_element(),
      ),
      graph_button: self
        .config
        .graph_view
        .then(|| self.folder_graph_button(folder, cx))
        .flatten(),
    };
    self.sidebar_row(content, cx)
  }

  pub(super) fn sidebar_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let colors = self.colors(cx);
    icon_button("toggle-sidebar", colors)
      .child(icon(ICON_SIDEBAR, colors.text_muted, IconSize::Small))
      .tooltip(tooltip(action_label(Action::ToggleSidebar)))
      .on_click(cx.listener(|workspace, _, _, cx| {
        workspace.toggle_sidebar();
        cx.notify();
      }))
  }

  /// Starts a shell. It belongs to the sidebar and goes with it.
  fn new_shell_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let colors = self.colors(cx);
    icon_button("new-shell", colors)
      .child(icon(ICON_ADD, colors.text_muted, IconSize::Small))
      .tooltip(tooltip(action_label(Action::NewTab)))
      .on_click(cx.listener(|workspace, _, window, cx| {
        workspace.run_action(Action::NewTab, window, cx);
      }))
  }

  pub(super) fn render_sidebar(
    &self,
    items: &[SidebarItem],
    cx: &mut Context<Self>,
  ) -> impl IntoElement {
    let colors = self.colors(cx);
    // Leaves room for the macOS traffic lights, which sit over this strip.
    let titlebar = div()
      .h(px(TITLEBAR_HEIGHT))
      .flex_none()
      .flex()
      .items_center()
      .justify_end()
      .pr_2()
      // Leaves the fixed sidebar toggle its room.
      .pl(px(TOGGLE_LEFT + TITLEBAR_BUTTON + TOGGLE_GAP))
      .pt(px(TITLEBAR_NUDGE))
      .on_mouse_down(MouseButton::Left, on_titlebar_mouse_down)
      .child(self.new_shell_button(cx));
    let label = |text: &'static str, cx: &mut Context<Self>| {
      group_label(text, colors)
        .px_4()
        .h(px(ROW_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .on_drag_move(
          cx.listener(|workspace, event: &DragMoveEvent<DraggedLine>, _, cx| {
            workspace.aim_nowhere(event, cx);
          }),
        )
    };
    let now = Instant::now();
    let shown = self
      .pinned_motion
      .as_ref()
      .map_or(0.0, |tween| tween.value(now));
    // It grows with the gap after it, so the lines under it move smoothly and nothing jumps when
    // it goes.
    let pinned_label = (shown > 0.0).then(|| {
      div()
        .flex_none()
        .h(px(ROW_HEIGHT * shown))
        .mb(px(-LINE_GAP * (1.0 - shown)))
        .opacity(shown)
        .overflow_hidden()
        .child(label("Pinned", cx))
    });
    let label = label("Terminals", cx);
    let templates: Vec<AnyElement> = self
      .templates
      .iter()
      .map(|template| {
        let name = template.name.clone();
        let id = SharedString::from(format!("template-{name}"));
        list_row(id, RowSize::Regular, false, colors)
          .mx_2()
          .text_color(colors.text_muted)
          .child(icon(ICON_ADD, colors.text_muted, IconSize::Small))
          .child(div().flex_1().min_w_0().truncate().child(name.clone()))
          .on_click(cx.listener(move |workspace, _, window, cx| {
            if workspace.open_tab(vec![name.clone()], None, cx) {
              workspace.close_graph();
              workspace.changed(window, cx);
            }
          }))
          .into_any_element()
      })
      .collect();
    let (mut pinned_lines, mut lines) = (Vec::new(), Vec::new());
    for item in items {
      let lines = if item.pinned() {
        &mut pinned_lines
      } else {
        &mut lines
      };
      match item {
        SidebarItem::Row { entry, .. } => {
          if let Some((line, _)) = self.render_entry(entry, false, now, cx) {
            lines.push(line);
          }
        }
        SidebarItem::Folder(folder) => {
          let key = SidebarKey::Folder(folder.id);
          let line = self.render_folder_row(folder, cx);
          let (line, _) = self.grow_in(&key, line, now);
          let motion = self.folder_motion.get(&folder.id);
          let expanded = motion.map_or(f32::from(!folder.collapsed), |tween| tween.value(now));
          if expanded <= 0.0 {
            lines.push(line);
            continue;
          }
          let moving = motion.is_some_and(|tween| !tween.done(now));
          let children: Vec<_> = if folder.rows.is_empty() {
            vec![self.grow_in(&key, self.no_sessions(folder.id, cx), now)]
          } else {
            folder
              .rows
              .iter()
              .filter_map(|entry| self.render_entry(entry, true, now, cx))
              .collect()
          };
          let contents = div()
            .flex()
            .flex_col()
            .gap(px(LINE_GAP))
            .overflow_hidden()
            .when(moving, |contents| {
              // Clip the current child heights so the end of the folder tween does not jump
              // when a child is still growing.
              let height = children.iter().map(|(_, height)| height).sum::<f32>()
                + LINE_GAP * children.len().saturating_sub(1) as f32;
              contents.h(px(height * expanded))
            })
            .children(children.into_iter().map(|(line, _)| line));
          lines.push(
            div()
              .flex_none()
              .flex()
              .flex_col()
              .gap(px(LINE_GAP * expanded))
              .child(line)
              .child(contents)
              .into_any_element(),
          );
        }
      }
    }
    let end_marker = matches!(self.shown_drop_spot(cx), Some(DropSpot::End)).then(|| {
      // Inset like a line, so this marker lines up with a top-level line's.
      div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .mx_2()
        .child(drop_marker(DropEdge::Top, false, colors))
    });
    // Below the lines: the templates, then the rest of the sidebar's height. A session dropped
    // here goes to the end of the top level, outside every folder. It grows into free space but
    // never shrinks below its templates: the scroll area measures only its own children, so a
    // template squeezed out of the tail could not be scrolled to.
    let tail = div()
      .relative()
      .flex_grow(1.0)
      .flex_shrink_0()
      .min_h(px(ROW_HEIGHT))
      .flex()
      .flex_col()
      .gap(px(LINE_GAP))
      .on_drag_move(
        cx.listener(|workspace, event: &DragMoveEvent<DraggedLine>, _, cx| {
          workspace.aim_at(DropSpot::End, event, cx);
        }),
      )
      .children(templates)
      .children(end_marker);
    div()
      .w(px(self.sidebar_drawn))
      .h_full()
      .flex_none()
      .flex()
      .flex_col()
      .text_color(colors.text)
      .text_size(px(TEXT_SM))
      .child(titlebar)
      .child(
        div()
          .id("sidebar")
          .flex_1()
          .min_h_0()
          .flex()
          .flex_col()
          .gap(px(LINE_GAP))
          .overflow_y_scroll()
          .track_scroll(&self.sidebar_scroll)
          // Every drag starts with a press here: no spot a drag let go elsewhere left behind can
          // carry over to the next one.
          .on_mouse_down(
            MouseButton::Left,
            cx.listener(|workspace, _: &MouseDownEvent, _, _| workspace.drop_spot = None),
          )
          // The heading and the space around the lines; a line opens its own menu instead.
          .on_mouse_down(
            MouseButton::Right,
            cx.listener(|workspace, event: &MouseDownEvent, window, cx| {
              workspace.open_menu(event.position, MenuTarget::Sidebar, window, cx);
            }),
          )
          // Outside the sidebar a drag aims nowhere, so letting go there moves nothing.
          .on_drag_move(
            cx.listener(|workspace, event: &DragMoveEvent<DraggedLine>, _, cx| {
              if !event.bounds.contains(&event.event.position) {
                workspace.aim(None, cx);
              }
            }),
          )
          .on_drop(cx.listener(|workspace, line: &DraggedLine, window, cx| {
            workspace.drop_line(&line.key, window, cx);
          }))
          .children(pinned_label)
          .children(pinned_lines)
          .child(label)
          .children(lines)
          .child(tail),
      )
      .child(self.settings_row(cx))
  }

  /// Opens Settings, from the foot of the sidebar. A dot says an update is waiting there.
  fn settings_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
    let colors = self.colors(cx);
    let row = list_row("sidebar-settings", RowSize::Regular, false, colors)
      .flex_none()
      .mx_2()
      // Ends where the panes do.
      .my(px(WINDOW_GAP))
      .text_color(colors.text_muted)
      .child(icon(ICON_SETTINGS, colors.text_muted, IconSize::Small))
      .child(div().flex_1().child("Settings"))
      .when(self.shows_update_dot(), |row| row.child(update_dot(colors)))
      .on_click(cx.listener(|workspace, _, _, cx| workspace.open_settings_for_dot(cx)));
    // The list scrolls under it.
    div()
      .flex_none()
      .border_t_1()
      .border_color(colors.border)
      .child(row)
  }

  /// A tab's or a loose terminal's row and its animated height; `None` for a loose terminal
  /// the core no longer has.
  fn render_entry(
    &self,
    entry: &Entry,
    in_folder: bool,
    now: Instant,
    cx: &mut Context<Self>,
  ) -> Option<(AnyElement, f32)> {
    let row = match entry {
      Entry::Tab { index, .. } => self.render_tab_row(entry, *index, in_folder, cx),
      Entry::Loose(address) => {
        let terminal = self.terminals.get(address)?.clone();
        self.render_loose_row(entry, &terminal, in_folder, cx)
      }
    };
    Some(self.grow_in(&row_key(entry)?, row, now))
  }

  /// A line new on the sidebar grows to its height and fades in.
  fn grow_in(&self, key: &SidebarKey, line: AnyElement, now: Instant) -> (AnyElement, f32) {
    let grown = self
      .row_motion
      .get(key)
      .map_or(1.0, |tween| tween.value(now));
    let height = ROW_HEIGHT * grown;
    let line = div()
      .flex_none()
      .h(px(height))
      .opacity(grown)
      .overflow_hidden()
      .child(line)
      .into_any_element();
    (line, height)
  }

  /// What an open folder with no rows shows under its name. It isn't a row, so it has no hover
  /// and no click, but a session dropped on it goes into the folder.
  fn no_sessions(&self, id: FolderId, cx: &mut Context<Self>) -> AnyElement {
    let colors = Colors::active(cx);
    row_frame(RowSize::Regular)
      .mx_2()
      .flex_none()
      .text_color(colors.text_muted)
      .on_drag_move(cx.listener(
        move |workspace, event: &DragMoveEvent<DraggedLine>, _, cx| {
          workspace.aim_at(DropSpot::Into(id), event, cx);
        },
      ))
      .child(indent())
      .child("No sessions")
      .into_any_element()
  }
}

/// How far to move a row, from its top to its bottom, to have it whole inside `view`.
fn shift_into_view(row: (Pixels, Pixels), view: (Pixels, Pixels)) -> Pixels {
  if row.0 < view.0 {
    view.0 - row.0
  } else if row.1 > view.1 {
    view.1 - row.1
  } else {
    px(0.0)
  }
}

/// A sidebar row is known by its first terminal.
fn row_key(entry: &Entry) -> Option<SidebarKey> {
  let first = entry.terminals().first()?.to_string();
  Some(SidebarKey::Row(first))
}

/// The room of one of a line's buttons, so what is beside it doesn't move when the button is not
/// there.
fn action_slot() -> gpui::Div {
  div().w(px(SIDEBAR_ACTION_SIZE)).flex_none()
}

/// The dot of a row whose terminals show `indicator`. A quiet row shows none unless an agent runs
/// in it: the idle dot says an agent is there, which a plain shell is not.
fn shown_dot(indicator: Indicator, runs_agent: impl FnOnce() -> bool) -> Option<Indicator> {
  (indicator != Indicator::Quiet || runs_agent()).then_some(indicator)
}

/// The line under the pointer once it enters or leaves `key`, if `current` was. Leaving a line
/// that isn't the hovered one changes nothing, as the next line's enter can come before it.
fn hovered_after(
  current: Option<&SidebarKey>,
  key: &SidebarKey,
  hovered: bool,
) -> Option<SidebarKey> {
  if hovered {
    Some(key.clone())
  } else if current == Some(key) {
    None
  } else {
    current.cloned()
  }
}

/// An empty icon's room before a nested line's content. With the line's gap after it, the
/// content starts right under its folder's name.
pub(super) fn indent() -> gpui::Div {
  div().size(px(ICON_BOX)).flex_none()
}

/// The colors of a shell's icon in the sidebar.
fn shell_colors(colors: Colors) -> ShellColors {
  ShellColors {
    background: colors.surface_hover_strong,
    text: colors.text_muted,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_a_row_with_an_agent_shows_the_idle_dot() {
    assert_eq!(shown_dot(Indicator::Quiet, || false), None);
    assert_eq!(shown_dot(Indicator::Quiet, || true), Some(Indicator::Quiet));
    assert_eq!(
      shown_dot(Indicator::Working, || false),
      Some(Indicator::Working)
    );
    assert_eq!(
      shown_dot(Indicator::Finished, || false),
      Some(Indicator::Finished)
    );
  }

  #[test]
  fn a_row_out_of_view_moves_just_enough_to_be_seen() {
    let shift = |top, bottom| shift_into_view((px(top), px(bottom)), (px(100.0), px(300.0)));
    assert_eq!(shift(120.0, 150.0), px(0.0));
    assert_eq!(shift(40.0, 70.0), px(60.0));
    assert_eq!(shift(290.0, 320.0), px(-20.0));
  }

  #[test]
  fn the_hovered_line_survives_the_last_line_leaving_after_it_was_entered() {
    let (a, b) = (SidebarKey::Row("a".into()), SidebarKey::Row("b".into()));
    let entered_b = hovered_after(Some(&a), &b, true);
    assert_eq!(entered_b, Some(b.clone()));
    assert_eq!(
      hovered_after(entered_b.as_ref(), &a, false),
      Some(b.clone())
    );
    assert_eq!(hovered_after(Some(&b), &b, false), None);
  }
}
