//! A file to read, drawn in place of the panes: a Markdown file opened from the Files tab, the
//! instructions the project gives its agents, or the change of a file from the Changes tab.

use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use gpui::{ListAlignment, ListOffset, ListState};
use ui::button::{IconButtonStyle, icon_button_with_style};
use ui::document::{self, Block, DocumentStyle, document_block};
use ui::file_icons;

use super::file_watch::FileWatch;
use super::panes::header_left;
use super::*;
use crate::git::{self, diff};
use crate::instructions::{self, InstructionFile};
use crate::markdown;

mod diff_view;

use diff_view::Sides;

/// The most that is read of a file: far more than anyone reads in one go.
const MAX_BYTES: u64 = 1024 * 1024;
/// How far past what is in sight the list measures its parts. It can only scroll over those, so
/// this is more than a page of any window.
const OVERDRAW: Pixels = px(3000.0);
/// How long after a change the file is read, so that a program still writing it is done.
const WRITE_QUIET: Duration = Duration::from_millis(100);
/// How long a file takes to be read before the view says so. Most take less, and the words would
/// only flash.
const LOADING_NOTICE: Duration = Duration::from_millis(400);
/// How far an arrow key moves the text.
const LINE_STEP: f32 = 48.0;
/// How much of what is in sight Page Down moves past: a little stays, to keep one's place.
const PAGE_STEP: f32 = 0.9;

/// What a file says.
#[derive(PartialEq)]
enum Content {
  Loading {
    /// It is taking long enough to say so.
    slow: bool,
  },
  Text {
    blocks: Vec<Block>,
    /// There is more than what was read.
    cut: bool,
  },
  Unreadable,
  Diff(diff::Diff),
}

/// What a document shows.
enum Source {
  /// A Markdown file, and the project's instructions to go between when it is one of them.
  Markdown { choices: Vec<InstructionFile> },
  /// The change of one file, as the Changes tab lists it, in `repo`.
  Diff {
    repo: git::Repo,
    change: git::Change,
  },
}

/// The document drawn in place of the panes of a tab, and its fade. It stays with its tab: going to
/// another one and back finds it open, at the same place.
pub(super) struct DocumentView {
  /// The terminal it was opened from, whose tab it covers. `None` when no terminal was open.
  owner: Option<String>,
  /// The file shown. `None` when the project has no instructions, or the changed file is gone.
  path: Option<PathBuf>,
  source: Source,
  content: Content,
  /// The parts are as tall as their text, so each has its own height.
  list: ListState,
  /// What the list of a diff shows: its rows, and the unchanged runs folded away.
  items: Vec<diff::Item>,
  /// The folds of a diff the person opened, by the number their first line had before. They stay
  /// open as it reloads, unless lines above them were added or taken out.
  unfolded: HashSet<usize>,
  /// How far each side of a diff, before and after, is scrolled sideways.
  scroll_x: [Pixels; 2],
  /// The heading to go to once the file is read.
  anchor: Option<String>,
  /// The link that has the keyboard: the part it is in, and its place among the links there.
  link: Option<(usize, usize)>,
  /// Still drawn while it fades out after closing.
  pub(super) open: bool,
  /// 0 shows the panes, 1 the document.
  pub(super) fade: Tween,
  _load: Option<Task<()>>,
  /// Says that the file is being read, when that takes long.
  _notice: Task<()>,
  /// Reads the file again each time it changes.
  _watch: Option<Task<()>>,
}

impl DocumentView {
  /// Shows what was read. The same file read again keeps its place.
  fn show(&mut self, content: Content) -> bool {
    if content == self.content {
      return false;
    }
    let top = self.list.logical_scroll_top();
    let again = matches!(
      self.content,
      Content::Text { .. } | Content::Diff(diff::Diff::Rows { .. })
    );
    self.content = content;
    self.items = match &self.content {
      Content::Diff(diff::Diff::Rows { rows, total, .. }) => {
        diff::fold(rows, *total, &self.unfolded)
      }
      _ => Vec::new(),
    };
    let count = match &self.content {
      Content::Text { blocks, cut } => blocks.len() + usize::from(*cut),
      Content::Diff(_) => self.items.len(),
      Content::Loading { .. } | Content::Unreadable => 0,
    };
    self.list.reset(count);
    if again {
      self.list.scroll_to(top);
    }
    if let Some(anchor) = self.anchor.take() {
      self.go_to_heading(&anchor);
    }
    true
  }

