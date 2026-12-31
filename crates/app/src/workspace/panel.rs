//! The panel on the window's right: the files of where the active terminal is, or what git sees
//! changed there. One at a time, picked by the tabs along its top. It is looked up when something may have
//! changed, not on a timer: see `refresh_panel`. What the active terminal prints is one of the
//! signs, thinned out by `note_output`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::git;
use crate::tree;
use ui::badge::badge;
use ui::button::{IconButtonStyle, icon_button_with_style};
use ui::icons::panel_icon;
use ui::states::{INNER_RING, control_ring};
use ui::tokens::RADIUS_MD;

use super::more_menu::terminal_dir;
use super::*;

pub(super) const PANEL_WIDTH: f32 = SIDEBAR_WIDTH;

/// How long the active terminal stays quiet before the panel looks again.
const OUTPUT_QUIET: Duration = Duration::from_millis(300);
/// The longest the panel waits, and the least between two looks, while output keeps coming.
const OUTPUT_INTERVAL: Duration = Duration::from_secs(1);

/// Where the look that follows the active terminal's output stands.
#[derive(Default)]
pub(super) struct OutputLook {
  /// When the output that the scheduled look is for began.
  since: Option<Instant>,
  /// When the last look it scheduled ran.
  last: Option<Instant>,
  /// The scheduled look; replaced, and so cancelled, by newer output.
  task: Option<Task<()>>,
}

/// Which panel is open on the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Panel {
  Files,
  Changes,
}

impl Panel {
  /// Where its tab is, left to right: switching slides toward the new one's side.
  pub(super) fn order(self) -> usize {
    match self {
      Panel::Files => 0,
      Panel::Changes => 1,
    }
  }
}

/// One of the panel's views.
pub(super) struct PanelView {
  /// How many things it lists, for its tab.
  pub(super) count: Option<usize>,
  /// What it is about, at the right of the tabs.
  pub(super) about: Option<AnyElement>,
  pub(super) body: AnyElement,
}

/// One view of the panel sliding out and another in.
pub(super) struct PanelSwitch {
  from: Panel,
  to: Panel,
  pub(super) tween: Tween,
}

