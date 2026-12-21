//! The settings window: a window of its own that can be moved anywhere, with the list of sections
//! on the left and the open section beside it. Its edits go to the workspace, which applies and
//! saves them, so the terminals show every change at once.

use std::cell::Cell;

use gpui::{
  FontWeight, Global, PromptButton, PromptLevel, TitlebarOptions, WindowBounds, WindowHandle,
  WindowOptions, size,
};
use theme::Rgba;
use ui::color_picker::parse_hex_input;
use ui::tokens::{TRAFFIC_LIGHTS_LEFT, TRAFFIC_LIGHTS_TOP};

use super::appearance::{Role, theme_label};
use super::appearance_view::option_row;
use super::appearance_write::CUSTOM_THEME;
use super::updates::Updates;
use super::*;
#[cfg(target_os = "macos")]
use crate::stay_above::fade_in;
use crate::stay_above::{NativeWindow, keep_above};

const WINDOW_WIDTH: f32 = 720.0;
const WINDOW_HEIGHT: f32 = 560.0;
/// Small enough to sit beside a terminal, large enough that a color row and its picker still fit.
const MIN_WIDTH: f32 = 560.0;
const MIN_HEIGHT: f32 = 400.0;
/// The width of the list of sections.
const SECTIONS_WIDTH: f32 = 180.0;

/// The open settings window, kept so a second request brings it forward instead of opening another.
struct SettingsWindow(WindowHandle<Settings>);

impl Global for SettingsWindow {}

/// A part of the settings, listed on the left of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
  Appearance,
  Updates,
}

impl Section {
  /// Every section, in the order the window lists them.
  const ALL: [Section; 2] = [Section::Appearance, Section::Updates];

  fn label(self) -> &'static str {
    match self {
      Section::Appearance => "Appearance",
      Section::Updates => "Updates",
    }
  }
}

/// A color field being edited under its row.
pub(super) struct ColorEdit {
  pub(super) role: Role,
  pub(super) field: Entity<TextField>,
  _events: Subscription,
}