  fn blocks(&self) -> &[Block] {
    match &self.content {
      Content::Text { blocks, .. } => blocks,
      Content::Loading { .. } | Content::Unreadable | Content::Diff(_) => &[],
    }
  }

  /// The project's instructions, to go from one to another. Empty for any other file.
  fn choices(&self) -> &[InstructionFile] {
    match &self.source {
      Source::Markdown { choices } => choices,
      Source::Diff { .. } => &[],
    }
  }

  fn go_to_heading(&self, anchor: &str) {
    if let Some(item_ix) = markdown::heading_at(self.blocks(), anchor) {
      self.list.scroll_to(ListOffset {
        item_ix,
        offset_in_item: px(0.0),
      });
    }
  }

  /// Moves the keyboard to the next link, or the one before, and brings it in sight. The first
  /// time, to the closest one from what is in sight.
  fn step_link(&mut self, back: bool) {
    let links: Vec<(usize, usize)> = self
      .blocks()
      .iter()
      .enumerate()
      .flat_map(|(index, block)| (0..document::links(block).len()).map(move |link| (index, link)))
      .collect();
    if links.is_empty() {
      return;
    }
    let current = self
      .link
      .and_then(|link| links.iter().position(|other| *other == link));
    let top = self.list.logical_scroll_top().item_ix;
    let next = match current {
      Some(current) if back => current + links.len() - 1,
      Some(current) => current + 1,
      None => {
        let below = links.partition_point(|(index, _)| *index < top);
        if back { below + links.len() - 1 } else { below }
      }
    };
    let link = links[next % links.len()];
    self.link = Some(link);
    if self.list.bounds_for_item(link.0).is_some() {
      self.list.scroll_to_reveal_item(link.0);
    } else {
      self.list.scroll_to(ListOffset {
        item_ix: link.0,
        offset_in_item: px(0.0),
      });
    }
  }

  /// Where the link that has the keyboard goes.
  fn focused_link(&self) -> Option<SharedString> {
    let (index, link) = self.link?;
    let links = document::links(self.blocks().get(index)?);
    links.into_iter().nth(link)
  }

  /// Whether these are the project's instructions, or the word that there are none.
  fn is_instructions(&self) -> bool {
    matches!(self.source, Source::Markdown { .. })
      && (self.path.is_none() || !self.choices().is_empty())
  }
}

/// A file and, when it is a link to another one, the file it links to: a `CLAUDE.md` that links to
/// `AGENTS.md` changes where the real file is, and can later link somewhere else.
fn with_target(path: &Path) -> Vec<PathBuf> {
  let target = path.canonicalize().ok();
  let target = target.filter(|target| target != path);
  std::iter::once(path.to_path_buf()).chain(target).collect()
}

fn with_targets(paths: &[PathBuf]) -> Vec<PathBuf> {
  paths.iter().flat_map(|path| with_target(path)).collect()
}

/// Reads and parses a file: work for the background executor.
fn read(path: &Path) -> Content {
  // Anything else, such as a pipe, could keep the read waiting forever.
  if !path.is_file() {
    return Content::Unreadable;
  }
  let mut bytes = Vec::new();
  // One byte more than is shown tells whether there is more.
  let result = File::open(path).and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes));
  if result.is_err() {
    return Content::Unreadable;
  }
  let cut = bytes.len() as u64 > MAX_BYTES;
  bytes.truncate(MAX_BYTES as usize);
  let folder = path.parent().unwrap_or(path);
  Content::Text {
    blocks: markdown::parse(&String::from_utf8_lossy(&bytes), folder),
    cut,
  }
}

/// Which document covers a tab with the terminals `shown`, given the owner of each one.
fn covering<'a>(
  mut owners: impl Iterator<Item = Option<&'a str>>,
  shown: &[&str],
) -> Option<usize> {
  owners.position(|owner| owner.map_or(shown.is_empty(), |owner| shown.contains(&owner)))
}

/// Whether the terminal a document was opened from is still there. One that runs can be out of the
/// layout for a while: another one of the sidebar takes its place, until the person goes back.
fn has_owner(owner: Option<&str>, layout: &Layout, terminals: &Terminals) -> bool {
  let Some(owner) = owner else {
    return layout.active().is_none();
  };
  let terminal = terminals.get(owner);
  terminal.is_some_and(|terminal| terminal.state == TerminalState::Live)
    || layout.shown().contains(&owner)
}