impl Workspace {
  /// Opens `panel`, or closes the panel if it is the one open. Another panel slides in its place.
  pub(super) fn toggle_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
    let closing = self.panel == Some(panel);
    let was_open = self.panel.is_some();
    self.panel = (!closing).then_some(panel);
    self.panel_switch = (was_open && !closing).then(|| PanelSwitch {
      from: self.shown_panel,
      to: panel,
      tween: Tween::new(0.0, 1.0, Instant::now(), motion::duration()),
    });
    if !closing {
      self.shown_panel = panel;
    }
    if closing || !was_open {
      let target = if closing { 0.0 } else { 1.0 };
      self.panel_motion = self
        .panel_motion
        .retarget(target, Instant::now(), motion::duration());
    }
    // The keyboard may already be on the list, which now shows another view.
    self.panel_keys.show();
    self.refresh_panel(cx);
    cx.notify();
  }

  /// Looks at the active terminal's folder for the open panel, off the UI thread: its git status
  /// or its file listing. A newer look replaces one still under way, and with no panel open
  /// nothing runs or is scheduled.
  ///
  /// There is no polling. It runs when a panel is opened or switched, when another terminal becomes
  /// the active one, when the window becomes active, and when the active terminal's foreground
  /// program, status or end is reported by the core, and after the active terminal prints
  /// something (see `note_output`). So a program that changes files without printing, while the
  /// window stays active and the terminal's status stays the same, is not noticed until one of
  /// those happens. Neither is output or changes from a terminal other than the active one, such
  /// as an agent in another split working in the same repository.
  pub(super) fn refresh_panel(&mut self, cx: &mut Context<Self>) {
    let Some(panel) = self.panel else {
      self._refresh = None;
      self.output_look = OutputLook::default();
      return;
    };
    let client = Arc::clone(&self.client);
    let focused = self.layout.focused().map(str::to_string);
    let expanded = self.files.expanded.clone();
    let last = self
      .git
      .as_ref()
      .map(|view| (view.dir.clone(), view.repo().cloned()));
    self._refresh = Some(cx.spawn(async move |this, cx| {
      let seen = cx
        .background_executor()
        .spawn({
          let expanded = expanded.clone();
          async move {
            let dir = focused.and_then(|address| terminal_dir(&client, &address));
            look(panel, dir, &expanded, last)
          }
        })
        .await;
      let _ = this.update(cx, |workspace, cx| {
        workspace.apply_look(seen, &expanded, cx)
      });
    }));
  }

  /// The terminal at `address` printed something. Commands like `touch` and `rm` change files
  /// without the core reporting anything, but they print, at least the next prompt. If it is the
  /// active terminal and a panel is open, one look is scheduled for when the output has been quiet
  /// for a moment. Output that never stops is looked at after about a second, and no two looks
  /// from here come closer than that. A newer output moves the scheduled look, never adds one.
  pub(super) fn note_output(&mut self, address: &str, cx: &mut Context<Self>) {
    if self.panel.is_none() || self.layout.focused() != Some(address) {
      return;
    }
    let now = Instant::now();
    let since = *self.output_look.since.get_or_insert(now);
    let mut at = (now + OUTPUT_QUIET).min(since + OUTPUT_INTERVAL);
    if let Some(last) = self.output_look.last {
      at = at.max(last + OUTPUT_INTERVAL);
    }
    self.output_look.task = Some(cx.spawn(async move |this, cx| {
      cx.background_executor()
        .timer(at.saturating_duration_since(Instant::now()))
        .await;
      let _ = this.update(cx, |workspace, cx| {
        workspace.output_look.since = None;
        workspace.output_look.last = Some(Instant::now());
        workspace.refresh_panel(cx);
      });
    }));
  }

  /// Looks again when another terminal has become the active one.
  pub(super) fn note_focus(&mut self, cx: &mut Context<Self>) {
    let focused = self.layout.focused().map(str::to_string);
    if focused != self.panel_focus {
      self.panel_focus = focused;
      self.refresh_panel(cx);
    }
  }

  /// Shows what a look found, telling the window only when it differs from what is shown.
  fn apply_look(&mut self, seen: Seen, asked: &HashSet<PathBuf>, cx: &mut Context<Self>) {
    let no_folder = matches!(seen, Seen::NoFolder);
    match seen {
      Seen::Git(view) => {
        let view = Some(view);
        if self.git != view {
          self.replace_git(view);
          // A change shown in place of the panes may have moved, such as from unstaged to staged.
          self.refresh_documents(cx);
          cx.notify();
        }
      }
      Seen::Files(dir, mut listings) => {
        // A folder opened while this was listing was listed by its click, and the listing above
        // did not know of it: keep that one, or it shows empty until the next look.
        for (opened, entries) in &self.files.listings {
          if self.files.expanded.contains(opened) && !asked.contains(opened) {
            listings
              .entry(opened.clone())
              .or_insert_with(|| entries.clone());
          }
        }
        let view = TreeState::new(
          Some(PathBuf::from(dir)),
          self.files.expanded.clone(),
          listings,
        );
        if self.files != view {
          self.replace_files(view);
          cx.notify();
        }
      }
      Seen::NoFolder => {
        if !self.no_folder || self.git.is_some() || self.files.root.is_some() {
          self.replace_git(None);
          self.replace_files(TreeState::default());
          cx.notify();
        }
      }
    }
    self.no_folder = no_folder;
  }

  /// Looks for the code editors again, off the UI thread: one may have been installed or removed
  /// while the person was in another app.
  pub(super) fn refresh_editors(&mut self, cx: &mut Context<Self>) {
    self._editors_look = Some(cx.spawn(async move |this, cx| {
      let found = cx
        .background_executor()
        .spawn(async { editors::installed() })
        .await;
      let _ = this.update(cx, |workspace, cx| {
        if workspace.editors != found {
          workspace.editors = found;
          cx.notify();
        }
      });
    }));
  }

  /// The editor folders and files open in: the one picked in Settings or, without it on this
  /// machine, the first one found.
  pub(super) fn editor(&self) -> Option<&Editor> {
    editors::pick(&self.editors, self.config.editor.as_deref())
  }

  pub(super) fn open_in_editor(&self, path: &std::path::Path) {
    if let Some(editor) = self.editor() {
      editor.open(path);
    }
  }

  /// The button that shows or hides the panel, as the sidebar's own does. The caller adds the click.
  pub(super) fn panel_toggle(
    &self,
    id: impl Into<gpui::ElementId>,
    interactive: bool,
    cx: &App,
  ) -> gpui::Stateful<gpui::Div> {
    let colors = self.colors(cx);
    let (color, hint) = if self.panel.is_some() {
      (colors.text, "Hide panel")
    } else {
      (colors.text_muted, "Show panel")
    };
    icon_button_with_style(id, IconButtonStyle::Titlebar { interactive }, colors)
      .child(panel_icon(color))
      .when(interactive, |button| button.tooltip(tooltip(hint)))
  }

  /// Whether the open view waits for the first look at the active terminal's folder.
  fn panel_loading(&self) -> bool {
    let seen = match self.shown_panel {
      Panel::Files => self.files.root.is_some(),
      Panel::Changes => self.git.is_some(),
    };
    !seen && !self.no_folder && self.layout.focused().is_some()
  }

  fn render_view(&self, panel: Panel, cx: &mut Context<Self>) -> PanelView {
    match panel {
      Panel::Changes => self.render_changes(cx),
      Panel::Files => self.render_files(cx),
    }
  }

  fn panel_tab(
    &self,
    panel: Panel,
    count: Option<usize>,
    window: &Window,
    cx: &mut Context<Self>,
  ) -> impl IntoElement + use<> {
    let colors = self.colors(cx);
    let (id, label) = match panel {
      Panel::Files => ("panel-files", "Files"),
      Panel::Changes => ("panel-changes", "Changes"),
    };
    let handle = self.panel_keys.tab(panel);
    ghost_button(id, self.shown_panel == panel, colors)
      .px_2()
      .child(label)
      .children(count.map(|count| badge(count.to_string(), BadgeTone::Neutral, colors)))
      .children(control_ring(
        handle.is_focused(window),
        RADIUS_MD,
        INNER_RING,
        colors,
      ))
      .track_focus(handle)
      // Only Tab brings the keyboard here: a click leaves it where it was.
      .on_any_mouse_down(|_, window, _| window.prevent_default())
      .on_click(cx.listener(move |workspace, _, _, cx| {
        if workspace.panel != Some(panel) {
          workspace.toggle_panel(panel, cx);
        }
      }))
  }

  pub(super) fn render_panel(
    &self,
    now: Instant,
    window: &Window,
    cx: &mut Context<Self>,
  ) -> AnyElement {
    let colors = self.colors(cx);
    let shown = self.render_view(self.shown_panel, cx);
    let count = |panel| shown.count.filter(|_| panel == self.shown_panel);
    let tabs =
      [Panel::Files, Panel::Changes].map(|panel| self.panel_tab(panel, count(panel), window, cx));
    // In line with the header of the pane beside it.
    let tabs = div()
      .h(px(PANE_HEADER_HEIGHT))
      .flex()
      .items_center()
      .justify_between()
      .gap_2()
      // With a tab's own padding, its label starts where the rows' content does.
      .pl_1()
      .pr(px(ROW_INSET))
      .child(div().flex().flex_none().gap_1().children(tabs))
      .children(shown.about);
    let header = div()
      .flex_none()
      // The names of the tabs are as far from the line as the name in the first row.
      .pb_0p5()
      // The list scrolls under it.
      .border_b_1()
      .border_color(colors.border)
      .child(tabs);
    let body = match &self.panel_switch {
      // Both views side by side, moving together: the old one leaves toward the side the new
      // one's tab is on, and the new one comes from there.
      Some(switch) if !switch.tween.done(now) => {
        let t = switch.tween.value(now);
        let toward = if switch.to.order() > switch.from.order() {
          1.0
        } else {
          -1.0
        };
        let at = |x: f32, view: AnyElement| {
          div()
            .absolute()
            .top_0()
            .left(px(x))
            .size_full()
            .flex()
            .flex_col()
            .child(view)
        };
        let leaving = self.render_view(switch.from, cx);
        div()
          .relative()
          .size_full()
          .overflow_hidden()
          .child(at(-toward * t * self.panel_drawn, leaving.body))
          .child(at(toward * (1.0 - t) * self.panel_drawn, shown.body))
          .into_any_element()
      }
      _ => shown.body,
    };
    // With no row to mark, the ring goes around the message that says why.
    let list = self.panel_keys.list();
    let no_rows = list.is_focused(window)
      && self.panel_keys.marked(self.shown_panel, window).is_none()
      && !self.panel_loading();
    div()
      .on_key_down(cx.listener(Self::on_panel_key))
      .size_full()
      .flex()
      .flex_col()
      .pt(px(PANE_EDGE))
      // The window's padding on the edges it touches, as the panes have.
      .pb(px(WINDOW_GAP))
      .pr(px(WINDOW_GAP))
      .text_size(px(TEXT_SM))
      .child(header)
      .child(
        div()
          .relative()
          .flex_1()
          .min_h_0()
          .flex()
          .flex_col()
          .track_focus(list)
          // As on the tabs, a click leaves the keyboard where it was.
          .on_any_mouse_down(|_, window, _| window.prevent_default())
          .child(body)
          .children(control_ring(no_rows, RADIUS_MD, INNER_RING, colors)),
      )
      .into_any_element()
  }
}