/// The themes the window lists, once they have been read, with a focus handle each.
pub(super) struct ThemeList {
  /// Every theme but Custom, which has a row of its own, by name, with its colors.
  pub(super) named: Vec<(String, theme::Theme)>,
  /// "Match system" first, then one per theme, then Custom.
  pub(super) handles: Vec<FocusHandle>,
  /// Custom's colors, `None` until `themes/custom.toml` exists. Picking Custom reads that file
  /// when there is one, instead of starting over.
  pub(super) custom: Option<theme::Theme>,
  /// The built-in themes Custom can start from, read once.
  pub(super) bases: Vec<(&'static str, theme::Theme)>,
  pub(super) base_handles: Vec<FocusHandle>,
}

/// Where the keyboard can land in the window, kept between frames.
pub(super) struct Handles {
  sections: [FocusHandle; Section::ALL.len()],
  /// The "Based on" row.
  pub(super) base: FocusHandle,
  pub(super) colors: [FocusHandle; Role::ALL.len()],
  pub(super) choose: FocusHandle,
  pub(super) remove: FocusHandle,
  pub(super) dim: FocusHandle,
  pub(super) opacity: FocusHandle,
  pub(super) blur: FocusHandle,
  /// The Updates section's button, whose label follows the update's state.
  pub(super) update: FocusHandle,
  pub(super) copy: FocusHandle,
}

impl Handles {
  fn new(cx: &App) -> Self {
    Self {
      sections: std::array::from_fn(|_| tab_stop(cx)),
      base: tab_stop(cx),
      colors: std::array::from_fn(|_| tab_stop(cx)),
      choose: tab_stop(cx),
      remove: tab_stop(cx),
      dim: tab_stop(cx),
      opacity: tab_stop(cx),
      blur: tab_stop(cx),
      update: tab_stop(cx),
      copy: tab_stop(cx),
    }
  }
}

fn tab_stop(cx: &App) -> FocusHandle {
  cx.focus_handle().tab_stop(true)
}

/// The settings window's content. It reads what it shows from the workspace on every frame.
pub(super) struct Settings {
  pub(super) workspace: WindowHandle<Workspace>,
  section: Section,
  /// The window as a whole, so a click on empty space still puts the keyboard in it.
  focus: FocusHandle,
  /// `None` while the folder of themes is read.
  pub(super) themes: Option<ThemeList>,
  pub(super) editing: Option<ColorEdit>,
  /// The list of themes Custom can start from is open.
  pub(super) choosing_base: bool,
  pub(super) handles: Handles,
  pub(super) updates: Updates,
  /// The scrolling part of the section.
  scroll: ScrollHandle,
  /// The row the scroll was last moved to, so it moves once per row the keyboard lands on.
  scrolled_to: Cell<Option<usize>>,
  /// The look at the themes folder and the active theme.
  _load: Option<Task<()>>,
  /// The question asked before Custom's colors are replaced.
  _confirm: Option<Task<()>>,
  /// Repaints the window when the workspace changes, as after an edit or a theme switch.
  _workspace_changed: Subscription,
  /// Closes the window with the main one, as without it there is nothing to edit.
  _workspace_closed: Subscription,
}

/// Opens the settings window, or brings the one that is open to the front. Does nothing while
/// there is no workspace, as on the setup screen.
pub(crate) fn open_settings(cx: &mut App) {
  let open = cx.try_global::<SettingsWindow>().map(|settings| settings.0);
  // A closed window fails the update, and then a new one opens.
  if let Some(handle) = open
    && handle
      .update(cx, |_, window, _| window.activate_window())
      .is_ok()
  {
    return;
  }
  let Some(workspace) = cx
    .windows()
    .into_iter()
    .find_map(|window| window.downcast::<Workspace>())
  else {
    return;
  };
  let Ok(entity) = workspace.entity(cx) else {
    return;
  };
  let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)), cx);
  let options = WindowOptions {
    window_bounds: Some(WindowBounds::Windowed(bounds)),
    titlebar: Some(TitlebarOptions {
      title: Some("Settings".into()),
      // Same as the main window: Windows keeps its native title bar.
      appears_transparent: cfg!(target_os = "macos"),
      traffic_light_position: Some(point(px(TRAFFIC_LIGHTS_LEFT), px(TRAFFIC_LIGHTS_TOP))),
    }),
    is_minimizable: false,
    window_min_size: Some(size(px(MIN_WIDTH), px(MIN_HEIGHT))),
    ..Default::default()
  };
  // GPUI opens the window on the next tick, so it is recorded, kept above the main one and faded
  // in as it is built. Nothing waits for the open, and a failed one leaves the running app as it was.
  cx.open_window(options, move |window, cx| {
    if let Some(handle) = window.window_handle().downcast::<Settings>() {
      cx.set_global(SettingsWindow(handle));
    }
    if let Some(child) = NativeWindow::of(window) {
      if let Ok(Some(parent)) = workspace.update(cx, |_, window, _| NativeWindow::of(window)) {
        keep_above(child, parent);
      }
      #[cfg(target_os = "macos")]
      fade_in(child, motion::duration());
    }
    cx.new(|cx| Settings::new(workspace, &entity, window, cx))
  })
  .detach();
}

