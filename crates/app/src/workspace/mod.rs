//! The window's root: a sidebar of tabs and loose terminals, and the active tab's panes. The
//! layout is kept in the core (`doc.set`), so it survives closing the app.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use app_state::graph::Scope;
use app_state::layout::{Axis, Branch, FolderId, Layout, Node, split_size};
use app_state::notices::Notices;
use app_state::sidebar::{
  Direction, DropSpot, Hover, SidebarFolder, SidebarItem, SidebarKey, Subagents, active_owner,
  drop_spot, dropped, find_row, folder_of, moved_folder, moved_row, moved_to_folder,
  moved_to_new_folder, removed_from_folder, sidebar_items, with_new_folder,
};
use app_state::{
  Entry, Indicator, Terminals, blocked_label, clean_exits, display_name, entry_label,
  has_blocked_subagent, has_subagents, indicator, most_urgent, panes_to_close, row_indicator,
};
use config::{Action, Config, KeyPress, LoadedTheme, ThemeChoice};
use gpui::{
  AnyElement, App, Bounds, Context, DragMoveEvent, ElementId, Entity, FocusHandle, Hsla,
  KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels,
  Point, RenderImage, ScrollEvent, ScrollHandle, SharedString, Subscription, Task, Window,
  anchored, canvas, deferred, div, point, prelude::*, px, relative,
};
use hc_client::{Client, Notice};
use hc_proto::types::{
  Change, RemoveResult, RunParams, Size, SubscribeResult, TemplateInfo, Terminal, TerminalParams,
  TerminalState,
};
use ui::badge::{BadgeTone, badge, dot};
use ui::button::{ghost_button, icon_button};
use ui::card::{banner, lifted_pane, pane_frame, pane_header, window_frame};
use ui::colors::{Colors, chrome_opacity, dim_overlay, glass, layer_opacity};
use ui::icons::{
  ICON_ADD, ICON_CLOSE, ICON_ELLIPSIS, ICON_EXPAND, ICON_FOLDER, ICON_FOLDER_OPENED, ICON_RESTORE,
  ICON_SETTINGS, ICON_SIDEBAR, ICON_SOURCE_CONTROL, ICON_TERMINAL, IconSize, ShellColors,
  StackColors, icon, shell_icon, small_icon, split_icon, stack_icon,
};
use ui::kbd::Kbd;
use ui::menu::{
  MenuColors, PopupSide, menu_item, menu_item_icon, menu_panel, menu_separator, popup,
};
use ui::motion::{self, Tween};
use ui::resize_line::resize_line;
use ui::row::{RowSize, dragged_row, list_row, row_frame};
use ui::text::{caption, empty_state, group_label, note};
use ui::text_field::{FieldEvent, TextField, TextFieldColors};
use ui::tokens::{
  DIVIDER_WIDTH, DROP_MARKER_HEIGHT, GLASS_ALPHA, HEADER_PADDING, ICON_BOX, LINE_GAP,
  MENU_MAX_WIDTH, MENU_MIN_WIDTH, MENU_WINDOW_MARGIN, PANE_BORDER_WIDTH, PANE_CHROME_HEIGHT,
  PANE_CHROME_WIDTH, PANE_EDGE, PANE_HEADER_HEIGHT, PANE_INNER_RADIUS, PANE_PADDING_BOTTOM,
  PANE_PADDING_LEFT, RADIUS_LG, ROW_HEIGHT, ROW_INSET, TEXT_SM, TEXT_XS, TITLEBAR_BUTTON,
  TITLEBAR_HEIGHT, TITLEBAR_NUDGE, TOGGLE_GAP, TOGGLE_LEFT, TOGGLE_TOP, WINDOW_GAP,
};
use ui::tooltip::tooltip;

mod actions;
mod appearance;
mod appearance_view;
mod appearance_write;
mod changes;
mod closing;
mod config_watch;
mod document;
mod drag;
mod explained;
mod file_drop;
mod file_watch;
mod files;
mod font_view;
mod general_view;
mod graph;
mod keys_view;
mod models;
mod more_menu;
mod notices;
mod notifications_view;
mod overlay_focus;
mod panel;
mod panel_keys;
mod panes;
mod reload;
mod render;
mod resize;
mod session;
mod settings;
mod sidebar;
mod sidebar_menu;
mod update_watch;
mod updates;
mod visr_install;
mod visr_update;