/// What a look at the active terminal's folder found.
enum Seen {
  Git(GitView),
  /// The folder and its listings.
  Files(String, HashMap<PathBuf, Vec<tree::Entry>>),
  /// The active terminal's folder is not known, or there is no terminal.
  NoFolder,
}

/// Reads what `panel` shows for `dir`: blocking work, for the background executor. `last` is the
/// folder and repository of the git view shown, whose repository is reused while the folder is
/// the same.
fn look(
  panel: Panel,
  dir: Option<String>,
  expanded: &HashSet<PathBuf>,
  last: Option<(String, Option<git::Repo>)>,
) -> Seen {
  let Some(dir) = dir else {
    return Seen::NoFolder;
  };
  match panel {
    Panel::Changes => {
      let repo = last.and_then(|(last_dir, repo)| (last_dir == dir).then_some(repo)?);
      let result = git::status(std::path::Path::new(&dir), repo);
      Seen::Git(GitView::new(dir, result))
    }
    Panel::Files => {
      let listings = list_open(&dir, expanded);
      Seen::Files(dir, listings)
    }
  }
}

/// The folders the panel shows: the root and each one opened under it, and the rows they make.
#[derive(Debug, Default, PartialEq)]
pub(super) struct TreeState {
  pub(super) root: Option<PathBuf>,
  pub(super) expanded: HashSet<PathBuf>,
  pub(super) listings: HashMap<PathBuf, Vec<tree::Entry>>,
  /// Kept rather than rebuilt per frame: a big opened folder is thousands of rows.
  pub(super) rows: Vec<tree::Row>,
}

