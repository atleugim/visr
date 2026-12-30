//! Writing the settings window's changes: the theme file, `config.toml` and the wallpaper copy.
//! Plain functions over paths, run off the UI thread.

use std::fmt::Display;
use std::path::{Path, PathBuf};

use config::{Action, Config, FontConfig, KeySetting, Notifications, Wallpaper, WindowLook};
use theme::{Appearance, Theme};

/// The one Custom of earlier versions, `themes/custom.toml`. It is still read, as the Custom of its
/// own appearance until that one is saved, and never written.
pub(super) const EARLIER_CUSTOM: &str = "custom";

/// The name the Custom of an appearance is saved under in `themes/`.
pub(super) fn custom_name(appearance: Appearance) -> &'static str {
  match appearance {
    Appearance::Dark => "custom_dark",
    Appearance::Light => "custom_light",
  }
}

/// Changes made in memory that are not in a file yet. Kept together so a slider moved right after
/// a color still writes both.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Pending {
  /// The themes picked for dark and light.
  pub(super) choices: Vec<(Appearance, String)>,
  /// The colors of each Custom as edited, one per appearance at most.
  pub(super) customs: Vec<Theme>,
  /// The wallpaper table as it should be, `Some(None)` for removed.
  pub(super) wallpaper: Option<Option<Wallpaper>>,
  /// How see-through the window should be.
  pub(super) window: Option<WindowLook>,
  /// Whether the graph view should be on.
  pub(super) graph_view: Option<bool>,
  /// Whether selecting text should copy it.
  pub(super) copy_on_select: Option<bool>,
  /// Whether updates should be looked for on its own.
  pub(super) check_for_updates: Option<bool>,
  /// What to tell the person about, as set in the Notifications section.
  pub(super) notifications: Option<Notifications>,
  /// Where new terminals should start, `Some(None)` for the home folder.
  pub(super) new_terminal_folder: Option<Option<PathBuf>>,
  /// The code editor to open things in, `Some(None)` for the first one found.
  pub(super) editor: Option<Option<String>>,
  /// The terminal font as set in the Appearance section.
  pub(super) font: Option<FontConfig>,
  /// The family for the rest of the app, `Some(None)` for the system's.
  pub(super) ui_font: Option<Option<String>>,
  /// Keys set in the Keyboard section, oldest first, one per action.
  pub(super) keys: Vec<(Action, KeySetting)>,
}

impl Pending {
  pub(super) fn is_empty(&self) -> bool {
    *self == Self::default()
  }

  /// Puts the unwritten changes on top of `config` as just read from disk, so a reload never
  /// shows the older file over what the person has done since.
  pub(super) fn overlay_config(&self, config: &mut Config) {
    if !self.choices.is_empty() {
      config.discard_legacy_theme();
      for (appearance, name) in &self.choices {
        config.theme = std::mem::take(&mut config.theme).with(*appearance, name);
      }
    }
    if let Some(wallpaper) = &self.wallpaper {
      config.wallpaper = wallpaper.clone();
    }
    if let Some(look) = self.window {
      config.window = look;
    }
    if let Some(on) = self.graph_view {
      config.graph_view = on;
    }
    if let Some(on) = self.copy_on_select {
      config.copy_on_select = on;
    }
    if let Some(on) = self.check_for_updates {
      config.check_for_updates = on;
    }
    if let Some(on) = self.notifications {
      config.notifications = on;
    }
    if let Some(folder) = &self.new_terminal_folder {
      config.new_terminal_folder = folder.clone();
    }
    if let Some(name) = &self.editor {
      config.editor = name.clone();
    }
    if let Some(font) = &self.font {
      config.font = font.clone();
    }
    if let Some(family) = &self.ui_font {
      config.ui_font = family.clone();
    }
    for (action, setting) in &self.keys {
      config.keys.set(*action, setting);
    }
  }

  /// Stages only the changed appearance, so saving it cannot replace its peer.
  pub(super) fn set_choice(&mut self, appearance: Appearance, name: String) {
    self.choices.retain(|(slot, _)| *slot != appearance);
    self.choices.push((appearance, name));
  }

  /// Notes the colors of the Custom of their appearance, in place of what was pending for it.
  pub(super) fn set_custom(&mut self, colors: Theme) {
    self
      .customs
      .retain(|pending| pending.appearance != colors.appearance);
    self.customs.push(colors);
  }

