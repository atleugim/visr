//! Appearance edits: themes, colors and wallpaper, saved to config.toml and a user theme.
//!
//! A change shows at once, in memory, and is written to disk a moment later off the UI thread.
//! The settings window draws the controls (see `appearance_view`).

use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use config::{FontConfig, KeySetting, Wallpaper, WindowLook};
use gpui::PathPromptOptions;
use theme::{Rgba, Theme};

use super::appearance_write::{copied_wallpaper_name, copy_image, custom_name, write};
use super::*;

/// How long an edit waits for a slider or a color to stop moving before it writes the file.
pub(super) const DEBOUNCE: Duration = Duration::from_millis(250);

/// How far one step of the dim slider moves.
pub(super) const DIM_STEP: f32 = 0.05;
/// How far one step of the opacity slider moves.
pub(super) const OPACITY_STEP: f32 = 0.05;

/// The colors of Custom the settings window lets a person change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
  Background,
  Text,
  MutedText,
  FocusedEdge,
  Accent,
  TerminalText,
  TerminalBackground,
  Cursor,
  Selection,
}

impl Role {
  /// Every role, in the order the settings window lists them.
  pub(super) const ALL: [Role; 9] = [
    Role::Background,
    Role::Text,
    Role::MutedText,
    Role::FocusedEdge,
    Role::Accent,
    Role::TerminalText,
    Role::TerminalBackground,
    Role::Cursor,
    Role::Selection,
  ];

  pub(super) fn index(self) -> usize {
    self as usize
  }

  pub(super) fn label(self) -> &'static str {
    match self {
      Role::Background => "Background and sidebar",
      Role::Text => "Text",
      Role::MutedText => "Muted text",
      Role::FocusedEdge => "Focused pane edge",
      Role::Accent => "Accent",
      Role::TerminalText => "Terminal text",
      Role::TerminalBackground => "Terminal background",
      Role::Cursor => "Cursor",
      Role::Selection => "Selection",
    }
  }

  pub(super) fn color(self, theme: &Theme) -> Rgba {
    match self {
      Role::Background => theme.ui.surface,
      Role::Text => theme.ui.text,
      Role::MutedText => theme.ui.text_muted,
      Role::FocusedEdge => theme.ui.border_focused,
      Role::Accent => theme.ui.button_primary,
      Role::TerminalText => theme.terminal.foreground,
      Role::TerminalBackground => theme.terminal.background,
      Role::Cursor => theme.terminal.cursor,
      Role::Selection => theme.terminal.selection,
    }
  }

  pub(super) fn set(self, theme: &mut Theme, color: Rgba) {
    match self {
      Role::Background => theme.ui.surface = color,
      Role::Text => theme.ui.text = color,
      Role::MutedText => theme.ui.text_muted = color,
      Role::FocusedEdge => theme.ui.border_focused = color,
      Role::Accent => {
        theme.ui.button_primary = color;
        theme.ui.button_primary_text =
          most_readable_on(color, [theme.ui.text, theme.ui.surface_sunken]);
      }
      Role::TerminalText => theme.terminal.foreground = color,
      Role::TerminalBackground => theme.terminal.background = color,
      Role::Cursor => theme.terminal.cursor = color,
      Role::Selection => theme.terminal.selection = color,
    }
  }
}