impl TreeState {
  pub(super) fn new(
    root: Option<PathBuf>,
    expanded: HashSet<PathBuf>,
    listings: HashMap<PathBuf, Vec<tree::Entry>>,
  ) -> Self {
    let mut state = Self {
      root,
      expanded,
      listings,
      rows: Vec::new(),
    };
    state.rebuild();
    state
  }

  /// Call after changing `expanded` or `listings`.
  pub(super) fn rebuild(&mut self) {
    self.rows = match &self.root {
      Some(root) => tree::flatten(root, &self.listings, &self.expanded),
      None => Vec::new(),
    };
  }
}

/// The root's folders and those opened under an opened folder: what the rows can show. A folder
/// opened inside one that was closed since is not read.
fn list_open(root: &str, expanded: &HashSet<PathBuf>) -> HashMap<PathBuf, Vec<tree::Entry>> {
  let mut listings = HashMap::new();
  let mut pending = vec![PathBuf::from(root)];
  while let Some(dir) = pending.pop() {
    let entries = tree::list(&dir);
    pending.extend(
      entries
        .iter()
        .filter(|entry| entry.is_dir)
        .map(|entry| dir.join(&entry.name))
        .filter(|path| expanded.contains(path)),
    );
    listings.insert(dir, entries);
  }
  listings
}

/// What a panel says when it has nothing to list.
pub(super) fn panel_note(text: &'static str, colors: Colors) -> AnyElement {
  note(text, colors)
    .px(px(ROW_INSET))
    .py_2()
    .into_any_element()
}