use appearance_write::Pending;
use changes::GitView;
use config_watch::ConfigWatch;
use document::DocumentView;
use drag::{DraggedLine, DropEdge, drag_preview, drop_marker, drop_outline};
use graph::{GraphEffect, graph_effect};
use more_menu::MoreMenu;
use notices::NoticeCardState;
use panel::{OutputLook, PANEL_WIDTH, Panel, PanelSwitch, TreeState};
use panel_keys::PanelKeys;
use reload::ConfigFile;
use resize::{Edge, EdgeDrag};
pub(crate) use settings::open_settings;
use sidebar::sidebar_keys;
use update_watch::Looked;
use visr_install::VisrInstall;

use crate::SIDEBAR_WIDTH;
use crate::connection::{Connection, LAYOUT_DOC, missed_snapshot, subscribe};
use crate::editors::{self, Editor};
use crate::input;
use crate::notice;
use crate::opening::Opening;
use crate::system_appearance;
use crate::terminal_view::{
  FilesDropped, Output, PaneFocused, Selected, TerminalColors, TerminalView, hsla,
};
use crate::wallpaper;

const RECONNECT_INTERVAL: Duration = Duration::from_secs(1);
/// How long the message about dropped files that weren't typed stays.
const DROP_NOTICE_TIME: Duration = Duration::from_secs(8);

/// What a sidebar menu was opened on.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MenuTarget {
  /// A session row or a folder row.
  Line(SidebarKey),
  /// The sidebar outside any row.
  Sidebar,
}

/// A context menu of the sidebar, open at `position`. A line is known by its key, since rows
/// move and tabs renumber while the menu is open.
struct SidebarMenu {
  position: Point<Pixels>,
  target: MenuTarget,
  /// How far open it is; heading for 0, it is closing.
  shown: Tween,
  scroll: ScrollHandle,
  /// One for each line of the menu, to know which one has the keyboard and scroll to it.
  lines: RefCell<Vec<FocusHandle>>,
}

/// Sends a menu's `shown` toward closed. A menu already closing keeps its pace.
fn close(shown: &mut Tween) {
  if shown.target() > 0.0 {
    *shown = shown.retarget(0.0, Instant::now(), motion::duration());
  }
}

/// Whether a menu has finished closing, so it can go.
fn is_closed(shown: &Tween, now: Instant) -> bool {
  shown.target() == 0.0 && shown.done(now)
}

/// A sidebar row or folder being renamed in place.
struct Renaming {
  key: SidebarKey,
  field: Entity<TextField>,
  _events: Subscription,
}

/// A pane zoomed over its tab, or on its way back.
struct Zoom {
  address: String,
  /// 0 in its place, 1 over the whole tab.
  tween: Tween,
  /// Set when restoring: drops the zoom once it is back in place.
  _done: Option<Task<()>>,
}

/// A pane that is animating out before it is removed from the layout.
struct ClosingPane {
  /// The split the pane is a side of.
  path: Vec<Branch>,
  address: String,
  /// Its title as it was: the terminal may leave the core before the pane is gone.
  title: String,
  tween: Tween,
  _done: Task<()>,
}

/// The view of one terminal in the layout.
struct Pane {
  view: Entity<TerminalView>,
  _dropped: Subscription,
  _focused: Subscription,
  _output: Subscription,
  _selected: Subscription,
}