/// Whether the open document stays when a shortcut does `action`: it goes to another tab, or
/// changes none of the panes under it.
pub(super) fn keeps_document(action: Action) -> bool {
  matches!(
    action,
    Action::NewTab | Action::SelectTab(_) | Action::MoveTabUp | Action::MoveTabDown
  )
}

impl Workspace {
  fn document_index(&self) -> Option<usize> {
    let shown = self
      .layout
      .active()
      .map(|tab| tab.root.leaves())
      .unwrap_or_default();
    covering(
      self.documents.iter().map(|view| view.owner.as_deref()),
      &shown,
    )
  }

  /// The document of the active tab, also while it fades out.
  pub(super) fn document(&self) -> Option<&DocumentView> {
    self.documents.get(self.document_index()?)
  }

  /// The document of the active tab, unless it is fading out.
  fn open_view(&mut self) -> Option<&mut DocumentView> {
    let index = self.document_index()?;
    self.documents.get_mut(index).filter(|view| view.open)
  }

  /// Whether the active tab has a document open, not just still fading out.
  pub(super) fn document_open(&self) -> bool {
    self.document().is_some_and(|view| view.open)
  }

  /// Drops the documents that finished closing, and those whose terminal is gone.
  pub(super) fn retire_documents(&mut self, now: Instant) {
    let (layout, terminals) = (&self.layout, &self.terminals);
    self.documents.retain(|view| {
      (view.open || !view.fade.done(now)) && has_owner(view.owner.as_deref(), layout, terminals)
    });
  }

  /// Whether the graph or a document hides the panes, and so has the keyboard.
  pub(super) fn cover_open(&self) -> bool {
    self.graph_open() || self.document_open()
  }

  /// Starts the fade out of all that hides the panes. The caller runs `changed`, which puts focus
  /// back on the pane.
  pub(super) fn close_cover(&mut self) {
    self.close_graph();
    self.close_document();
  }

  /// Opens the file of the document in sight in the code editor, if it has one.
  pub(super) fn open_document_in_editor(&self) {
    // Under the graph, the document is out of sight.
    if self.graph_open() {
      return;
    }
    let path = self.document().filter(|view| view.open);
    if let Some(path) = path.and_then(|view| view.path.as_deref()) {
      self.open_in_editor(path);
    }
  }

  pub(super) fn close_document(&mut self) {
    let Some(view) = self.open_view() else {
      return;
    };
    view.open = false;
    view._load = None;
    view._watch = None;
    view.fade = view.fade.retarget(0.0, Instant::now(), motion::duration());
  }