impl Settings {
  fn new(
    workspace: WindowHandle<Workspace>,
    entity: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> Self {
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    let changed = cx.observe(entity, |_, _, cx| cx.notify());
    let closed = cx.observe_release_in(entity, window, |_, _, window, _| window.remove_window());
    let choice = entity.read(cx).config.theme.clone();
    let system = system_appearance(window.appearance());
    let load = cx.spawn(async move |this, cx| {
      let (themes, theme, bases) = cx
        .background_executor()
        .spawn(async move {
          let dir = config::themes_dir();
          let bases = theme::builtin_names()
            .iter()
            .filter_map(|name| Some((*name, theme::builtin(name)?.theme)))
            .collect();
          let themes = config::theme_names(&dir)
            .into_iter()
            .map(|name| {
              let colors = LoadedTheme::load(&ThemeChoice::Named(name.clone()), system, &dir).theme;
              (name, colors)
            })
            .collect();
          (
            themes,
            LoadedTheme::load(&choice, system, &dir).theme,
            bases,
          )
        })
        .await;
      let _ = this.update(cx, |settings, cx| settings.loaded(themes, theme, bases, cx));
    });
    Self {
      workspace,
      section: Section::Appearance,
      focus,
      themes: None,
      editing: None,
      choosing_base: false,
      handles: Handles::new(cx),
      updates: Updates::new(),
      scroll: ScrollHandle::new(),
      scrolled_to: Cell::new(None),
      _load: Some(load),
      _confirm: None,
      _workspace_changed: changed,
      _workspace_closed: closed,
    }
  }

  fn loaded(
    &mut self,
    mut named: Vec<(String, theme::Theme)>,
    theme: theme::Theme,
    bases: Vec<(&'static str, theme::Theme)>,
    cx: &mut Context<Self>,
  ) {
    let custom = named
      .iter()
      .position(|(name, _)| name == CUSTOM_THEME)
      .map(|index| named.remove(index).1);
    let handles = (0..named.len() + 2).map(|_| tab_stop(cx)).collect();
    let base_handles = bases.iter().map(|_| tab_stop(cx)).collect();
    self.themes = Some(ThemeList {
      named,
      handles,
      custom,
      bases,
      base_handles,
    });
    // A theme the workspace applied while this was loading is newer.
    self.edit_workspace(cx, |workspace, _| {
      workspace.theme.get_or_insert(theme);
    });
    self._load = None;
    cx.notify();
  }

  /// Runs `edit` on the workspace. It fails only when the main window closed, and this window
  /// closes with it.
  pub(super) fn edit_workspace(
    &self,
    cx: &mut App,
    edit: impl FnOnce(&mut Workspace, &mut Context<Workspace>),
  ) {
    let _ = self
      .workspace
      .update(cx, |workspace, _, cx| edit(workspace, cx));
  }

  /// Picks a theme. The open color editor closes, as its color belongs to the old theme.
  pub(super) fn pick_theme(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
    self.editing = None;
    self.choosing_base = false;
    let _ = self.workspace.update(cx, |workspace, window, cx| {
      workspace.pick_theme(choice, window, cx)
    });
    cx.notify();
  }

  /// Changes how see-through Visr's window is, and saves it after `delay`.
  pub(super) fn set_window_look(
    &mut self,
    look: config::WindowLook,
    delay: Duration,
    cx: &mut Context<Self>,
  ) {
    let _ = self.workspace.update(cx, |workspace, window, cx| {
      workspace.set_window_look(look, delay, window, cx)
    });
  }

  /// Picks Custom. The first time, it starts as a copy of Default.
  pub(super) fn pick_custom(&mut self, cx: &mut Context<Self>) {
    let Some(list) = self.themes.as_mut() else {
      return;
    };
    if list.custom.is_some() {
      self.pick_theme(ThemeChoice::Named(CUSTOM_THEME.to_string()), cx);
      return;
    }
    let colors = theme::default_theme(theme::Appearance::Dark).theme;
    self.replace_custom(colors, cx);
  }

  /// The built-in theme Custom's colors match, or `None` once they have been edited.
  pub(super) fn base_name(&self, cx: &App) -> Option<&'static str> {
    let theme = self.theme(cx)?;
    let list = self.themes.as_ref()?;
    list
      .bases
      .iter()
      .find(|(_, colors)| colors == theme)
      .map(|(name, _)| *name)
  }

  /// Starts Custom again from the built-in theme at `index`. Edited colors would be lost, so it
  /// asks first, with Cancel as the default answer.
  pub(super) fn start_custom_from(
    &mut self,
    index: usize,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let Some((name, colors)) = self
      .themes
      .as_ref()
      .and_then(|list| list.bases.get(index))
      .cloned()
    else {
      return;
    };
    if self.base_name(cx).is_some() {
      self.replace_custom(colors, cx);
      return;
    }
    let question = format!("Replace your custom colors with {}?", theme_label(name));
    let answer = window.prompt(
      PromptLevel::Warning,
      &question,
      Some("The colors you set in Custom will be lost."),
      &[PromptButton::cancel("Cancel"), PromptButton::new("Replace")],
      cx,
    );
    self._confirm = Some(cx.spawn(async move |this, cx| {
      if answer.await != Ok(1) {
        return;
      }
      let _ = this.update(cx, |settings, cx| settings.replace_custom(colors, cx));
    }));
  }

  fn replace_custom(&mut self, colors: theme::Theme, cx: &mut Context<Self>) {
    self.editing = None;
    self.choosing_base = false;
    self.edit_workspace(cx, |workspace, cx| workspace.use_custom(colors, cx));
    self.note_custom_colors(cx);
    cx.notify();
  }

  /// Keeps Custom's swatches in step with its colors, for when another theme is picked.
  fn note_custom_colors(&mut self, cx: &App) {
    let colors = self.theme(cx).cloned();
    if let Some(list) = self.themes.as_mut() {
      list.custom = colors;
    }
  }

  /// The theme being edited, read from the workspace.
  fn theme<'a>(&self, cx: &'a App) -> Option<&'a theme::Theme> {
    self.workspace.read(cx).ok()?.theme.as_ref()
  }

  /// Opens the color editor under a row, or closes it when it is the one open.
  pub(super) fn toggle_color(&mut self, role: Role, window: &mut Window, cx: &mut Context<Self>) {
    if self.editing.as_ref().is_some_and(|edit| edit.role == role) {
      self.editing = None;
      window.focus(&self.handles.colors[role.index()], cx);
      cx.notify();
      return;
    }
    let Some(text) = self.theme(cx).map(|theme| theme::hex(role.color(theme))) else {
      return;
    };
    let colors = Colors::active(cx);
    let field_colors = TextFieldColors {
      text: colors.text,
      selection: colors.selection,
      cursor: colors.text,
    };
    let family = window.text_style().font_family;
    let field = cx.new(|cx| TextField::new(&text, family, field_colors, window, cx));
    let events = cx.subscribe_in(&field, window, move |settings, field, event, window, cx| {
      settings.on_hex_event(role, field, event, window, cx);
    });
    self.editing = Some(ColorEdit {
      role,
      field,
      _events: events,
    });
    cx.notify();
  }

  fn on_hex_event(
    &mut self,
    role: Role,
    field: &Entity<TextField>,
    event: &FieldEvent,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    match event {
      FieldEvent::Submit(text) => match parse_hex_input(text) {
        Some(color) => self.set_color(role, color, cx),
        // Not a color: the field goes back to the one in use.
        None => self.show_hex(role, cx),
      },
      FieldEvent::Cancel => {
        // Escape first undoes what was typed, then closes the editor.
        let typed = field.read(cx).text();
        let unchanged = self
          .theme(cx)
          .is_some_and(|theme| theme::hex(role.color(theme)) == typed);
        if unchanged {
          self.toggle_color(role, window, cx);
        } else {
          self.show_hex(role, cx);
        }
      }
    }
  }

  /// Applies a color to the theme being edited, and shows it in the open field.
  pub(super) fn set_color(&mut self, role: Role, color: Rgba, cx: &mut Context<Self>) {
    self.edit_workspace(cx, |workspace, cx| {
      workspace.set_role_color(role, color, cx)
    });
    self.note_custom_colors(cx);
    self.show_hex(role, cx);
  }

  /// Puts the color in use into the open editor's field.
  fn show_hex(&mut self, role: Role, cx: &mut Context<Self>) {
    let Some(edit) = self.editing.as_ref().filter(|edit| edit.role == role) else {
      return;
    };
    let Some(text) = self.theme(cx).map(|theme| theme::hex(role.color(theme))) else {
      return;
    };
    let field = edit.field.clone();
    field.update(cx, |field, cx| field.set_text(&text, cx));
  }

  /// Escape closes the window, and the system hands focus back to the window it came from. Tab
  /// moves through the controls.
  fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
    // Ctrl or Cmd with these keys is some other shortcut, which the window must not take.
    let modifiers = &event.keystroke.modifiers;
    if modifiers.control || modifiers.platform {
      return;
    }
    match event.keystroke.key.as_str() {
      "escape" if !event.is_held => window.remove_window(),
      "tab" if modifiers.shift => window.focus_prev(cx),
      "tab" => window.focus_next(cx),
      _ => return,
    }
    cx.stop_propagation();
  }

  fn render_sections(
    &self,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> impl IntoElement {
    let rows = Section::ALL
      .into_iter()
      .zip(&self.handles.sections)
      .map(|(section, handle)| {
        option_row(
          ("settings-section", section as usize),
          handle,
          section == self.section,
          colors,
          window,
        )
        .child(section.label())
        .on_click(cx.listener(move |settings, _, _, cx| {
          settings.section = section;
          cx.notify();
        }))
      });
    div()
      .w(px(SECTIONS_WIDTH))
      .h_full()
      .flex_none()
      .flex()
      .flex_col()
      .gap_1()
      .px_2()
      // Leaves room for the macOS traffic lights, which sit over this strip.
      .child(
        div()
          .h(px(TITLEBAR_HEIGHT))
          .flex_none()
          .on_mouse_down(MouseButton::Left, on_titlebar_mouse_down),
      )
      .child(
        div()
          .px_2()
          .pb_2()
          // Lines up with the rows' text, which sits inside their 1 px focus ring.
          .border_l_1()
          .border_color(gpui::transparent_black())
          .text_size(px(14.0))
          .font_weight(FontWeight::SEMIBOLD)
          .child("Settings"),
      )
      .children(rows)
  }
}