/// The window's content: sidebar, tabs and panes, and side panel.
pub(crate) struct Workspace {
  client: Arc<Client>,
  terminals: Terminals,
  templates: Vec<TemplateInfo>,
  layout: Layout,
  layout_version: u64,
  /// Views for every pane in every tab, kept while hidden so a tab comes back as it was.
  panes: HashMap<String, Pane>,
  /// Where each split was laid out, written during layout and read while dragging a divider.
  split_bounds: Rc<RefCell<HashMap<Vec<Branch>, Bounds<Pixels>>>>,
  dragging: Option<(Vec<Branch>, Axis)>,
  config: Config,
  /// Pixels the shortcuts added to the terminals' font size, until Visr quits.
  font_zoom: f32,
  /// The config file is invalid; the last good config stays in use.
  config_error: Option<String>,
  /// What the applied config and theme left out, in full sentences.
  theme_notice: Option<SharedString>,
  /// The configured wallpaper, decoded and ready to draw; `None` while loading or when it failed.
  wallpaper: Option<Arc<RenderImage>>,
  /// The image path `wallpaper` was last loaded for, so an unrelated config change doesn't decode
  /// it again.
  wallpaper_source: Option<PathBuf>,
  /// Why the wallpaper couldn't be loaded, as a full sentence.
  wallpaper_error: Option<SharedString>,
  /// The wallpaper being decoded; a newer one replaces it.
  _wallpaper_load: Option<Task<()>>,
  /// The theme in use, with the person's unsaved edits. `None` until one is applied or the
  /// settings window reads it from disk.
  theme: Option<theme::Theme>,
  /// Refreshed on theme reload, including the Custom that is not on screen.
  custom_colors: HashMap<theme::Appearance, (String, theme::Theme)>,
  /// What the Appearance settings changed in memory and have yet to write.
  appearance_pending: Pending,
  /// Why the Appearance settings couldn't save, as a full sentence; cleared by the next save that
  /// works.
  appearance_notice: Option<SharedString>,
  /// Which files of the last drop weren't typed, as full sentences.
  drop_notice: Option<SharedString>,
  /// Takes `drop_notice` away after a while; a newer drop replaces it.
  _drop_notice_timer: Option<Task<()>>,
  /// Waits for the changes to stop, then writes them.
  _appearance_debounce: Option<Task<()>>,
  /// The write under way. It is never replaced while it runs, or a change would be lost.
  _appearance_write: Option<Task<()>>,
  appearance_saving: Pending,
  /// The file picker and the copy of the image it returned.
  _appearance_choose: Option<Task<()>>,
  /// The picker of the folder new terminals start in.
  _new_terminal_folder_choose: Option<Task<()>>,
  /// The window background and blur last put on the window, so a slider drag that changes neither
  /// makes no native call.
  applied_look: Option<(gpui::WindowBackgroundAppearance, bool)>,
  /// The connection to the core dropped and a new one is being tried.
  reconnecting: bool,
  /// The latest herdr-core release, once a look found one that runs here.
  latest_core: Option<crate::setup::manifest::Plan>,
  /// The latest version of Visr, once a look found it.
  latest_visr: Option<String>,
  /// When the last look for each that worked was.
  core_looked: Option<Looked>,
  visr_looked: Option<Looked>,
  visr_install: VisrInstall,
  /// The looks for updates, at startup and once a day.
  _update_watch: Option<Task<()>>,
  menu: Option<SidebarMenu>,
  more_menu: Option<MoreMenu>,
  /// Where the More button of each pane's header was last drawn, for its menu to open from. Empty
  /// while the graph covers the panes.
  more_bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
  /// Where the Zoom button of each split pane's header was last laid out, even if it didn't fit.
  zoom_bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
  /// Where the active tab's row was last drawn, for its menu to open there. Empty while the row is
  /// out of sight.
  active_row_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
  /// The active tab's menu was asked for, and opens once its row is drawn.
  tab_menu_wanted: bool,
  /// The panel on the right: which is open, the one drawn (it stays while the panel slides
  /// shut), and how open it is drawn, 0 to 1.
  panel: Option<Panel>,
  shown_panel: Panel,
  /// Whether the last look for the panel found no folder to show.
  no_folder: bool,
  /// The keyboard in the panel.
  panel_keys: PanelKeys,
  panel_motion: Tween,
  /// How wide the sidebar and the panel are, as dragged; the defaults to begin with.
  sidebar_width: f32,
  panel_width: f32,
  /// What is drawn: the widths asked for, fitted to the window.
  sidebar_drawn: f32,
  panel_drawn: f32,
  edge_drag: Option<EdgeDrag>,
  /// Views of the panel trading places, when a tab picks the other one.
  panel_switch: Option<PanelSwitch>,
  git: Option<GitView>,
  files: TreeState,
  /// The Markdown files being read in place of the panes, one for a tab at most.
  documents: Vec<DocumentView>,
  /// The look at the active terminal's folder for the open panel, which a newer one replaces.
  _refresh: Option<Task<()>>,
  /// When the panel next looks again because the active terminal printed something.
  output_look: OutputLook,
  /// The size each terminal just started was given, for its first attach.
  started_sizes: HashMap<String, (u16, u16)>,
  /// The terminal the panel last looked for, to notice when another one becomes the active one.
  panel_focus: Option<String>,
  /// The listings under way for folders just opened; closing a folder drops its listing.
  listing_tasks: HashMap<PathBuf, Task<()>>,
  /// Code editors on this machine, best first, as of the last time the window became active.
  editors: Vec<Editor>,
  _editors_look: Option<Task<()>>,
  renaming: Option<Renaming>,
  /// The sidebar line under the pointer, which shows its close button.
  hovered_line: Option<SidebarKey>,
  /// Where the line being dragged in the sidebar would land; shown only while a drag is on.
  drop_spot: Option<DropSpot>,
  /// Whether files are being dragged over the window, from the side panel or from another app. A
  /// drag that ends doesn't say so, so `render` clears it once there is none.
  files_dragged: bool,
  /// The sidebar's scroll area, for where it shows on screen: a drag aims only at lines in sight.
  sidebar_scroll: ScrollHandle,
  sidebar_open: bool,
  /// How open the sidebar is drawn, 0 to 1, easing toward `sidebar_open`.
  sidebar: Tween,
  /// A split just made, easing from all-first to its ratio: its new terminal, its path, the ratio.
  split_motion: Option<(String, Vec<Branch>, Tween)>,
  /// A pane on its way out: its split folds toward the pane that stays, then it leaves the layout.
  closing_pane: Option<ClosingPane>,
  /// Waits for the answer before ending what still runs.
  _confirm_close: Option<Task<()>>,
  /// A pane drawn over the rest of its tab, as if alone.
  zoom: Option<Zoom>,
  /// A graph drawn in place of the panes, or on its way out.
  graph: Option<graph::GraphView>,
  /// Where the person dragged graph cards, by address, in the graph's own coordinates. Kept
  /// until Visr quits, so a graph opened again shows them where they were left.
  // ponytail: a card keeps its spot when the team around it changes; save to the core if
  // people want the arrangement to survive a restart.
  graph_moved: HashMap<String, Point<Pixels>>,
  /// How wide the person dragged graph cards, by address, kept as long as `graph_moved`.
  graph_widths: HashMap<String, f32>,
  /// Each terminal's model and the identity that produced it.
  model_looks: HashMap<String, models::ModelLook>,
  /// Changes when a graph label gains, loses or changes its model.
  model_revision: u64,
  /// Where each pane and the area they share were laid out, for a zoom to grow from.
  pane_bounds: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
  panes_area: Rc<RefCell<Option<Bounds<Pixels>>>>,
  /// The window coming in from the setup: the curtain of the window's color lifts.
  entrance: Tween,
  /// The sidebar's lines seen so far and the new ones growing in. `None` until the first frame.
  known_rows: Option<HashSet<SidebarKey>>,
  row_motion: HashMap<SidebarKey, Tween>,
  /// Each folder's expansion, kept while it closes and retargeted if it is reopened.
  folder_motion: HashMap<FolderId, Tween>,
  /// How far the "Pinned" label is shown. `None` until the first frame, which shows it as it is.
  pinned_motion: Option<Tween>,
  /// News of sessions the person has not seen yet.
  notices: Notices,
  /// How far in each notice's card is and what takes it away, by address.
  notice_cards: HashMap<String, NoticeCardState>,
  /// The focus handles of cards gone since the last frame, to notice when one had the keyboard.
  left_cards: Vec<FocusHandle>,
  /// The notification sound playing.
  _sound: Option<Task<()>>,
  /// Keeps the shortcuts working while no pane has the keyboard (no terminal is open).
  focus_handle: FocusHandle,
  /// The keyboard's place in the menu that is open.
  menu_focus: FocusHandle,
  config_file: ConfigFile,
  /// The look at the config file in flight; a newer one replaces it.
  _config_check: Option<Task<()>>,
  /// The theme file being read for a reload; a newer one replaces it.
  _theme_reload: Option<Task<()>>,
  /// Looks at the config file whenever it changes on disk.
  _config_watch: Option<ConfigWatch>,
  /// Looks at the config file whenever the window becomes active.
  _activation: Subscription,
  /// Switches between the built-in themes when the system appearance changes.
  _appearance: Subscription,
  _tasks: Vec<Task<()>>,
}

