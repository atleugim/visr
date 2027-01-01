//! The Keyboard section of the settings window: every action with its shortcut, changed by
//! pressing the new one, and the default beside a shortcut that was changed.

use config::{ACTIONS, KeySetting};
use gpui::{Keystroke, PromptButton, PromptLevel};
use ui::row::focusable_row;
use ui::text_field::field_frame;
use ui::tokens::ControlSize;

use super::appearance_view::{Row, section_title, setting_note, setting_warning, text_button};
use super::settings::Settings;
use super::*;
use crate::unshifted::unshifted;

/// Room for the longest text a shortcut shows, "Press a shortcut…", so the column never moves.
const SHORTCUT_WIDTH: f32 = 136.0;

/// The search field above the list, made the first time the section opens.
pub(super) struct KeySearch {
  field: Entity<TextField>,
  /// Repaints the list as the search changes.
  _typed: Subscription,
  _events: Subscription,
}

/// A line under an action's row: why the last key pressed for it can't be its shortcut.
pub(super) struct KeyNotice {
  action: Action,
  text: SharedString,
}

/// What the section calls an action.
pub(super) fn action_label(action: Action) -> String {
  let label = match action {
    Action::NewTab => "New tab",
    Action::CloseTab => "Close tab",
    Action::MoveTabUp => "Move tab up",
    Action::MoveTabDown => "Move tab down",
    Action::TogglePin => "Pin or unpin tab",
    Action::SelectTab(index) => return format!("Go to tab {}", index + 1),
    Action::SplitRight => "Split right",
    Action::SplitDown => "Split down",
    Action::ClosePane => "Close pane",
    Action::ZoomPane => "Zoom pane",
    Action::FocusNext => "Focus next pane",
    Action::FocusPrev => "Focus previous pane",
    Action::NewFolder => "New folder",
    Action::MoveToNewFolder => "Move tab to new folder",
    Action::ToggleFolder => "Open or close folder",
    Action::RemoveFromFolder => "Remove tab from folder",
    Action::ToggleSidebar => "Show or hide sidebar",
    Action::ToggleGraph => "Show or hide graph",
    Action::ToggleFiles => "Show or hide files",
    Action::ToggleChanges => "Show or hide changes",
    Action::ToggleInstructions => "Show or hide project instructions",
    Action::OpenInEditor => "Open the file in the editor",
    Action::FocusPanel => "Go to the side panel",
    Action::OpenMoreMenu => "Open the More menu",
    Action::OpenTabMenu => "Open the tab's menu",
    Action::OpenNotification => "Open latest notification",
    Action::FocusNotifications => "Go to notifications",
    Action::Copy => "Copy",
    Action::Paste => "Paste",
    Action::IncreaseFontSize => "Increase font size",
    Action::DecreaseFontSize => "Decrease font size",
    Action::ResetFontSize => "Reset font size",
    Action::ReloadTheme => "Reload theme",
    Action::OpenSettings => "Open settings",
    Action::Quit => "Quit",
  };
  label.to_string()
}

/// The heading an action is listed under. `config::ACTIONS` keeps each group together.
fn group(action: Action) -> &'static str {
  match action {
    Action::NewTab
    | Action::CloseTab
    | Action::MoveTabUp
    | Action::MoveTabDown
    | Action::TogglePin
    | Action::SelectTab(_) => "Tabs",
    Action::SplitRight
    | Action::SplitDown
    | Action::ClosePane
    | Action::ZoomPane
    | Action::FocusNext
    | Action::FocusPrev => "Panes",
    Action::NewFolder
    | Action::MoveToNewFolder
    | Action::ToggleFolder
    | Action::RemoveFromFolder => "Folders",
    Action::ToggleSidebar
    | Action::ToggleGraph
    | Action::ToggleFiles
    | Action::ToggleChanges
    | Action::ToggleInstructions
    | Action::OpenInEditor
    | Action::FocusPanel
    | Action::OpenMoreMenu
    | Action::OpenTabMenu
    | Action::OpenNotification
    | Action::FocusNotifications
    | Action::Copy
    | Action::Paste
    | Action::IncreaseFontSize
    | Action::DecreaseFontSize
    | Action::ResetFontSize
    | Action::ReloadTheme
    | Action::OpenSettings
    | Action::Quit => "General",
  }
}

/// Why a key can't be a shortcut, or `None` when it can. Without Ctrl, Alt or Cmd the key would
/// be taken from what is typed into the terminals.
fn refusal(press: &KeyPress) -> Option<&'static str> {
  if press.ctrl || press.alt || press.platform {
    return None;
  }
  Some(if cfg!(target_os = "macos") {
    "Hold ⌘, ⌃ or ⌥ with the key, so typing still reaches your terminals."
  } else {
    "Hold Ctrl or Alt with the key, so typing still reaches your terminals."
  })
}