  /// Notes the key `action` should have, in place of what was pending for it.
  pub(super) fn set_key(&mut self, action: Action, setting: KeySetting) {
    self.keys.retain(|(pending, _)| *pending != action);
    self.keys.push((action, setting));
  }

  /// Takes back changes whose write failed, so the next write retries them. What was edited since
  /// wins.
  pub(super) fn restore(&mut self, failed: Pending) {
    for (appearance, name) in std::mem::replace(&mut self.choices, failed.choices) {
      self.set_choice(appearance, name);
    }
    for colors in std::mem::replace(&mut self.customs, failed.customs) {
      self.set_custom(colors);
    }
    if self.wallpaper.is_none() {
      self.wallpaper = failed.wallpaper;
    }
    if self.window.is_none() {
      self.window = failed.window;
    }
    if self.graph_view.is_none() {
      self.graph_view = failed.graph_view;
    }
    if self.copy_on_select.is_none() {
      self.copy_on_select = failed.copy_on_select;
    }
    if self.check_for_updates.is_none() {
      self.check_for_updates = failed.check_for_updates;
    }
    if self.notifications.is_none() {
      self.notifications = failed.notifications;
    }
    if self.new_terminal_folder.is_none() {
      self.new_terminal_folder = failed.new_terminal_folder;
    }
    if self.editor.is_none() {
      self.editor = failed.editor;
    }
    if self.font.is_none() {
      self.font = failed.font;
    }
    if self.ui_font.is_none() {
      self.ui_font = failed.ui_font;
    }
    let mut keys: Vec<_> = failed
      .keys
      .into_iter()
      .filter(|(action, _)| !self.keys.iter().any(|(edited, _)| edited == action))
      .collect();
    keys.append(&mut self.keys);
    self.keys = keys;
  }

  /// The theme to show for the one called `name`: Custom's unwritten colors when that is Custom and
  /// there are some, else `loaded` from disk.
  pub(super) fn overlay_theme(&self, name: &str, loaded: Theme) -> Theme {
    self
      .customs
      .iter()
      .find(|colors| {
        colors.appearance == loaded.appearance && custom_name(colors.appearance) == name
      })
      .cloned()
      .unwrap_or(loaded)
  }
}