impl Workspace {
  pub(crate) fn new(
    connection: Connection,
    opening: Opening,
    config: Config,
    config_error: Option<String>,
    theme_notice: Option<SharedString>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> Self {
    let Connection {
      client,
      snapshot,
      events: stream,
      templates,
      saved_layout: saved,
      layout_version,
    } = connection;
    crate::about::set_core_version(&client.hello().version, cx);
    let client = Arc::new(client);

    let window_handle = window.window_handle();
    let events = cx.spawn(async move |this, cx| {
      let mut stream = stream;
      'connection: loop {
        let notice = stream.recv_async().await;
        // A `missed` notice in a shape we don't know is as good as a lost connection: subscribing
        // again brings a snapshot we can trust, where carrying on would let the state drift.
        let unusable = matches!(&notice, Ok(Some(Notice::Missed(params)))
          if missed_snapshot(params.clone()).is_none());
        let notice = match notice {
          Ok(Some(notice)) if !unusable => notice,
          Ok(_) | Err(hc_client::Error::Disconnected) => {
            // The core went away (a restart, an update): keep trying until a new one answers. The
            // banner is for that; a notice we can't read loses nothing, it only needs a new
            // subscription.
            let lost = this.update(cx, |workspace, cx| {
              workspace.reconnecting = !unusable;
              cx.notify();
            });
            if lost.is_err() {
              break;
            }
            let (client, snapshot, new_stream) = loop {
              cx.background_executor().timer(RECONNECT_INTERVAL).await;
              let attempt = cx.background_executor().spawn(async { subscribe() }).await;
              if let Ok(link) = attempt {
                break link;
              }
            };
            stream = new_stream;
            let client = Arc::new(client);
            let resumed = cx.update_window(window_handle, |_, window, cx| {
              this.update(cx, |workspace, cx| {
                workspace.reconnected(client, snapshot, window, cx)
              })
            });
            if resumed.is_err() {
              break;
            }
            continue 'connection;
          }
          // One notice that doesn't parse must not stop the ones after it.
          Err(_) => continue,
        };
        let applied = cx.update_window(window_handle, |_, window, cx| {
          this.update(cx, |workspace, cx| workspace.on_notice(notice, window, cx))
        });
        if applied.is_err() {
          break;
        }
      }
    });

    let activation = cx.observe_window_activation(window, |workspace, window, cx| {
      if window.is_window_active() {
        workspace.check_config(window, cx);
        workspace.refresh_panel(cx);
        workspace.refresh_documents(cx);
        workspace.refresh_editors(cx);
        workspace.settle_notices(window, cx);
      }
    });
    Self::open_from_system_notices(window_handle, cx);
    let folders = Self::open_folders(opening.folders, window, cx);

    let appearance = cx.observe_window_appearance(window, |workspace, window, cx| {
      workspace.reload_theme(window, cx);
    });

    let live: Vec<&str> = snapshot
      .terminals
      .iter()
      .filter(|terminal| terminal.state == TerminalState::Live)
      .map(|terminal| terminal.address.as_str())
      .collect();
    let mut layout = saved.unwrap_or_default();
    layout.keep_only(&live);
    if layout.active().is_none()
      && let Some(first) = live.first()
    {
      layout.new_tab(first);
    }
    if let Some(address) = &opening.terminal {
      layout.show(address);
    }

    let mut workspace = Self {
      client,
      terminals: Terminals::from_snapshot(snapshot),
      templates,
      layout,
      layout_version,
      panes: HashMap::new(),
      split_bounds: Rc::default(),
      dragging: None,
      config,
      font_zoom: 0.0,
      config_error,
      theme_notice,
      wallpaper: None,
      wallpaper_source: None,
      wallpaper_error: None,
      _wallpaper_load: None,
      theme: None,
      custom_colors: HashMap::new(),
      appearance_pending: Pending::default(),
      appearance_notice: None,
      drop_notice: None,
      _drop_notice_timer: None,
      _appearance_debounce: None,
      _appearance_write: None,
      appearance_saving: Pending::default(),
      _appearance_choose: None,
      _new_terminal_folder_choose: None,
      applied_look: None,
      reconnecting: false,
      latest_core: None,
      latest_visr: None,
      core_looked: None,
      visr_looked: None,
      visr_install: VisrInstall::default(),
      _update_watch: None,
      menu: None,
      more_menu: None,
      more_bounds: Rc::default(),
      zoom_bounds: Rc::default(),
      active_row_bounds: Rc::default(),
      tab_menu_wanted: false,
      panel: None,
      shown_panel: Panel::Files,
      no_folder: false,
      panel_keys: PanelKeys::new(cx),
      panel_motion: Tween::settled(0.0),
      sidebar_width: SIDEBAR_WIDTH,
      panel_width: PANEL_WIDTH,
      sidebar_drawn: SIDEBAR_WIDTH,
      panel_drawn: PANEL_WIDTH,
      edge_drag: None,
      panel_switch: None,
      git: None,
      files: TreeState::default(),
      documents: Vec::new(),
      _refresh: None,
      output_look: OutputLook::default(),
      started_sizes: HashMap::new(),
      panel_focus: None,
      listing_tasks: HashMap::new(),
      config_file: ConfigFile::new(),
      _config_check: None,
      _theme_reload: None,
      _config_watch: Self::watch_config(window, cx),
      _activation: activation,
      _appearance: appearance,
      editors: editors::installed(),
      _editors_look: None,
      renaming: None,
      hovered_line: None,
      drop_spot: None,
      files_dragged: false,
      sidebar_scroll: ScrollHandle::new(),
      sidebar_open: true,
      sidebar: Tween::settled(1.0),
      split_motion: None,
      closing_pane: None,
      _confirm_close: None,
      zoom: None,
      graph: None,
      graph_moved: HashMap::new(),
      graph_widths: HashMap::new(),
      model_looks: HashMap::new(),
      model_revision: 0,
      pane_bounds: Rc::default(),
      panes_area: Rc::default(),
      notices: Notices::default(),
      notice_cards: HashMap::new(),
      left_cards: Vec::new(),
      _sound: None,
      focus_handle: cx.focus_handle(),
      menu_focus: cx.focus_handle(),
      entrance: Tween::settled(1.0),
      known_rows: None,
      row_motion: HashMap::new(),
      folder_motion: HashMap::new(),
      pinned_motion: None,
      _tasks: vec![events, folders],
    };
    workspace.remove_clean_exits();
    workspace.changed(window, cx);
    workspace.check_config(window, cx);
    workspace.load_wallpaper(cx);
    workspace.apply_window_look(window);
    workspace.reload_theme(window, cx);
    workspace.watch_updates(cx);
    workspace.look_for_visr_app(cx);
    if let Some(version) = opening.failed_update {
      workspace.visr_install_failed(version, cx);
    }
    workspace.look_at_models(cx);
    workspace
  }