fn index_of(action: Action) -> usize {
  ACTIONS
    .iter()
    .position(|(_, listed)| *listed == action)
    .expect("every action is listed in ACTIONS")
}

impl Settings {
  /// Waits for the new shortcut of `action`, with the keyboard on its row.
  fn start_recording(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
    // Enter and Space click the focused row as they come up: a plain Enter pressed as a shortcut
    // must leave its note in place.
    if self.recording == Some(action) {
      return;
    }
    self.recording = Some(action);
    self.key_notice = None;
    window.focus(&self.handles.keys[index_of(action)], cx);
    cx.notify();
  }

  /// Takes the key pressed while recording as the action's shortcut. Escape stops recording, and
  /// a key that can't be a shortcut keeps it going with a note saying why.
  pub(super) fn record_key(
    &mut self,
    action: Action,
    keystroke: &Keystroke,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let plain = !keystroke.modifiers.modified();
    if keystroke.key == "escape" && plain {
      self.recording = None;
      self.key_notice = None;
      cx.notify();
      return;
    }
    if matches!(keystroke.key.as_str(), "backspace" | "delete") && plain {
      self.recording = None;
      self.set_key(action, KeySetting::Unbound, window, cx);
      return;
    }
    // Named as the keymap has it, so a key another action has is seen as taken.
    let base = input::shifted_base(keystroke, window.modifiers(), unshifted);
    let (press, quit) = match self.workspace.read(cx) {
      Ok(workspace) => {
        let keys = &workspace.config.keys;
        let press = input::bound_press(keystroke, base, keys);
        let quit = keys.action(&press) == Some(Action::Quit);
        (press, quit)
      }
      Err(_) => (input::key_press(keystroke), false),
    };
    let refused = match refusal(&press) {
      Some(why) => Some(why.to_string()),
      None => quit.then(|| format!("{} is kept for Quit.", press.label())),
    };
    if let Some(text) = refused {
      self.key_notice = Some(KeyNotice {
        action,
        text: text.into(),
      });
      cx.notify();
      return;
    }
    self.recording = None;
    self.set_key(action, KeySetting::Key(press), window, cx);
  }

  /// Gives `action` its key. When another action has that key, it asks first, with Cancel as the
  /// default answer, as that action is left without one.
  fn set_key(
    &mut self,
    action: Action,
    setting: KeySetting,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let Ok(workspace) = self.workspace.read(cx) else {
      return;
    };
    let keys = &workspace.config.keys;
    let changes = keys.changes_for(action, setting);
    let taken = changes
      .iter()
      .find(|(other, _)| *other != action)
      .and_then(|(other, _)| Some((*other, keys.binding(*other)?.label())));
    cx.notify();
    let Some((other, key)) = taken else {
      self.edit_workspace(cx, |workspace, cx| workspace.set_keys(changes, cx));
      return;
    };
    let other = action_label(other);
    let question = format!("{key} is already used by {other}");
    let detail = format!(
      "Use it for {} instead? {other} will have no shortcut.",
      action_label(action)
    );
    let answer = window.prompt(
      PromptLevel::Warning,
      &question,
      Some(&detail),
      &[PromptButton::cancel("Cancel"), PromptButton::new("Replace")],
      cx,
    );
    self._confirm = Some(cx.spawn(async move |this, cx| {
      if answer.await != Ok(1) {
        return;
      }
      let _ = this.update(cx, |settings, cx| {
        settings.edit_workspace(cx, |workspace, cx| workspace.set_keys(changes, cx));
      });
    }));
  }

