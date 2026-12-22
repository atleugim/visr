//! The settings window: a window of its own that can be moved anywhere, with the list of sections
//! on the left and the open section beside it. Its edits go to the workspace, which applies and
//! saves them, so the terminals show every change at once.

use std::cell::Cell;

use config::KeySetting;
use gpui::{
  Global, PromptButton, PromptLevel, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions,
  size,
};
use theme::Rgba;
use ui::color_picker::parse_hex_input;
use ui::row::focusable_row;
use ui::text::heading;
use ui::tokens::{CONTROL_HEIGHT_SMALL, TRAFFIC_LIGHTS_LEFT, TRAFFIC_LIGHTS_TOP};

use super::appearance::{Role, theme_label};
use super::appearance_view::{in_cards, text_button};
use super::appearance_write::CUSTOM_THEME;
use super::font_view::FontFamilies;
use super::keys_view::{KeyNotice, KeySearch};
use super::updates::{Updates, update_dot};
use super::*;
#[cfg(target_os = "macos")]
use crate::stay_above::fade_in;
use crate::stay_above::{NativeWindow, keep_above};

const WINDOW_WIDTH: f32 = 780.0;
const WINDOW_HEIGHT: f32 = 560.0;
/// Small enough to sit beside a terminal, large enough that a color row and its picker still fit.
const MIN_WIDTH: f32 = 640.0;
const MIN_HEIGHT: f32 = 400.0;
/// The width of the list of sections.
const SECTIONS_WIDTH: f32 = 180.0;
/// The height of the section's header: Reset with 16 px above it and 8 below.
const HEADER_HEIGHT: f32 = 16.0 + CONTROL_HEIGHT_SMALL + 8.0;

/// The open settings window, kept so a second request brings it forward instead of opening another.
struct SettingsWindow(WindowHandle<Settings>);

impl Global for SettingsWindow {}

/// A part of the settings, listed on the left of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
  Appearance,
  Font,
  Keyboard,
  Updates,
}

impl Section {
  /// Every section, in the order the window lists them.
  const ALL: [Section; 4] = [
    Section::Appearance,
    Section::Font,
    Section::Keyboard,
    Section::Updates,
  ];

  fn label(self) -> &'static str {
    match self {
      Section::Appearance => "Appearance",
      Section::Font => "Font",
      Section::Keyboard => "Keyboard",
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
  /// The link to Visr's releases.
  pub(super) releases: FocusHandle,
  /// The Updates section's button, whose label follows the update's state.
  pub(super) update: FocusHandle,
  pub(super) copy: FocusHandle,
  /// One per action in the Keyboard section, in `config::ACTIONS` order: its row, then its Reset.
  pub(super) keys: [FocusHandle; config::ACTIONS.len()],
  pub(super) key_resets: [FocusHandle; config::ACTIONS.len()],
  pub(super) font_family: FocusHandle,
  pub(super) font_style: FocusHandle,
  pub(super) ui_font: FocusHandle,
  pub(super) font_size: FocusHandle,
  pub(super) line_height: FocusHandle,
  /// The Reset of the section shown.
  reset: FocusHandle,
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
      releases: tab_stop(cx),
      update: tab_stop(cx),
      copy: tab_stop(cx),
      keys: std::array::from_fn(|_| tab_stop(cx)),
      key_resets: std::array::from_fn(|_| tab_stop(cx)),
      font_family: tab_stop(cx),
      font_style: tab_stop(cx),
      ui_font: tab_stop(cx),
      font_size: tab_stop(cx),
      line_height: tab_stop(cx),
      reset: tab_stop(cx),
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
  /// The platform's default keys, read once, shown beside a key that was changed.
  pub(super) default_keys: config::Keymap,
  /// The action waiting for its new shortcut to be pressed.
  pub(super) recording: Option<Action>,
  pub(super) key_notice: Option<KeyNotice>,
  pub(super) key_search: Option<KeySearch>,
  /// `None` until the installed families have been looked up.
  pub(super) font_families: Option<FontFamilies>,
  pub(super) _font_families_load: Option<Task<()>>,
  /// The default font, read once, which Reset goes back to.
  default_font: config::FontConfig,
  /// The scrolling part of the section.
  scroll: ScrollHandle,
  /// The row the scroll was last moved to, so it moves once per row the keyboard lands on.
  scrolled_to: Cell<Option<usize>>,
  /// The look at the themes folder and the active theme.
  _load: Option<Task<()>>,
  /// The question asked before something is lost: Custom's colors, or another action's shortcut.
  pub(super) _confirm: Option<Task<()>>,
  /// Repaints the window when the workspace changes, as after an edit or a theme switch.
  _workspace_changed: Subscription,
  /// Closes the window with the main one, as without it there is nothing to edit.
  _workspace_closed: Subscription,
}

/// Opens the settings window, or brings the one that is open to the front. Does nothing while
/// there is no workspace, as on the setup screen.
pub(crate) fn open_settings(cx: &mut App) {
  open(None, cx);
}

/// Opens the settings window on `section`, or shows that section in the one that is open.
pub(super) fn open_settings_on(section: Section, cx: &mut App) {
  open(Some(section), cx);
}

/// Opens the window on `section`, Appearance by default; an open one keeps its own section
/// unless one is asked for.
fn open(section: Option<Section>, cx: &mut App) {
  let open = cx.try_global::<SettingsWindow>().map(|settings| settings.0);
  // A closed window fails the update, and then a new one opens.
  if let Some(handle) = open
    && handle
      .update(cx, |settings, window, cx| {
        if let Some(section) = section {
          settings.show_section(section, window, cx);
        }
        window.activate_window();
      })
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
    let section = section.unwrap_or(Section::Appearance);
    cx.new(|cx| Settings::new(workspace, &entity, section, window, cx))
  })
  .detach();
}