  /// Puts the configured `[window]` look on the window: its background and, on macOS, the blur
  /// radius of what shows through, which an opaque window has none of. Does nothing when neither
  /// changed since the last call.
  fn apply_window_look(&mut self, window: &Window) {
    let look = self.config.window;
    let background = crate::window_background(&look);
    let blur = look.see_through().is_some() && look.blur;
    let previous = self.applied_look.replace((background, blur));
    if previous.map(|(background, _)| background) != Some(background) {
      window.set_background_appearance(background);
    }
    #[cfg(target_os = "macos")]
    if previous.map(|(_, blur)| blur) != Some(blur)
      && let Some(native) = crate::stay_above::NativeWindow::of(window)
    {
      crate::stay_above::set_blur(native, blur);
    }
  }

  /// Reads the theme for the system's appearance off the UI thread: when that appearance changes,
  /// and so edits to the theme's file show without a restart. Issues are shown in the banner, which
  /// a clean load clears. The banner also carries what the applied config left out, so a theme
  /// reload doesn't hide it.
  ///
  /// Uses the theme named by the config last applied in memory, not a fresh read of `config.toml`,
  /// so a press before the window's config check finishes reloads the previous choice.
  fn reload_theme(&mut self, window: &Window, cx: &mut Context<Self>) {
    let mut config = self.config.clone();
    let previous = config.theme.clone();
    let before = self.custom_colors.clone();
    let writing: Vec<_> = self
      .appearance_pending
      .customs
      .iter()
      .chain(&self.appearance_saving.customs)
      .map(|theme| theme.appearance)
      .collect();
    let system = system_appearance(window.appearance());
    self._theme_reload = Some(cx.spawn(async move |this, cx| {
      let (choice, recovered, loaded, customs) = cx
        .background_executor()
        .spawn(async move {
          let dir = config::themes_dir();
          let recovered = config.retry_legacy_theme(&dir);
          let loaded = LoadedTheme::load(&config.theme, system, &dir);
          let customs = [theme::Appearance::Dark, theme::Appearance::Light].map(|appearance| {
            let name = config.theme.name(appearance);
            let colors = (name == appearance_write::custom_name(appearance)
              || name == appearance_write::EARLIER_CUSTOM)
              .then(|| LoadedTheme::find(name, &dir).ok())
              .flatten()
              .filter(|found| found.theme.appearance == appearance)
              .map(|found| (name.to_owned(), found.theme));
            (appearance, colors)
          });
          (config.theme, recovered, loaded, customs)
        })
        .await;
      let _ = this.update(cx, |workspace, cx| {
        if recovered && workspace.config.theme == previous {
          workspace.config.discard_legacy_theme();
          workspace.config.theme = choice.clone();
        }
        if workspace.config.theme.name(system) != choice.name(system) {
          return;
        }
        for (appearance, colors) in customs {
          let is_current = colors
            .as_ref()
            .is_some_and(|(name, _)| name == workspace.config.theme.name(appearance));
          // A reload cannot replace an edit made while it was reading the file.
          if writing.contains(&appearance)
            || workspace.custom_colors.get(&appearance) != before.get(&appearance)
            || workspace
              .appearance_pending
              .customs
              .iter()
              .chain(&workspace.appearance_saving.customs)
              .any(|theme| theme.appearance == appearance)
          {
            continue;
          }
          if let Some(colors) = colors.filter(|_| is_current) {
            workspace.custom_colors.insert(appearance, colors);
          } else {
            workspace.custom_colors.remove(&appearance);
          }
        }
        let name = workspace.config.theme.name(system);
        let theme = workspace
          .appearance_saving
          .overlay_theme(name, loaded.theme);
        let theme = workspace.appearance_pending.overlay_theme(name, theme);
        let theme = workspace
          .custom_colors
          .get(&system)
          .filter(|(cached_name, _)| cached_name == name)
          .map_or(theme, |(_, colors)| colors.clone());
        workspace.theme_notice = notice(&workspace.config.messages, &loaded.messages);
        workspace.apply_theme(&theme, cx);
      });
    }));
  }