  /// The section's rows, flat, so the scrolling body can bring the focused one into view.
  pub(super) fn render_keys(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let keys = &workspace.config.keys;
    let query = self
      .key_search
      .as_ref()
      .map(|search| search.field.read(cx).text().trim().to_lowercase())
      .unwrap_or_default();
    let searching = self
      .key_search
      .as_ref()
      .is_some_and(|search| search.field.read(cx).is_focused(window));
    let mut rows = vec![
      Row::new(
        self.render_key_search(query.is_empty(), searching, colors),
        searching,
      )
      .on_page(),
      Row::plain(setting_note(
        "Click an action, then press its new shortcut. Escape cancels, Backspace removes it.",
        colors,
      ))
      .on_page(),
    ];
    let mut heading = None;
    for (index, (_, action)) in ACTIONS.into_iter().enumerate() {
      // Quit's key can't be changed, so it isn't listed.
      if action == Action::Quit || !matches_query(action, keys.binding(action), &query) {
        continue;
      }
      if heading != Some(group(action)) {
        heading = Some(group(action));
        rows.push(section_title(group(action)));
      }
      let current = keys.binding(action);
      let default = self.default_keys.binding(action);
      let recording = self.recording == Some(action);
      let shortcut = div()
        // Wide shortcuts, spelled out on Windows, grow to the left.
        .min_w(px(SHORTCUT_WIDTH))
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .text_size(px(TEXT_XS))
        .text_color(colors.text_muted)
        .map(|shortcut| match (recording, current) {
          (true, _) => shortcut.child("Press a shortcut…"),
          (false, Some(press)) => shortcut.child(Kbd::new(press.keys())),
          (false, None) => shortcut.child("None"),
        });
      let changed = current != default;
      let reset_handle = &self.handles.key_resets[index];
      let reset = changed.then(|| {
        text_button(("keys-reset", index), "Reset", reset_handle).on_click(cx.listener(
          move |settings, _, window, cx| {
            cx.stop_propagation();
            settings.recording = None;
            settings.set_key(action, KeySetting::Default, window, cx);
          },
        ))
      });
      let default_label = changed.then(|| {
        div()
          .flex()
          .items_center()
          .gap_1()
          .text_size(px(TEXT_XS))
          .text_color(colors.text_muted)
          .child("Default")
          .map(|label| match default {
            Some(press) => label.child(Kbd::new(press.keys())),
            None => label.child("none"),
          })
      });
      let handle = &self.handles.keys[index];
      let row = focusable_row(("keys-row", index), handle, recording, colors, window)
        .justify_between()
        .child(div().min_w_0().truncate().child(action_label(action)))
        .child(
          div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .children(default_label)
            .children(reset)
            .child(shortcut),
        )
        .on_click(
          cx.listener(move |settings, _, window, cx| settings.start_recording(action, window, cx)),
        );
      rows.push(Row::new(
        row,
        handle.is_focused(window) || reset_handle.is_focused(window),
      ));
      let notice = self
        .key_notice
        .as_ref()
        .filter(|notice| notice.action == action);
      if let Some(notice) = notice {
        rows.push(Row::plain(setting_warning(notice.text.clone(), colors)).under_previous());
      }
    }
    if heading.is_none() {
      rows.push(Row::plain(setting_note("No shortcut matches the search.", colors)).on_page());
    }
    rows
  }

  /// Makes the search field the first time the section opens. The keyboard stays where it was.
  pub(super) fn make_key_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    if self.key_search.is_some() {
      return;
    }
    let colors = Colors::active(cx);
    let field_colors = TextFieldColors {
      text: colors.text,
      selection: colors.selection,
      cursor: colors.text,
    };
    let family = crate::ui_font_family(window, cx);
    let field = cx.new(|cx| TextField::new("", family, field_colors, cx));
    let typed = cx.observe(&field, |_, _, cx| cx.notify());
    let events = cx.subscribe_in(&field, window, |_, field, event, window, cx| {
      // Escape empties the search first, then closes the window as it does everywhere else.
      if let FieldEvent::Cancel = event {
        if field.read(cx).text().is_empty() {
          window.remove_window();
        } else {
          field.update(cx, |field, cx| field.set_text("", cx));
        }
      }
    });
    self.key_search = Some(KeySearch {
      field,
      _typed: typed,
      _events: events,
    });
  }

  fn render_key_search(
    &self,
    empty: bool,
    focused: bool,
    colors: Colors,
  ) -> impl IntoElement + use<> {
    let field = self.key_search.as_ref().map(|search| search.field.clone());
    field_frame("keys-search", ControlSize::Base, focused, colors)
      // Room for the focus ring, which the scrolling body would cut at its top edge.
      .mt_1()
      .mb_1()
      .when(empty, |search| {
        search.child(
          div()
            .absolute()
            .left_3()
            .text_color(colors.text_muted)
            .child("Search by action or shortcut"),
        )
      })
      .children(field.map(|field| div().flex_1().h_full().py_2().child(field)))
  }
}

/// Whether the search `query`, already lowercase, finds `action`: in its name, its shortcut as
/// shown, or its shortcut as written in `config.toml`.
fn matches_query(action: Action, press: Option<&KeyPress>, query: &str) -> bool {
  if query.is_empty() {
    return true;
  }
  let shortcut = press.map(|press| [press.label(), press.binding_text()]);
  std::iter::once(action_label(action))
    .chain(shortcut.into_iter().flatten())
    .any(|text| text.to_lowercase().contains(query))
}