impl Settings {
  fn new(
    workspace: WindowHandle<Workspace>,
    entity: &Entity<Workspace>,
    section: Section,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> Self {
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    let changed = cx.observe(entity, |settings, _, cx| {
      settings.note_core_update(cx);
      cx.notify();
    });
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
    let mut settings = Self {
      workspace,
      section,
      focus,
      themes: None,
      editing: None,
      choosing_base: false,
      handles: Handles::new(cx),
      updates: Updates::new(),
      default_keys: config::Keymap::defaults(),
      recording: None,
      key_notice: None,
      key_search: None,
      font_families: None,
      _font_families_load: None,
      default_font: Config::defaults().font,
      scroll: ScrollHandle::new(),
      scrolled_to: Cell::new(None),
      _load: Some(load),
      _confirm: None,
      _workspace_changed: changed,
      _workspace_closed: closed,
    };
    settings.note_core_update(cx);
    settings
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
    let family = crate::ui_font_family(window, cx);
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
    // While a shortcut is recorded, every key is the shortcut, Escape aside.
    if let Some(action) = self.recording {
      cx.stop_propagation();
      if !event.is_held {
        self.record_key(action, &event.keystroke, window, cx);
      }
      return;
    }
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

  /// Shows `section`, with a shortcut being recorded given up.
  fn show_section(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
    self.section = section;
    self.recording = None;
    self.key_notice = None;
    match section {
      Section::Keyboard => self.open_key_search(window, cx),
      Section::Font => self.load_font_families(cx),
      _ => {}
    }
    cx.notify();
  }

  /// Whether anything in the section shown differs from its default, so Reset has something to do.
  fn is_changed(&self, cx: &App) -> bool {
    let Ok(workspace) = self.workspace.read(cx) else {
      return false;
    };
    let config = &workspace.config;
    match self.section {
      Section::Appearance => {
        config.theme != ThemeChoice::System
          || config.wallpaper.is_some()
          || config.window.see_through().is_some()
          || config.window.blur
      }
      Section::Font => config.font != self.default_font || config.ui_font.is_some(),
      Section::Keyboard => !key_resets(&config.keys, &self.default_keys).is_empty(),
      Section::Updates => false,
    }
  }

  /// Puts the section shown back to its defaults. It asks first, with Cancel as the default
  /// answer, as everything set there is lost at once.
  fn ask_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let section = self.section;
    let detail = match section {
      Section::Appearance => {
        "The theme will match the system, and the wallpaper, opacity and blur will be removed. \
         Your Custom colors are kept."
      }
      Section::Font => "The terminal and interface fonts will go back to their defaults.",
      Section::Keyboard => "Every shortcut you changed will go back to its default.",
      Section::Updates => return,
    };
    let answer = window.prompt(
      PromptLevel::Warning,
      &format!("Reset {} settings?", section.label().to_lowercase()),
      Some(detail),
      &[PromptButton::cancel("Cancel"), PromptButton::new("Reset")],
      cx,
    );
    self._confirm = Some(cx.spawn_in(window, async move |this, cx| {
      if answer.await != Ok(1) {
        return;
      }
      let _ = this.update_in(cx, |settings, window, cx| {
        settings.reset(section, cx);
        // Reset goes away with nothing left to reset, so the window takes the keyboard back.
        window.focus(&settings.focus, cx);
      });
    }));
  }

  fn reset(&mut self, section: Section, cx: &mut Context<Self>) {
    match section {
      Section::Appearance => {
        self.pick_theme(ThemeChoice::System, cx);
        self.edit_workspace(cx, |workspace, cx| workspace.remove_wallpaper(cx));
        self.set_window_look(config::WindowLook::default(), Duration::ZERO, cx);
      }
      Section::Font => {
        self.set_font(self.default_font.clone(), Duration::ZERO, cx);
        self.edit_workspace(cx, |workspace, cx| workspace.set_ui_font(None, cx));
      }
      Section::Keyboard => {
        self.recording = None;
        self.key_notice = None;
        let defaults = &self.default_keys;
        self.edit_workspace(cx, |workspace, cx| {
          let changes = key_resets(&workspace.config.keys, defaults);
          workspace.set_keys(changes, cx);
        });
      }
      Section::Updates => {}
    }
    cx.notify();
  }

  fn render_sections(
    &self,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> impl IntoElement {
    let update_found = self
      .workspace
      .read(cx)
      .is_ok_and(|workspace| workspace.core_update().is_some());
    let rows = Section::ALL
      .into_iter()
      .zip(&self.handles.sections)
      .map(|(section, handle)| {
        focusable_row(
          ("settings-section", section as usize),
          handle,
          section == self.section,
          colors,
          window,
        )
        .child(div().flex_1().child(section.label()))
        .when(section == Section::Updates && update_found, |row| {
          row.child(update_dot(colors))
        })
        .on_click(cx.listener(move |settings, _, window, cx| {
          settings.show_section(section, window, cx);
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
      .child(heading("Settings").px_2().pb_2())
      .children(rows)
  }
}

/// What puts every action whose key differs from its default back on it.
fn key_resets(keys: &config::Keymap, defaults: &config::Keymap) -> Vec<(Action, KeySetting)> {
  config::ACTIONS
    .into_iter()
    .filter(|(_, action)| keys.binding(*action) != defaults.binding(*action))
    .map(|(_, action)| (action, KeySetting::Default))
    .collect()
}

impl Render for Settings {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let colors = Colors::active(cx);
    let cx = &*cx;
    let rows = match (self.section, self.workspace.read(cx)) {
      (Section::Appearance, Ok(workspace)) => self.render_appearance(workspace, colors, window, cx),
      (Section::Font, Ok(workspace)) => self.render_font(workspace, colors, window, cx),
      (Section::Keyboard, Ok(workspace)) => self.render_keys(workspace, colors, window, cx),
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
    // As far from the top as from the sides. The height is fixed, so Reset showing moves nothing.
    let header = div()
      .h(px(HEADER_HEIGHT))
      .flex_none()
      .flex()
      .items_center()
      .px_4()
      .pt_4()
      .pb_2()
      .justify_between()
      .on_mouse_down(MouseButton::Left, on_titlebar_mouse_down)
      .child(heading(self.section.label()))
      .children(self.is_changed(cx).then(|| {
        let reset = text_button("settings-reset", "Reset", &self.handles.reset)
          .on_click(cx.listener(|settings, _, window, cx| settings.ask_reset(window, cx)));
        // A quick second click is the button's, not a double click on the title bar.
        div()
          .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
          .child(reset)
      }));
    let body = div()
      .id("settings-scroll")
      .flex_1()
      .min_h_0()
      .overflow_y_scroll()
      .track_scroll(&self.scroll)
      .px_4()
      .pb_4()
      .children(in_cards(rows, colors));
    div()
      .id("settings")
      .when_some(crate::ui_font(cx), |root, family| root.font_family(family))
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
          .bg(colors.surface_sunken)
          .child(header)
          .child(body),
      )
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn resetting_keys_undoes_swaps_and_removals() {
    let defaults = config::Keymap::defaults();
    let key = |action| {
      defaults
        .binding(action)
        .cloned()
        .expect("has a default key")
    };
    let mut keys = config::Keymap::defaults();
    keys.set(Action::NewTab, &KeySetting::Key(key(Action::CloseTab)));
    keys.set(Action::CloseTab, &KeySetting::Key(key(Action::NewTab)));
    keys.set(Action::SplitRight, &KeySetting::Unbound);
    for (action, setting) in key_resets(&keys, &defaults) {
      keys.set(action, &setting);
    }
    for (_, action) in config::ACTIONS {
      assert_eq!(keys.binding(action), defaults.binding(action), "{action:?}");
    }
  }
}