  /// Installs `theme` for the chrome and every terminal, and repaints once.
  fn apply_theme(&mut self, theme: &theme::Theme, cx: &mut Context<Self>) {
    self.theme = Some(theme.clone());
    crate::install_theme(theme, cx);
    let palette = TerminalColors::palette(cx);
    for pane in self.panes.values() {
      pane
        .view
        .update(cx, |view, cx| view.set_palette(palette.clone(), cx));
    }
    cx.notify();
  }

  /// After any layout change: refresh the open graph, save the layout, match the panes to the
  /// active tab, focus the right one.
  fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    self.zoom_focused();
    self.refresh_graph(window, cx);
    self.sync_panes(window, cx);
    self.save();
    self.note_focus(cx);
    self.settle_notices(window, cx);
    cx.notify();
  }
}

/// The colors every context menu draws its rows and separators with.
fn menu_colors(colors: Colors) -> MenuColors {
  MenuColors {
    separator: colors.border,
    hover_background: colors.surface_raised_hover,
    pressed_background: colors.surface_active,
  }
}

/// A double click on the title bar does what the system says: zoom the window by default.
fn on_titlebar_mouse_down(event: &MouseDownEvent, window: &mut Window, _cx: &mut App) {
  if event.click_count == 2 {
    window.titlebar_double_click();
  }
}