/// Saves `pending`. Each Custom's colors go to its file in `themes/`, the rest to `config.toml`.
/// A Custom file the person wrote by hand is never
/// overwritten: the save fails and says so.
pub(super) fn write(
  pending: &Pending,
  config_path: &Path,
  themes_dir: &Path,
) -> Result<(), String> {
  let mut text = match std::fs::read_to_string(config_path) {
    Ok(text) => text,
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
    Err(error) => return Err(save_failure(config_path, error)),
  };
  let before = text.clone();
  for theme in &pending.customs {
    let name = custom_name(theme.appearance);
    let path = themes_dir.join(format!("{name}.toml"));
    match std::fs::read_to_string(&path) {
      Ok(text) if !theme::is_written_by_visr(&text) => {
        return Err(format!(
          "Couldn't save your custom colors: {} wasn't written by Visr. Rename that file to edit \
         Custom here.",
          path.display()
        ));
      }
      Ok(_) => {}
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
      Err(error) => return Err(save_failure(&path, error)),
    }
  }
  if !pending.choices.is_empty() {
    text = config::set_theme_choices(&text, themes_dir, &pending.choices)
      .map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(wallpaper) = &pending.wallpaper {
    text = config::set_wallpaper(&text, wallpaper.as_ref())
      .map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(look) = &pending.window {
    text = config::set_window(&text, look).map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(on) = pending.graph_view {
    text = config::set_graph_view(&text, on).map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(on) = pending.copy_on_select {
    text =
      config::set_copy_on_select(&text, on).map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(on) = pending.check_for_updates {
    text =
      config::set_check_for_updates(&text, on).map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(on) = &pending.notifications {
    text =
      config::set_notifications(&text, on).map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(folder) = &pending.new_terminal_folder {
    text = config::set_new_terminal_folder(&text, folder.as_deref())
      .map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(name) = &pending.editor {
    text = config::set_editor(&text, name.as_deref())
      .map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(font) = &pending.font {
    text = config::set_font(&text, font).map_err(|error| save_failure(config_path, error))?;
  }
  if let Some(family) = &pending.ui_font {
    text = config::set_ui_font(&text, family.as_deref())
      .map_err(|error| save_failure(config_path, error))?;
  }
  if !pending.keys.is_empty() {
    text =
      config::set_keys(&text, &pending.keys).map_err(|error| save_failure(config_path, error))?;
  }
  // Check every destination and prepare the config before replacing any palette.
  for theme in &pending.customs {
    let name = custom_name(theme.appearance);
    save(
      &themes_dir.join(format!("{name}.toml")),
      &theme::to_toml(theme, name),
    )?;
  }
  if text != before {
    save(config_path, &text)?;
  }
  Ok(())
}

/// The name a chosen image gets in the wallpapers folder: its own name and extension with the
/// time added, so choosing two files with one name keeps both.
pub(super) fn copied_wallpaper_name(source: &Path, unix_seconds: u64) -> String {
  let stem = source
    .file_stem()
    .and_then(|stem| stem.to_str())
    .unwrap_or("wallpaper");
  match source.extension().and_then(|extension| extension.to_str()) {
    Some(extension) => format!("{stem}-{unix_seconds}.{extension}"),
    None => format!("{stem}-{unix_seconds}"),
  }
}

pub(super) fn copy_image(source: &Path, destination: &Path) -> Result<(), String> {
  let copy = || -> std::io::Result<()> {
    if let Some(folder) = destination.parent() {
      std::fs::create_dir_all(folder)?;
    }
    std::fs::copy(source, destination).map(|_| ())
  };
  copy().map_err(|error| save_failure(destination, error))
}

/// Writes `text` to a sibling file and moves it into place (at the target of a symlink), so the config watcher and a theme
/// reload never read half a file.
fn save(path: &Path, text: &str) -> Result<(), String> {
  // A symlinked file (a dotfiles repo) is written through, not replaced by a regular file.
  let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
  let write = || -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
      std::fs::create_dir_all(folder)?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    std::fs::write(&temporary, text)?;
    std::fs::rename(&temporary, path)
  };
  write().map_err(|error| save_failure(path, error))
}

fn save_failure(file: &Path, why: impl Display) -> String {
  format!(
    "Couldn't save {}: {}.",
    file.display(),
    why.to_string().trim_end()
  )
}

#[cfg(test)]
mod tests {
  use config::{Config, ThemeChoice};
  use theme::Rgba;

  use super::super::appearance::Role;
  use super::*;

  fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("visr-appearance-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("make the temp folder");
    dir
  }

  fn gruvbox() -> ThemeChoice {
    ThemeChoice::default().with(Appearance::Dark, "gruvbox")
  }

  fn edited_theme() -> Theme {
    let mut theme = theme::default_theme(theme::Appearance::Dark).theme;
    Role::Text.set(
      &mut theme,
      Rgba {
        r: 1,
        g: 2,
        b: 3,
        a: 255,
      },
    );
    theme
  }

  #[test]
  fn editing_again_rewrites_the_one_custom_theme() {
    let dir = temp_dir("write-rewrites-custom");
    let (config, themes) = (dir.join("config.toml"), dir.join("themes"));
    std::fs::create_dir_all(&themes).expect("folder");
    let earlier = format!("{}\n[meta]\nname = \"custom\"\n", theme::VISR_HEADER);
    std::fs::write(themes.join("custom_dark.toml"), earlier).expect("write");
    let pending = Pending {
      customs: vec![edited_theme()],
      ..Pending::default()
    };
    write(&pending, &config, &themes).expect("saves");
    let file = std::fs::read_to_string(themes.join("custom_dark.toml")).expect("theme file");
    assert_eq!(theme::parse(&file).expect("parses").theme, edited_theme());
    assert!(!themes.join("custom_2.toml").exists());
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn notifications_are_written_and_survive_a_failed_write() {
    let dir = temp_dir("write-notifications");
    let (config, themes) = (dir.join("config.toml"), dir.join("themes"));
    let quiet = Notifications {
      done: false,
      ..Notifications::default()
    };
    let failed = Pending {
      notifications: Some(quiet),
      ..Pending::default()
    };
    write(&failed, &config, &themes).expect("saves");
    assert_eq!(Config::load(&config).expect("loads").notifications, quiet);
    let mut loaded = Config::defaults();
    failed.overlay_config(&mut loaded);
    assert_eq!(loaded.notifications, quiet);

    let mut pending = Pending::default();
    pending.restore(failed.clone());
    assert_eq!(pending.notifications, Some(quiet));
    let mut newer = Pending {
      notifications: Some(Notifications::default()),
      ..Pending::default()
    };
    newer.restore(failed);
    assert_eq!(newer.notifications, Some(Notifications::default()));
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn copy_on_select_is_written_reset_and_survives_a_failed_write() {
    let dir = temp_dir("write-copy-on-select");
    let (config, themes) = (dir.join("config.toml"), dir.join("themes"));
    let turned = |on| Pending {
      copy_on_select: Some(on),
      ..Pending::default()
    };
    write(&turned(true), &config, &themes).expect("saves");
    let mut loaded = Config::load(&config).expect("loads");
    assert!(loaded.copy_on_select);
    turned(false).overlay_config(&mut loaded);
    assert!(!loaded.copy_on_select);
    write(&turned(false), &config, &themes).expect("saves");
    let text = std::fs::read_to_string(&config).expect("config file");
    assert!(!text.contains("copy_on_select"));

    let mut pending = Pending::default();
    pending.restore(turned(true));
    assert_eq!(pending.copy_on_select, Some(true));
    let mut newer = turned(false);
    newer.restore(turned(true));
    assert_eq!(newer.copy_on_select, Some(false));
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn leaving_custom_right_after_an_edit_still_saves_it() {
    let dir = temp_dir("write-leave-custom");
    let (config, themes) = (dir.join("config.toml"), dir.join("themes"));
    let pending = Pending {
      choices: vec![(Appearance::Dark, "gruvbox".into())],
      customs: vec![edited_theme()],
      ..Pending::default()
    };
    write(&pending, &config, &themes).expect("saves");
    let file = std::fs::read_to_string(themes.join("custom_dark.toml")).expect("theme file");
    assert_eq!(theme::parse(&file).expect("parses").theme, edited_theme());
    let loaded = Config::load(&config).expect("loads");
    assert_eq!(loaded.theme, gruvbox());
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn a_reload_keeps_what_is_not_written_yet() {
    let mut loaded = Config::defaults();
    let wallpaper = Wallpaper {
      image: PathBuf::from("/a.jpg"),
      dim: 0.5,
    };
    loaded.wallpaper = Some(wallpaper.clone());
    let none = Pending::default();
    let mut config = loaded.clone();
    none.overlay_config(&mut config);
    assert_eq!(config, loaded);

    let edited = Wallpaper {
      dim: 0.9,
      ..wallpaper
    };
    let pending = Pending {
      choices: vec![(Appearance::Dark, "gruvbox".into())],
      wallpaper: Some(Some(edited.clone())),
      ..Pending::default()
    };
    pending.overlay_config(&mut config);
    assert_eq!(config.theme, gruvbox());
    assert_eq!(config.wallpaper, Some(edited));
    let removed = Pending {
      wallpaper: Some(None),
      ..Pending::default()
    };
    removed.overlay_config(&mut config);
    assert_eq!(config.wallpaper, None);

    let disk = theme::default_theme(Appearance::Dark).theme;
    let custom = custom_name(Appearance::Dark);
    assert_eq!(none.overlay_theme(custom, disk.clone()), disk);
    let pending = Pending {
      customs: vec![edited_theme()],
      ..Pending::default()
    };
    assert_eq!(pending.overlay_theme(custom, disk.clone()), edited_theme());
    assert_eq!(
      pending.overlay_theme(custom_name(Appearance::Light), disk.clone()),
      disk
    );
  }

  #[test]
  fn pending_custom_cannot_replace_the_other_appearances_fallback() {
    let pending = Pending {
      customs: vec![edited_theme()],
      ..Pending::default()
    };
    let light = theme::default_theme(Appearance::Light).theme;
    assert_eq!(
      pending.overlay_theme(custom_name(Appearance::Dark), light.clone()),
      light
    );
  }

  #[test]
  fn an_unreadable_custom_prevents_writing_either_palette() {
    let dir = temp_dir("invalid-custom-bytes");
    let themes = dir.join("themes");
    std::fs::create_dir_all(&themes).expect("theme folder");
    let invalid = themes.join("custom_light.toml");
    std::fs::write(&invalid, [0xff]).expect("invalid UTF-8");
    let pending = Pending {
      customs: vec![
        edited_theme(),
        theme::default_theme(Appearance::Light).theme,
      ],
      ..Pending::default()
    };
    let result = write(&pending, &dir.join("config.toml"), &themes);
    let light = std::fs::read(&invalid).expect("file kept");
    let dark_exists = themes.join("custom_dark.toml").exists();
    std::fs::remove_dir_all(&dir).expect("cleanup");
    assert!(result.is_err());
    assert_eq!(light, [0xff]);
    assert!(!dark_exists);
  }

  #[test]
  fn copied_wallpaper_name_keeps_the_extension() {
    assert_eq!(
      copied_wallpaper_name(Path::new("/x/Sea View.JPG"), 1700000000),
      "Sea View-1700000000.JPG"
    );
    assert_eq!(copied_wallpaper_name(Path::new("/x/noext"), 5), "noext-5");
  }

  #[test]
  fn each_appearance_has_its_own_custom() {
    let dir = temp_dir("write-custom");
    let (config, themes) = (dir.join("config.toml"), dir.join("themes"));
    std::fs::write(&config, "# my settings\n[font]\nsize = 13.0\n").expect("write");
    let light = theme::default_theme(Appearance::Light).theme;
    let choice = ThemeChoice {
      dark: custom_name(Appearance::Dark).into(),
      light: custom_name(Appearance::Light).into(),
    };
    let pending = Pending {
      choices: vec![
        (Appearance::Dark, choice.dark.clone()),
        (Appearance::Light, choice.light.clone()),
      ],
      customs: vec![edited_theme(), light.clone()],
      ..Pending::default()
    };
    write(&pending, &config, &themes).expect("saves");
    let file = std::fs::read_to_string(themes.join("custom_dark.toml")).expect("theme file");
    assert!(theme::is_written_by_visr(&file));
    assert_eq!(theme::parse(&file).expect("parses").theme, edited_theme());
    let file = std::fs::read_to_string(themes.join("custom_light.toml")).expect("theme file");
    assert_eq!(theme::parse(&file).expect("parses").theme, light);
    let text = std::fs::read_to_string(&config).expect("config");
    assert!(
      text.contains("# my settings\n[font]\nsize = 13.0\n"),
      "{text}"
    );
    assert_eq!(Config::load(&config).expect("loads").theme, choice);

    // The Customs are in use now: their files are written again and `config.toml` stays as it is.
    write(&pending, &config, &themes).expect("saves");
    assert_eq!(std::fs::read_to_string(&config).expect("config"), text);
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn a_hand_written_custom_theme_is_never_overwritten() {
    let dir = temp_dir("write-hand-written");
    let (config, themes) = (dir.join("config.toml"), dir.join("themes"));
    std::fs::create_dir_all(&themes).expect("folder");
    std::fs::write(themes.join("custom_dark.toml"), "# mine\n").expect("write");
    let pending = Pending {
      customs: vec![edited_theme()],
      ..Pending::default()
    };
    let error = write(&pending, &config, &themes).expect_err("not Visr's file");
    assert!(error.contains("wasn't written by Visr"), "{error}");
    assert_eq!(
      std::fs::read_to_string(themes.join("custom_dark.toml")).expect("kept"),
      "# mine\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn the_wallpaper_is_saved_without_touching_the_rest_of_the_file() {
    let dir = temp_dir("write-wallpaper");
    let config = dir.join("config.toml");
    std::fs::write(&config, "theme = \"gruvbox\" # warm\n").expect("write");
    let wallpaper = Wallpaper {
      image: dir.join("sea.jpg"),
      dim: 0.25,
    };
    let pending = Pending {
      wallpaper: Some(Some(wallpaper.clone())),
      ..Pending::default()
    };
    write(&pending, &config, &dir.join("themes")).expect("saves");
    let text = std::fs::read_to_string(&config).expect("config");
    assert!(text.starts_with("theme = \"gruvbox\" # warm\n"), "{text}");
    let loaded = Config::load(&config).expect("loads").wallpaper;
    assert_eq!(loaded, Some(wallpaper));
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn the_window_look_is_saved_and_read_back() {
    let dir = temp_dir("write-window");
    let config = dir.join("config.toml");
    std::fs::write(&config, "theme = \"gruvbox\" # warm\n").expect("write");
    let look = WindowLook {
      opacity: Some(0.65),
      blur: true,
    };
    let pending = Pending {
      window: Some(look),
      ..Pending::default()
    };
    write(&pending, &config, &dir.join("themes")).expect("saves");
    let text = std::fs::read_to_string(&config).expect("config");
    assert!(text.starts_with("theme = \"gruvbox\" # warm\n"), "{text}");
    assert_eq!(Config::load(&config).expect("loads").window, look);
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn keys_are_saved_and_a_reload_keeps_the_unsaved_ones() {
    let dir = temp_dir("write-keys");
    let config = dir.join("config.toml");
    let press = config::KeyPress {
      key: "y".into(),
      ctrl: true,
      alt: true,
      shift: false,
      platform: false,
    };
    let mut pending = Pending::default();
    pending.set_key(Action::NewTab, KeySetting::Key(press.clone()));
    pending.set_key(Action::SplitRight, KeySetting::Unbound);
    write(&pending, &config, &dir.join("themes")).expect("saves");
    let keys = Config::load(&config).expect("loads").keys;
    assert_eq!(keys.binding(Action::NewTab), Some(&press));
    assert_eq!(keys.binding(Action::SplitRight), None);
    let mut reloaded = Config::defaults();
    pending.overlay_config(&mut reloaded);
    for (_, action) in config::ACTIONS {
      assert_eq!(reloaded.keys.binding(action), keys.binding(action));
    }
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn a_failed_key_write_comes_back_behind_newer_edits() {
    let mut pending = Pending::default();
    pending.set_key(Action::NewTab, KeySetting::Unbound);
    let mut failed = Pending::default();
    failed.set_key(Action::NewTab, KeySetting::Default);
    failed.set_key(Action::CloseTab, KeySetting::Unbound);
    pending.restore(failed);
    assert_eq!(
      pending.keys,
      vec![
        (Action::CloseTab, KeySetting::Unbound),
        (Action::NewTab, KeySetting::Unbound),
      ]
    );
  }

  #[test]
  fn a_failed_write_comes_back_without_overwriting_newer_edits() {
    let wallpaper = |dim| Wallpaper {
      image: PathBuf::from("/a.jpg"),
      dim,
    };
    let failed = Pending {
      customs: vec![edited_theme()],
      wallpaper: Some(Some(wallpaper(0.1))),
      ..Pending::default()
    };
    let mut pending = Pending::default();
    pending.restore(failed.clone());
    assert_eq!(pending, failed);

    // A theme picked since keeps it, the failed colors are still saved, and a newer wallpaper
    // beats the failed one.
    let mut pending = Pending {
      choices: vec![(Appearance::Dark, "gruvbox".into())],
      wallpaper: Some(Some(wallpaper(0.9))),
      ..Pending::default()
    };
    pending.restore(failed);
    assert_eq!(pending.customs, vec![edited_theme()]);
    assert_eq!(pending.choices, vec![(Appearance::Dark, "gruvbox".into())]);
    assert_eq!(pending.wallpaper, Some(Some(wallpaper(0.9))));
  }

  #[cfg(unix)]
  #[test]
  fn saving_writes_through_a_symlink() {
    let dir = temp_dir("save-symlink");
    let target = dir.join("dotfiles-config.toml");
    let link = dir.join("config.toml");
    std::fs::write(&target, "old").expect("write");
    std::os::unix::fs::symlink(&target, &link).expect("link");
    save(&link, "new").expect("saves");
    assert!(
      std::fs::symlink_metadata(&link)
        .expect("meta")
        .file_type()
        .is_symlink()
    );
    assert_eq!(std::fs::read_to_string(&target).expect("target"), "new");
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[test]
  fn a_failed_save_says_which_file_and_why() {
    let message = save_failure(
      Path::new("/a/config.toml"),
      "Permission denied (os error 13)",
    );
    assert_eq!(
      message,
      "Couldn't save /a/config.toml: Permission denied (os error 13)."
    );
    let dir = temp_dir("write-fails");
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, "").expect("write");
    let error = save(&blocker.join("config.toml"), "x").expect_err("a file is not a folder");
    assert!(error.starts_with("Couldn't save "), "{error}");
    let _ = std::fs::remove_dir_all(&dir);
  }
}