/// How bright a color looks, from 0 to 1: WCAG's relative luminance.
fn luminance(color: Rgba) -> f32 {
  let linear = |channel: u8| {
    let channel = f32::from(channel) / 255.0;
    if channel <= 0.04045 {
      channel / 12.92
    } else {
      ((channel + 0.055) / 1.055).powf(2.4)
    }
  };
  0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// Which of the two colors stands out more on `background`, so a button's label stays readable on
/// any accent the person picks.
fn most_readable_on(background: Rgba, [first, second]: [Rgba; 2]) -> Rgba {
  let contrast = |color| {
    let (a, b) = (luminance(color), luminance(background));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
  };
  if contrast(first) >= contrast(second) {
    first
  } else {
    second
  }
}

impl Workspace {
  /// Picks the themes for dark and light. The one for the system's appearance shows at once, and
  /// both are written to `config.toml` right away.
  pub(super) fn pick_themes(
    &mut self,
    choice: ThemeChoice,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if self.config.theme == choice {
      return;
    }
    for appearance in [theme::Appearance::Dark, theme::Appearance::Light] {
      let name = choice.name(appearance);
      if self.config.theme.name(appearance) != name {
        self
          .appearance_pending
          .set_choice(appearance, name.to_owned());
      }
    }
    self.config.discard_legacy_theme();
    self.config.theme = choice;
    // Custom's unsaved colors stay pending, so leaving it right after an edit still saves them.
    self.reload_theme(window, cx);
    self.schedule_appearance_write(Duration::ZERO, cx);
    cx.notify();
  }

  /// Makes Custom the theme for the appearance of `colors`, with those colors, and saves it after
  /// `delay`. It shows at once when the system has that appearance.
  pub(super) fn use_custom(&mut self, colors: Theme, delay: Duration, cx: &mut Context<Self>) {
    let appearance = colors.appearance;
    let choice = self.config.theme.clone();
    let name = custom_name(appearance);
    self.config.discard_legacy_theme();
    self.config.theme = choice.clone().with(appearance, name);
    self
      .custom_colors
      .insert(appearance, (name.to_owned(), colors.clone()));
    if self.theme.as_ref().map(|theme| theme.appearance) == Some(appearance) {
      self.apply_theme(&colors, cx);
    }
    if choice.name(appearance) != name {
      self
        .appearance_pending
        .set_choice(appearance, name.to_owned());
    }
    self.appearance_pending.set_custom(colors);
    self.schedule_appearance_write(delay, cx);
    cx.notify();
  }

  /// Changes the configured wallpaper in memory and saves it after `delay`. Does nothing without
  /// one.
  fn edit_wallpaper(
    &mut self,
    delay: Duration,
    change: impl FnOnce(&mut Wallpaper),
    cx: &mut Context<Self>,
  ) {
    let Some(wallpaper) = self.config.wallpaper.as_mut() else {
      return;
    };
    change(wallpaper);
    self.wallpaper_changed(delay, cx);
  }

  fn wallpaper_changed(&mut self, delay: Duration, cx: &mut Context<Self>) {
    self.load_wallpaper(cx);
    self.appearance_pending.wallpaper = Some(self.config.wallpaper.clone());
    self.schedule_appearance_write(delay, cx);
    cx.notify();
  }

  /// Changes how see-through the window is: it shows at once, and is saved after `delay`.
  pub(super) fn set_window_look(
    &mut self,
    look: WindowLook,
    delay: Duration,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    self.config.window = look;
    self.apply_window_look(window);
    self.appearance_pending.window = Some(look);
    self.schedule_appearance_write(delay, cx);
    cx.notify();
  }

  /// Turns the graph view on or off, and saves it right away.
  pub(super) fn set_graph_view(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
    self.config.graph_view = on;
    self.appearance_pending.graph_view = Some(on);
    self.schedule_appearance_write(Duration::ZERO, cx);
    self.graph_view_changed(window, cx);
  }

  /// Turns copying what is selected in a terminal on or off, and saves it right away.
  pub(super) fn set_copy_on_select(&mut self, on: bool, cx: &mut Context<Self>) {
    self.config.copy_on_select = on;
    self.appearance_pending.copy_on_select = Some(on);
    self.schedule_appearance_write(Duration::ZERO, cx);
    cx.notify();
  }

  /// Turns looking for updates on its own on or off, and saves it right away.
  pub(super) fn set_check_for_updates(&mut self, on: bool, cx: &mut Context<Self>) {
    self.config.check_for_updates = on;
    self.appearance_pending.check_for_updates = Some(on);
    self.schedule_appearance_write(Duration::ZERO, cx);
    self.watch_updates(cx);
    cx.notify();
  }

  /// Picks which news of a session to tell the person about, and saves it right away.
  pub(super) fn set_notifications(&mut self, on: config::Notifications, cx: &mut Context<Self>) {
    self.config.notifications = on;
    self.appearance_pending.notifications = Some(on);
    self.schedule_appearance_write(Duration::ZERO, cx);
    cx.notify();
  }

  /// Starts new terminals in `folder`, or in the home folder for `None`, and saves it right away.
  pub(super) fn set_new_terminal_folder(
    &mut self,
    folder: Option<PathBuf>,
    cx: &mut Context<Self>,
  ) {
    // A picker still open would set its folder after this.
    self._new_terminal_folder_choose = None;
    self.config.new_terminal_folder = folder.clone();
    self.appearance_pending.new_terminal_folder = Some(folder);
    self.schedule_appearance_write(Duration::ZERO, cx);
    cx.notify();
  }

  /// Opens folders and files in the editor called `name`, or in the first one found for `None`, and
  /// saves it right away.
  pub(super) fn set_editor(&mut self, name: Option<String>, cx: &mut Context<Self>) {
    self.config.editor = name.clone();
    self.appearance_pending.editor = Some(name);
    self.schedule_appearance_write(Duration::ZERO, cx);
    cx.notify();
  }

  /// Asks for the folder new terminals start in. The home folder is saved as no folder, which is
  /// what new terminals use when none is set.
  pub(super) fn choose_new_terminal_folder(&mut self, cx: &mut Context<Self>) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
      files: false,
      directories: true,
      multiple: false,
      prompt: Some("Choose folder".into()),
    });
    self._new_terminal_folder_choose = Some(cx.spawn(async move |this, cx| {
      let Ok(Ok(Some(paths))) = picked.await else {
        return;
      };
      let Some(folder) = paths.into_iter().next() else {
        return;
      };
      let folder = Some(folder).filter(|folder| std::env::home_dir().as_ref() != Some(folder));
      let _ = this.update(cx, |workspace, cx| {
        workspace.set_new_terminal_folder(folder, cx);
      });
    }));
  }

  /// Gives actions new keys: they work at once, and are saved right away. `changes` comes from
  /// `Keymap::changes_for`, so an action that lost its key to another is saved without one.
  pub(super) fn set_keys(&mut self, changes: Vec<(Action, KeySetting)>, cx: &mut Context<Self>) {
    for (action, setting) in changes {
      self.config.keys.set(action, &setting);
      self.appearance_pending.set_key(action, setting);
    }
    // The Settings key is a GPUI binding, so it works in every window.
    crate::menu::bind(&self.config.keys, cx);
    self.schedule_appearance_write(Duration::ZERO, cx);
    cx.notify();
  }

  /// Changes the terminal font: every pane shows it at once, and it is saved after `delay`.
  pub(super) fn set_font(
    &mut self,
    font: FontConfig,
    delay: Duration,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    self.config.font = font.clone();
    // The size picked is the size seen.
    self.font_zoom = 0.0;
    self.show_font(window, cx);
    self.appearance_pending.font = Some(font);
    self.schedule_appearance_write(delay, cx);
    cx.notify();
  }

  /// Draws the rest of the app in `family`, or the system's font for `None`, and saves it right
  /// away.
  pub(super) fn set_ui_font(&mut self, family: Option<String>, cx: &mut Context<Self>) {
    self.config.ui_font = family.clone();
    crate::set_ui_font(&self.config, cx);
    self.appearance_pending.ui_font = Some(family);
    self.schedule_appearance_write(Duration::ZERO, cx);
    cx.notify();
  }

  pub(super) fn set_dim(&mut self, dim: f32, cx: &mut Context<Self>) {
    self.edit_wallpaper(DEBOUNCE, |wallpaper| wallpaper.dim = dim, cx);
  }

  pub(super) fn remove_wallpaper(&mut self, cx: &mut Context<Self>) {
    // An image still being copied would become the wallpaper after this.
    self._appearance_choose = None;
    self.config.wallpaper = None;
    self.wallpaper_changed(Duration::ZERO, cx);
  }

  /// Asks for an image, copies it next to `config.toml` (so the wallpaper survives the original
  /// moving) and makes it the wallpaper, keeping the dim in use.
  pub(super) fn choose_wallpaper(&mut self, cx: &mut Context<Self>) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
      files: true,
      directories: false,
      multiple: false,
      prompt: Some("Choose image".into()),
    });
    self._appearance_choose = Some(cx.spawn(async move |this, cx| {
      let Ok(Ok(Some(paths))) = picked.await else {
        return;
      };
      let Some(source) = paths.into_iter().next() else {
        return;
      };
      let seconds = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
      let copy = config::wallpapers_dir().join(copied_wallpaper_name(&source, seconds));
      let copied = if wallpaper::is_heic(&source) {
        // `image` can't read HEIC, so the copy is a JPEG made from it. The converter starts here,
        // not in the background, so it begins only while this pick is still wanted.
        let copy = copy.with_extension("jpg");
        match wallpaper::start_heic_conversion(&source, &copy) {
          Ok(converting) => {
            cx.background_executor()
              .spawn(async move {
                wallpaper::finish_heic_conversion(converting, &source)?;
                wallpaper::check(&copy).map_err(|error| error.to_string())?;
                Ok(copy)
              })
              .await
          }
          Err(message) => Err(message),
        }
      } else {
        cx.background_executor()
          .spawn(async move {
            wallpaper::check(&source).map_err(|error| error.to_string())?;
            copy_image(&source, &copy).map(|()| copy)
          })
          .await
      };
      let _ = this.update(cx, |workspace, cx| match copied {
        Ok(image) => workspace.use_wallpaper(image, cx),
        Err(message) => {
          workspace.appearance_notice = Some(message.into());
          cx.notify();
        }
      });
    }));
  }

  fn use_wallpaper(&mut self, image: PathBuf, cx: &mut Context<Self>) {
    let kept = self.config.wallpaper.take();
    self.config.wallpaper = Some(Wallpaper {
      image,
      dim: kept.as_ref().map_or(0.0, |wallpaper| wallpaper.dim),
    });
    self.wallpaper_changed(Duration::ZERO, cx);
  }

  /// Writes what is pending after `delay`; a newer change moves the write back, so a drag writes
  /// once, when it stops.
  fn schedule_appearance_write(&mut self, delay: Duration, cx: &mut Context<Self>) {
    self._appearance_debounce = Some(cx.spawn(async move |this, cx| {
      if !delay.is_zero() {
        cx.background_executor().timer(delay).await;
      }
      let _ = this.update(cx, |workspace, cx| workspace.write_appearance(cx));
    }));
  }

  /// Starts writing what is pending, unless a write is under way: that one writes the rest when
  /// it ends, so two writes never overlap and no change is lost.
  fn write_appearance(&mut self, cx: &mut Context<Self>) {
    if self._appearance_write.is_some() || self.appearance_pending.is_empty() {
      return;
    }
    let pending = std::mem::take(&mut self.appearance_pending);
    self.appearance_saving = pending.clone();
    self._appearance_write = Some(cx.spawn(async move |this, cx| {
      let written = cx
        .background_executor()
        .spawn(async move { write(&pending, &config::config_path(), &config::themes_dir()) })
        .await;
      let _ = this.update(cx, |workspace, cx| {
        workspace._appearance_write = None;
        workspace.config_file.saved();
        let saved = std::mem::take(&mut workspace.appearance_saving);
        match written {
          Ok(()) => workspace.appearance_notice = None,
          // The next edit writes it again; retrying here would loop on a file that keeps failing.
          // An edit made during this write is that next one: its own write was left to this one.
          Err(message) => {
            let edited_since = !workspace.appearance_pending.is_empty();
            workspace.appearance_pending.restore(saved);
            workspace.appearance_notice = Some(message.into());
            if !edited_since {
              cx.notify();
              return;
            }
          }
        }
        workspace.write_appearance(cx);
        cx.notify();
      });
    }));
  }
}