  /// Opens the closest instructions of the active terminal's project, or closes them.
  pub(super) fn toggle_instructions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    // Under the graph, the person can't see that they are open.
    let in_sight = !self.graph_open();
    if in_sight && self.open_view().is_some_and(|view| view.is_instructions()) {
      self.close_document();
      self.changed(window, cx);
      return;
    }
    let files = self
      .working_dir()
      .map(|dir| instructions::find(Path::new(&dir)))
      .unwrap_or_default();
    self.open_instructions(files, window, cx);
  }

  pub(super) fn open_instructions(
    &mut self,
    files: Vec<InstructionFile>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let first = files.first().map(|file| file.path.clone());
    self.show_document(first, Source::Markdown { choices: files }, window, cx);
  }

  /// Opens a Markdown file to read.
  pub(super) fn open_document(
    &mut self,
    path: PathBuf,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let source = Source::Markdown {
      choices: Vec::new(),
    };
    self.show_document(Some(path), source, window, cx);
  }

  fn show_document(
    &mut self,
    path: Option<PathBuf>,
    source: Source,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let now = Instant::now();
    let index = self.document_index();
    let shown = index.and_then(|index| self.documents.get(index));
    let owner = match shown {
      Some(view) => view.owner.clone(),
      None => self.layout.focused().map(str::to_string),
    };
    let fade = match shown {
      Some(view) if view.open => view.fade,
      Some(view) => view.fade.retarget(1.0, now, motion::duration()),
      None => Tween::new(0.0, 1.0, now, motion::duration()),
    };
    self.close_graph();
    let watched = match &source {
      Source::Markdown { .. } => path.iter().cloned().collect(),
      Source::Diff { repo, change } => {
        // Watched even while it is gone, to notice it coming back. A folder that is gone can't
        // be watched, and would keep the index from being watched too.
        let file = Path::new(&repo.root).join(&change.path);
        let file = file.parent().is_some_and(Path::is_dir).then_some(file);
        // Staging or committing a change is a change of the index.
        let index = Path::new(&repo.git_dir).join("index");
        file.into_iter().chain([index]).collect()
      }
    };
    let watch = Self::watch_document(owner.clone(), watched, cx);
    let view = DocumentView {
      owner: owner.clone(),
      path,
      source,
      content: Content::Loading { slow: false },
      list: ListState::new(0, ListAlignment::Top, OVERDRAW),
      items: Vec::new(),
      unfolded: HashSet::new(),
      scroll_x: [px(0.0); 2],
      anchor: None,
      link: None,
      open: true,
      fade,
      _load: None,
      _notice: Self::notice_loading(owner.clone(), cx),
      _watch: watch,
    };
    match index {
      Some(index) => self.documents[index] = view,
      None => self.documents.push(view),
    }
    self.refresh_document(owner.as_deref(), cx);
    window.focus(&self.focus_handle, cx);
    self.settle_notices(window, cx);
    cx.notify();
  }

  fn notice_loading(owner: Option<String>, cx: &mut Context<Self>) -> Task<()> {
    cx.spawn(async move |this, cx| {
      cx.background_executor().timer(LOADING_NOTICE).await;
      let _ = this.update(cx, |workspace, cx| {
        if let Some(view) = workspace.document_of(owner.as_deref())
          && let Content::Loading { slow } = &mut view.content
        {
          *slow = true;
          cx.notify();
        }
      });
    })
  }

  /// `None` when there is nothing to watch, or the system can't watch a folder: the files are
  /// still read again when the window becomes active.
  fn watch_document(
    owner: Option<String>,
    paths: Vec<PathBuf>,
    cx: &mut Context<Self>,
  ) -> Option<Task<()>> {
    if paths.is_empty() {
      return None;
    }
    let mut watched = with_targets(&paths);
    let mut watch = FileWatch::new(&watched)?;
    Some(cx.spawn(async move |this, cx| {
      loop {
        watch.changed().await;
        cx.background_executor().timer(WRITE_QUIET).await;
        let links = paths.clone();
        let files = cx
          .background_executor()
          .spawn(async move { with_targets(&links) })
          .await;
        // A link points to another file now. This goes before the file is read, so that no
        // change is missed in between.
        if files != watched
          && let Some(new) = FileWatch::new(&files)
        {
          (watch, watched) = (new, files);
        }
        let updated = this.update(cx, |workspace, cx| {
          workspace.refresh_document(owner.as_deref(), cx)
        });
        if updated.is_err() {
          break;
        }
      }
    }))
  }

  /// Reads the files of all the open documents again.
  pub(super) fn refresh_documents(&mut self, cx: &mut Context<Self>) {
    let owners: Vec<_> = self
      .documents
      .iter()
      .map(|view| view.owner.clone())
      .collect();
    for owner in owners {
      self.refresh_document(owner.as_deref(), cx);
    }
  }

  fn document_of(&mut self, owner: Option<&str>) -> Option<&mut DocumentView> {
    let mut documents = self.documents.iter_mut();
    documents.find(|view| view.open && view.owner.as_deref() == owner)
  }

  /// Reads the file of `owner`'s document again, off the UI thread, and shows it if it changed.
  fn refresh_document(&mut self, owner: Option<&str>, cx: &mut Context<Self>) {
    let Some(view) = self.document_of(owner) else {
      return;
    };
    // What the file says, and the file itself while it is there: a changed file can be deleted
    // or come back.
    let load: Box<dyn FnOnce() -> (Content, Option<PathBuf>) + Send> =
      match (&view.source, &view.path) {
        (Source::Markdown { .. }, None) => return,
        (Source::Markdown { .. }, Some(path)) => {
          let path = path.clone();
          Box::new(move || (read(&path), Some(path)))
        }
        (Source::Diff { repo, change }, _) => {
          let (root, change) = (PathBuf::from(&repo.root), change.clone());
          Box::new(move || {
            let file = root.join(&change.path);
            let file = file.exists().then_some(file);
            (Content::Diff(diff::read(&root, &change)), file)
          })
        }
      };
    let owner = view.owner.clone();
    view._load = Some(cx.spawn(async move |this, cx| {
      let (content, path) = cx.background_executor().spawn(async move { load() }).await;
      let _ = this.update(cx, |workspace, cx| {
        let Some(view) = workspace.document_of(owner.as_deref()) else {
          return;
        };
        let moved = view.path != path;
        view.path = path;
        if view.show(content) || moved {
          cx.notify();
        }
      });
    }));
  }

  /// Goes to the instructions `step` places after the ones shown, if there are any there.
  fn step_document(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
    let Some(view) = self.document() else {
      return;
    };
    let choices = view.choices();
    let next = choices
      .iter()
      .position(|file| Some(&file.path) == view.path.as_ref())
      .and_then(|shown| shown.checked_add_signed(step))
      .and_then(|next| choices.get(next));
    if let Some(next) = next {
      let path = next.path.clone();
      let choices = choices.to_vec();
      self.show_document(Some(path), Source::Markdown { choices }, window, cx);
    }
  }

  /// The document's own keys: Esc closes it, the arrows, Space and the page keys move the text,
  /// left and right change between the project's instructions, and Tab goes from link to link.
  /// In a diff, left and right move the text sideways and Enter opens every fold. Says whether
  /// `key` was one.
  pub(super) fn document_key(
    &mut self,
    key: &gpui::Keystroke,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> bool {
    let Some(view) = self.open_view() else {
      return false;
    };
    let page = view.list.viewport_bounds().size.height * PAGE_STEP;
    let is_diff = matches!(view.source, Source::Diff { .. });
    match key.key.as_str() {
      "escape" => {
        self.close_document();
        self.changed(window, cx);
      }
      "left" if is_diff => self.scroll_diff(Sides::Both, px(-LINE_STEP), window),
      "right" if is_diff => self.scroll_diff(Sides::Both, px(LINE_STEP), window),
      "enter" if is_diff => view.unfold_all(),
      "left" => self.step_document(-1, window, cx),
      "right" => self.step_document(1, window, cx),
      "tab" => view.step_link(key.modifiers.shift),
      "enter" => {
        if let Some(link) = view.focused_link() {
          self.follow_link(&link, window, cx);
        }
      }
      "down" => view.list.scroll_by(px(LINE_STEP)),
      "up" => view.list.scroll_by(px(-LINE_STEP)),
      "pagedown" | "space" => view.list.scroll_by(page),
      "pageup" => view.list.scroll_by(-page),
      "home" => view.list.scroll_to(ListOffset::default()),
      "end" => view.list.scroll_to_end(),
      _ => return false,
    }
    cx.notify();
    true
  }

  /// Follows a link of the open document: a page in the browser, a heading of the same file, or
  /// another file of the project. Any other kind of address does nothing, as the file can come
  /// from anyone.
  fn follow_link(&mut self, link: &str, window: &mut Window, cx: &mut Context<Self>) {
    let lower = link.to_ascii_lowercase();
    if ["https://", "http://", "mailto:"]
      .iter()
      .any(|scheme| lower.starts_with(scheme))
    {
      cx.open_url(link);
      return;
    }
    let Some(view) = self.document() else {
      return;
    };
    if let Some(anchor) = link.strip_prefix('#') {
      view.go_to_heading(anchor);
      cx.notify();
      return;
    }
    let folder = view.path.as_deref().and_then(Path::parent);
    let target = folder
      .and_then(|folder| markdown::local_path(link, folder))
      .filter(|path| path.exists());
    match target {
      Some(path) if markdown::is_markdown(&path) => {
        self.open_document(path, window, cx);
        if let Some(view) = self.open_view() {
          view.anchor = link.split_once('#').map(|(_, anchor)| anchor.to_string());
        }
      }
      Some(path) => self.open_in_editor(&path),
      None => {}
    }
  }

  /// The names in the header: the file's, or a tab for each of the project's instructions.
  fn document_title(&self, view: &DocumentView, cx: &mut Context<Self>) -> AnyElement {
    let colors = self.colors(cx);
    let name = |path: &Path| {
      let name = path.file_name().unwrap_or_default();
      SharedString::from(name.to_string_lossy().into_owned())
    };
    if let Source::Diff { change, .. } = &view.source {
      return self.diff_title(change, cx);
    }
    let choices = view.choices();
    if choices.len() > 1 {
      let tabs = choices.iter().enumerate().map(|(index, file)| {
        let path = file.path.clone();
        ghost_button(
          ("document-choice", index),
          view.path.as_ref() == Some(&file.path),
          colors,
        )
        .px_2()
        // With many of them the names give way, so every tab stays in reach.
        .flex_shrink_1()
        .min_w_0()
        .child(div().min_w_0().truncate().child(name(&file.path)))
        .child(caption(file.folder.clone(), colors).min_w_0().truncate())
        .tooltip(tooltip(file.path.to_string_lossy().into_owned()))
        .on_click(cx.listener(move |workspace, _, window, cx| {
          let Some(view) = workspace.open_view() else {
            return;
          };
          let choices = view.choices().to_vec();
          let source = Source::Markdown { choices };
          workspace.show_document(Some(path.clone()), source, window, cx);
        }))
      });
      return div()
        .flex_1()
        .min_w_0()
        .flex()
        .gap_1()
        .overflow_hidden()
        .children(tabs)
        .into_any_element();
    }
    let title = view
      .path
      .as_deref()
      .map_or_else(|| "Project instructions".into(), name);
    div()
      .id("document-title")
      .flex_1()
      .min_w_0()
      .flex()
      .items_center()
      .gap_2()
      .children(
        view
          .path
          .is_some()
          .then(|| file_icons::file_icon(file_icons::file(&title))),
      )
      .child(div().min_w_0().truncate().child(title))
      .when_some(view.path.as_ref(), |title, path| {
        title.tooltip(tooltip(path.to_string_lossy().into_owned()))
      })
      .into_any_element()
  }

  fn document_body(
    &self,
    view: &DocumentView,
    window: &Window,
    cx: &mut Context<Self>,
  ) -> AnyElement {
    let colors = self.colors(cx);
    match &view.content {
      _ if view.path.is_none() && view.is_instructions() => empty_state(
        "No instructions for agents in this project. Visr looks for AGENTS.md, CLAUDE.md, \
         CLAUDE.local.md and .claude/CLAUDE.md.",
        colors,
      )
      .px_6()
      .text_center()
      .into_any_element(),
      Content::Loading { slow: false } => div().into_any_element(),
      Content::Loading { slow: true } => {
        empty_state("Opening the file…", colors).into_any_element()
      }
      Content::Unreadable => empty_state("This file can't be read.", colors).into_any_element(),
      Content::Diff(diff) => self.diff_body(view, diff, window, cx),
      Content::Text { blocks, .. } if blocks.is_empty() => {
        empty_state("This file is empty.", colors).into_any_element()
      }
      Content::Text { .. } => {
        let workspace = cx.weak_entity();
        let style = DocumentStyle {
          colors,
          code_font: self.config.font.family.clone().into(),
          on_link: Rc::new(move |link, window, cx| {
            let _ = workspace.update(cx, |workspace, cx| {
              workspace.follow_link(link, window, cx);
            });
          }),
        };
        gpui::list(
          view.list.clone(),
          cx.processor(move |workspace, index: usize, _, _| {
            let Some(view) = workspace.document() else {
              return div().into_any_element();
            };
            let focused = view.link.filter(|link| link.0 == index).map(|link| link.1);
            match view.blocks().get(index) {
              Some(block) => document_block(index, block, focused, &style),
              None => note(
                "This file is too long to show whole. Open it in your editor to read the rest.",
                colors,
              )
              .p_6()
              .text_center()
              .into_any_element(),
            }
          }),
        )
        .flex_1()
        .w_full()
        .min_h_0()
        .into_any_element()
      }
    }
  }

  pub(super) fn render_document(
    &self,
    now: Instant,
    window: &Window,
    cx: &mut Context<Self>,
  ) -> Option<AnyElement> {
    let view = self.document()?;
    let colors = self.colors(cx);
    let open = view.open;
    let button_style = IconButtonStyle::Titlebar { interactive: open };
    let editor = self.editor().zip(view.path.clone()).map(|(editor, path)| {
      icon_button_with_style("document-editor", button_style, colors)
        .child(icon(
          editor.logo.clone(),
          colors.text_muted,
          IconSize::Small,
        ))
        .when(open, |button| {
          button
            .tooltip(tooltip(format!("Open with {}", editor.name)))
            .on_click(cx.listener(move |workspace, _, _, _| workspace.open_in_editor(&path)))
        })
    });
    let panel = self
      .panel_toggle("document-panel", open, cx)
      .when(open, |button| {
        button.on_click(cx.listener(|workspace, _, _, cx| {
          workspace.toggle_panel(workspace.shown_panel, cx);
        }))
      });
    let close = icon_button_with_style("close-document", button_style, colors)
      .child(icon(ICON_CLOSE, colors.text_muted, IconSize::Small))
      .when(open, |button| {
        button
          .tooltip(tooltip("Close"))
          .on_click(cx.listener(|workspace, _, window, cx| {
            workspace.close_document();
            workspace.changed(window, cx);
          }))
      });
    // With the sidebar hidden, the header sits under the traffic lights and the sidebar toggle,
    // as the top left pane's does.
    let hidden = 1.0 - self.sidebar.value(now);
    let header = pane_header(header_left(true, hidden))
      .when(open, |header| {
        header.on_mouse_down(MouseButton::Left, on_titlebar_mouse_down)
      })
      .child(self.document_title(view, cx))
      .children(editor)
      .child(panel)
      .child(close);
    let overlay = self
      .cover_frame(colors.border_focused, cx)
      .overflow_hidden()
      .opacity(view.fade.value(now).min(self.opacity_under_graph(now)))
      // Fading out, it lets clicks through to the panes coming back.
      .when(open, |overlay| overlay.occlude())
      .child(header)
      .child(
        div()
          .flex_1()
          .min_h_0()
          .flex()
          .flex_col()
          .child(self.document_body(view, window, cx)),
      );
    Some(overlay.into_any_element())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_document_covers_only_the_tab_of_its_terminal() {
    let covering = |shown: &[&str]| covering([Some("a"), Some("b"), None].into_iter(), shown);
    assert_eq!(covering(&["x", "b"]), Some(1));
    assert_eq!(covering(&["x"]), None);
    // The one opened with no terminal shows while there is none.
    assert_eq!(covering(&[]), Some(2));
  }

  #[test]
  fn a_document_lasts_as_long_as_its_terminal() {
    let terminal = |address: &str, state| hc_proto::types::Terminal {
      address: address.to_string(),
      name: None,
      argv: Vec::new(),
      cwd: String::new(),
      state,
      labels: Default::default(),
      cols: 80,
      rows: 24,
      title: String::new(),
      status: None,
      foreground: None,
      template: None,
      exit_code: None,
      reason: None,
      parent: None,
    };
    let core = |state| {
      Terminals::from_snapshot(hc_proto::types::SubscribeResult {
        seq: 0,
        channel: None,
        terminals: vec![terminal("a", state), terminal("b", TerminalState::Live)],
      })
    };
    let mut layout = Layout::default();
    layout.new_tab("a");
    // The other one, clicked in the sidebar, takes the place of the one with the document.
    layout.show("b");
    assert!(!layout.shown().contains(&"a"));
    assert!(has_owner(Some("a"), &layout, &core(TerminalState::Live)));
    assert!(!has_owner(
      Some("a"),
      &layout,
      &core(TerminalState::Finished)
    ));
    assert!(!has_owner(
      Some("gone"),
      &layout,
      &core(TerminalState::Live)
    ));
    assert!(!has_owner(None, &layout, &core(TerminalState::Live)));
  }

  #[cfg(unix)]
  #[test]
  fn a_link_is_watched_with_the_file_it_points_to_now() {
    let folder = std::env::temp_dir().join(format!("visr-link-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("create the folder");
    let folder = folder.canonicalize().expect("the folder is there");
    let link = folder.join("CLAUDE.md");
    let mut watched = Vec::new();
    for name in ["AGENTS.md", "OTHER.md"] {
      std::fs::write(folder.join(name), "text").expect("write the file");
      let _ = std::fs::remove_file(&link);
      std::os::unix::fs::symlink(folder.join(name), &link).expect("make the link");
      watched.push(with_target(&link));
    }
    let alone = with_target(&folder.join("OTHER.md"));
    std::fs::remove_dir_all(&folder).expect("remove the folder");
    assert_eq!(watched[0], [link.clone(), folder.join("AGENTS.md")]);
    assert_eq!(watched[1], [link, folder.join("OTHER.md")]);
    assert_eq!(alone, [folder.join("OTHER.md")]);
  }

  #[test]
  fn going_to_another_tab_keeps_the_document() {
    assert!(keeps_document(Action::SelectTab(2)));
    assert!(keeps_document(Action::NewTab));
    assert!(!keeps_document(Action::SplitRight));
    assert!(!keeps_document(Action::FocusNext));
  }
}