impl Render for Settings {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let colors = Colors::active(cx);
    let cx = &*cx;
    let mut rows = match (self.section, self.workspace.read(cx)) {
      (Section::Appearance, Ok(workspace)) => self.render_appearance(workspace, colors, window, cx),
      (Section::Updates, Ok(_)) => self.render_updates(colors, window, cx),
      // The main window is closing, and this one with it.
      (_, Err(_)) => Vec::new(),
    };
    // Tab moves the keyboard to a row that may be past the fold. This runs when it lands on a new
    // row, not every frame, so the wheel still scrolls freely while a row keeps the keyboard.
    match rows.iter().position(|row| row.focused) {
      Some(index) if self.scrolled_to.replace(Some(index)) != Some(index) => {
        self.scroll.scroll_to_item(index);
      }
      Some(_) => {}
      None => self.scrolled_to.set(None),
    }
    let header = div()
      .h(px(TITLEBAR_HEIGHT))
      .flex_none()
      .flex()
      .items_center()
      .px_4()
      .text_size(px(14.0))
      .on_mouse_down(MouseButton::Left, on_titlebar_mouse_down)
      .child(self.section.label());
    let body = div()
      .id("settings-scroll")
      .flex_1()
      .min_h_0()
      .overflow_y_scroll()
      .track_scroll(&self.scroll)
      .px_2()
      .pb_3()
      .children(rows.drain(..).map(|row| row.element));
    div()
      .id("settings")
      .track_focus(&self.focus)
      .on_key_down(cx.listener(Self::on_key_down))
      .size_full()
      .flex()
      .bg(colors.surface)
      .text_color(colors.text)
      .child(self.render_sections(colors, window, cx))
      .child(
        div()
          .flex_1()
          .min_w_0()
          .h_full()
          .flex()
          .flex_col()
          .border_l_1()
          .border_color(colors.border)
          .bg(colors.surface_raised)
          .child(header)
          .child(body),
      )
  }
}