/// A theme name as a label: `tokyo_night` is "Tokyo Night".
pub(super) fn theme_label(name: &str) -> String {
  // Names a file name can't spell.
  match name {
    "github_light" => return "GitHub Light".to_string(),
    "rose_pine" => return "Rosé Pine".to_string(),
    _ => {}
  }
  let words: Vec<String> = name
    .split('_')
    .map(|word| {
      let mut letters = word.chars();
      letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
    })
    .collect();
  words.join(" ")
}

/// The opacity slider's value in words.
pub(super) fn opacity_label(opacity: f32) -> String {
  let percent = (opacity * 100.0).round();
  if opacity >= 1.0 {
    "Opaque".to_string()
  } else if percent >= 100.0 {
    ">99%".to_string()
  } else {
    format!("{percent}%")
  }
}

/// What the dim slider's value does to the image, in words.
pub(super) fn dim_label(dim: f32) -> String {
  let percent = (dim.abs() * 100.0).round();
  if percent == 0.0 {
    "None".to_string()
  } else if dim > 0.0 {
    format!("{percent}% darker")
  } else {
    format!("{percent}% lighter")
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn each_role_edits_only_its_own_color() {
    let base = theme::default_theme(theme::Appearance::Dark).theme;
    let color = Rgba {
      r: 9,
      g: 8,
      b: 7,
      a: 255,
    };
    for role in Role::ALL {
      let mut edited = base.clone();
      role.set(&mut edited, color);
      assert_eq!(role.color(&edited), color, "{}", role.label());
      for other in Role::ALL.into_iter().filter(|other| *other != role) {
        assert_eq!(other.color(&edited), other.color(&base), "{}", role.label());
      }
    }
    assert!(
      Role::ALL
        .iter()
        .enumerate()
        .all(|(i, role)| role.index() == i)
    );
  }

  #[test]
  fn a_label_on_the_accent_takes_the_color_that_contrasts() {
    let mut theme = theme::default_theme(theme::Appearance::Dark).theme;
    let gray = |value| Rgba {
      r: value,
      g: value,
      b: value,
      a: 255,
    };
    Role::Accent.set(&mut theme, gray(240));
    assert_eq!(theme.ui.button_primary_text, theme.ui.surface_sunken);
    Role::Accent.set(&mut theme, gray(20));
    assert_eq!(theme.ui.button_primary_text, theme.ui.text);
  }

  #[test]
  fn labels_read_as_words() {
    assert_eq!(theme_label("default_light"), "Default Light");
    assert_eq!(theme_label("github_light"), "GitHub Light");
    assert_eq!(dim_label(0.0), "None");
    assert_eq!(dim_label(0.35), "35% darker");
    assert_eq!(dim_label(-0.2), "20% lighter");
    assert_eq!(opacity_label(1.0), "Opaque");
    assert_eq!(opacity_label(0.999), ">99%");
    assert_eq!(opacity_label(0.6), "60%");
  }
}
