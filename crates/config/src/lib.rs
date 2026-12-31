//! The user's font, theme choice and keys: built-in defaults with an optional TOML file on top, so
//! the same file gives the same app on every machine.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use theme::{Appearance, Theme};
use toml::{Table, Value};

mod edit;

pub use edit::{
  set_check_for_updates, set_copy_on_select, set_editor, set_font, set_graph_view, set_keys,
  set_new_terminal_folder, set_notifications, set_theme_choices, set_ui_font, set_wallpaper,
  set_window,
};

const COMMON_DEFAULTS: &str = include_str!("../defaults/common.toml");
#[cfg(target_os = "macos")]
const PLATFORM_DEFAULTS: &str = include_str!("../defaults/macos.toml");
#[cfg(not(target_os = "macos"))]
const PLATFORM_DEFAULTS: &str = include_str!("../defaults/other.toml");

/// Why a config could not be loaded, as a message ready to show to the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(String);

impl fmt::Display for ConfigError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.0)
  }
}

impl std::error::Error for ConfigError {}

/// The settings Visr runs with: font, which theme to use and keybindings.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
  /// The terminals' font.
  pub font: FontConfig,
  /// The family the rest of the app is drawn in, from `ui_font`. `None` uses the system's.
  pub ui_font: Option<String>,
  pub theme: ThemeChoice,
  /// The legacy name and warning, retained so Reload theme can retry it.
  unresolved_theme: Option<(String, String)>,
  pub keys: Keymap,
  /// The image drawn behind the window, when `config.toml` has a `[wallpaper]` table.
  pub wallpaper: Option<Wallpaper>,
  /// How see-through the window is, from the `[window]` table.
  pub window: WindowLook,
  /// Whether sessions and their subagents can be seen as a graph, from `graph_view`. Without it
  /// subagents are listed in the sidebar.
  pub graph_view: bool,
  /// Whether selecting text in a terminal copies it, from `copy_on_select`.
  pub copy_on_select: bool,
  /// Whether Visr looks for newer versions of itself and of herdr-core on its own, from
  /// `check_for_updates`.
  pub check_for_updates: bool,
  /// What Visr tells the person about, from the `[notifications]` table.
  pub notifications: Notifications,
  /// Where a terminal starts when nothing else says so, from `new_terminal_folder`. `None` is the
  /// home folder.
  pub new_terminal_folder: Option<PathBuf>,
  /// The name of the code editor that opens folders and files, from `editor`. `None` is the first
  /// one found.
  pub editor: Option<String>,
  /// What was left out of the file, ready to show to the person. Empty when all of it applied.
  pub messages: Vec<String>,
}

/// The name of the theme for each system appearance. Visr always follows the system between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeChoice {
  pub dark: String,
  pub light: String,
}

impl Default for ThemeChoice {
  fn default() -> Self {
    Self {
      dark: default_name(Appearance::Dark).to_string(),
      light: default_name(Appearance::Light).to_string(),
    }
  }
}

impl ThemeChoice {
  /// The theme to use while the system is `appearance`.
  pub fn name(&self, appearance: Appearance) -> &str {
    match appearance {
      Appearance::Dark => &self.dark,
      Appearance::Light => &self.light,
    }
  }

  /// The same choice with `name` for `appearance`.
  pub fn with(mut self, appearance: Appearance, name: &str) -> Self {
    match appearance {
      Appearance::Dark => self.dark = name.to_string(),
      Appearance::Light => self.light = name.to_string(),
    }
    self
  }
}

/// The built-in theme an appearance starts with.
pub fn default_name(appearance: Appearance) -> &'static str {
  match appearance {
    Appearance::Dark => "default",
    Appearance::Light => "default_light",
  }
}

/// The sizes the terminal font can be given from inside the app, in logical pixels.
pub const FONT_SIZE_RANGE: RangeInclusive<f32> = 8.0..=32.0;

/// The font size and line height `config.toml` can set, wider than what the app offers. Beyond it a
/// terminal would have far too many cells, or hardly any.
const FONT_FILE_RANGE: RangeInclusive<f32> = 4.0..=256.0;

/// How opaque the terminals' background can be. Any lower and the text of the default themes gets
/// too close to what is behind the window, such as a white page behind a dark theme.
pub const OPACITY_RANGE: RangeInclusive<f32> = 0.6..=1.0;

/// How much a wallpaper can be lightened (below 0) or darkened (above 0). Any more and there is
/// little left of the image.
pub const DIM_RANGE: RangeInclusive<f32> = -0.6..=0.6;

/// The terminal font. Sizes are in logical pixels.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FontConfig {
  pub family: String,
  pub size: f32,
  pub line_height: f32,
  /// How heavy the regular text is. Bold text is drawn heavier than it.
  #[serde(default)]
  pub weight: Weight,
}

impl FontConfig {
  /// The same font `pixels` bigger, or smaller when negative, with its lines in proportion. It
  /// stops at `FONT_SIZE_RANGE`, or at its own size when `config.toml` sets one beyond that.
  pub fn resized(&self, pixels: f32) -> Self {
    let smallest = FONT_SIZE_RANGE.start().min(self.size);
    let biggest = FONT_SIZE_RANGE.end().max(self.size);
    let size = (self.size + pixels).clamp(smallest, biggest);
    if size == self.size {
      return self.clone();
    }
    Self {
      size,
      line_height: (self.line_height * size / self.size).round().max(1.0),
      ..self.clone()
    }
  }
}

/// A font's weight, by the names font menus use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
  Thin,
  ExtraLight,
  Light,
  #[default]
  Regular,
  Medium,
  Semibold,
  Bold,
  ExtraBold,
  Black,
}

impl Weight {
  /// Every weight, from the lightest.
  pub const ALL: [Weight; 9] = [
    Weight::Thin,
    Weight::ExtraLight,
    Weight::Light,
    Weight::Regular,
    Weight::Medium,
    Weight::Semibold,
    Weight::Bold,
    Weight::ExtraBold,
    Weight::Black,
  ];

  /// The weight on the usual 100 to 900 scale.
  pub fn value(self) -> f32 {
    match self {
      Weight::Thin => 100.0,
      Weight::ExtraLight => 200.0,
      Weight::Light => 300.0,
      Weight::Regular => 400.0,
      Weight::Medium => 500.0,
      Weight::Semibold => 600.0,
      Weight::Bold => 700.0,
      Weight::ExtraBold => 800.0,
      Weight::Black => 900.0,
    }
  }

  /// The weight as written in `config.toml`, as in `extra_light`.
  pub fn name(self) -> &'static str {
    match self {
      Weight::Thin => "thin",
      Weight::ExtraLight => "extra_light",
      Weight::Light => "light",
      Weight::Regular => "regular",
      Weight::Medium => "medium",
      Weight::Semibold => "semibold",
      Weight::Bold => "bold",
      Weight::ExtraBold => "extra_bold",
      Weight::Black => "black",
    }
  }
}

/// The wallpaper drawn behind the terminals, lighter or darker by `dim`, which is in [`DIM_RANGE`].
#[derive(Debug, Clone, PartialEq)]
pub struct Wallpaper {
  pub image: PathBuf,
  pub dim: f32,
}

/// How see-through the window is. `opacity` is the terminals', in [`OPACITY_RANGE`], and the
/// sidebar is always more opaque than them. `None` keeps the window opaque, and over a wallpaper
/// keeps the terminals' usual glass. `blur` blurs what shows through.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WindowLook {
  pub opacity: Option<f32>,
  pub blur: bool,
}

impl WindowLook {
  /// The terminals' opacity while the window is see-through. `None` for an opaque window, which
  /// `opacity = 1` is as much as a missing `opacity`.
  pub fn see_through(&self) -> Option<f32> {
    self.opacity.filter(|opacity| *opacity < 1.0)
  }
}

/// The sound a notification makes. Each stands for one that comes with macOS and one that comes
/// with Windows, so a config file works on both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
  None,
  #[default]
  Chime,
  Ping,
  Pop,
  Soft,
  Fanfare,
}

impl Sound {
  /// Every choice, in the order the settings window lists them.
  pub const ALL: [Sound; 6] = [
    Sound::None,
    Sound::Chime,
    Sound::Ping,
    Sound::Pop,
    Sound::Soft,
    Sound::Fanfare,
  ];

  /// The sound's name in the config file.
  pub fn name(self) -> &'static str {
    match self {
      Sound::None => "none",
      Sound::Chime => "chime",
      Sound::Ping => "ping",
      Sound::Pop => "pop",
      Sound::Soft => "soft",
      Sound::Fanfare => "fanfare",
    }
  }
}

/// Which news of a session Visr tells the person about, and how it sounds. All of it is on by
/// default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notifications {
  /// It is blocked or in error.
  pub needs_you: bool,
  /// It finished its turn.
  pub done: bool,
  pub sound: Sound,
}

impl Default for Notifications {
  fn default() -> Self {
    Self {
      needs_you: true,
      done: true,
      sound: Sound::default(),
    }
  }
}

/// The `[notifications]` table as written; a missing key is on.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNotifications {
  needs_you: Option<bool>,
  done: Option<bool>,
  sound: Option<Sound>,
}

/// The `[window]` table as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWindow {
  opacity: Option<f32>,
  blur: Option<bool>,
}

/// The `[wallpaper]` table as written; missing keys take the defaults in `Config::parse`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWallpaper {
  image: PathBuf,
  dim: Option<f32>,
}

/// The `[theme]` table as written; a missing key is the default.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawThemes {
  dark: Option<String>,
  light: Option<String>,
}

/// The merged TOML as read, before bindings are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
  font: FontConfig,
  ui_font: Option<String>,
  theme: Option<RawThemes>,
  keys: BTreeMap<String, String>,
  wallpaper: Option<RawWallpaper>,
  window: Option<RawWindow>,
  graph_view: Option<bool>,
  copy_on_select: Option<bool>,
  check_for_updates: Option<bool>,
  notifications: Option<RawNotifications>,
  new_terminal_folder: Option<PathBuf>,
  editor: Option<String>,
}

impl Config {
  /// The built-in defaults for this platform.
  pub fn defaults() -> Self {
    Self::parse("").expect("the built-in defaults are valid")
  }

  /// The defaults with the user's TOML on top.
  fn parse(user: &str) -> Result<Self, ConfigError> {
    let mut user_table = parse_table(user)?;
    // One theme, as earlier versions wrote it, is `load`'s to place: which appearance it is for is
    // in the theme's own file.
    if user_table.get("theme").is_some_and(Value::is_str) {
      user_table.remove("theme");
    }
    // Removed before the merge so a value of any type can't fail the parse, and noted for the
    // message.
    let quit_ignored = match user_table.get_mut("keys").and_then(Value::as_table_mut) {
      Some(keys) => keys.remove("quit").is_some(),
      None => false,
    };
    let user_keys: Vec<String> = user_table
      .get("keys")
      .and_then(Value::as_table)
      .map(|keys| keys.keys().cloned().collect())
      .unwrap_or_default();
    let platform_table = parse_table(PLATFORM_DEFAULTS)?;
    let platform_keys = platform_table
      .get("keys")
      .and_then(Value::as_table)
      .expect("the platform defaults have keys");
    let mut merged = parse_table(COMMON_DEFAULTS)?;
    merge(&mut merged, platform_table.clone());
    merge(&mut merged, user_table);
    let raw: RawConfig = Value::Table(merged)
      .try_into()
      .map_err(|error| ConfigError(error.to_string()))?;
    let (keys, mut messages) =
      Keymap::from_names(&raw.keys, &user_keys, quit_ignored, platform_keys)?;
    let mut font = raw.font;
    font.size = drawable("size", font.size, |default| default.size, &mut messages);
    font.line_height = drawable(
      "line_height",
      font.line_height,
      |default| default.line_height,
      &mut messages,
    );
    let wallpaper = raw.wallpaper.map(|raw| {
      // NaN is valid TOML and survives `clamp`, so it is replaced first.
      let dim = raw.dim.filter(|dim| !dim.is_nan()).unwrap_or(0.0);
      let (lightest, darkest) = DIM_RANGE.into_inner();
      let clamped = dim.clamp(lightest, darkest);
      if raw.dim.is_some_and(f32::is_nan) || clamped != dim {
        messages.push(format!(
          "wallpaper.dim must be between {lightest} and {darkest}; using {clamped}"
        ));
      }
      Wallpaper {
        image: raw.image,
        dim: clamped,
      }
    });
    let window = raw.window.map_or_else(WindowLook::default, |raw| {
      // NaN is valid TOML and survives `clamp`, so it is dropped first.
      let opacity = raw.opacity.filter(|opacity| !opacity.is_nan());
      let (lowest, highest) = OPACITY_RANGE.into_inner();
      let clamped = opacity.map(|opacity| opacity.clamp(lowest, highest));
      if raw.opacity.is_some_and(f32::is_nan) || clamped != opacity {
        let using = clamped.map_or("an opaque window".to_string(), |value| value.to_string());
        messages.push(format!(
          "window.opacity must be between {lowest} and {highest}; using {using}"
        ));
      }
      WindowLook {
        opacity: clamped,
        blur: raw.blur.unwrap_or(false),
      }
    });
    let notifications = raw
      .notifications
      .map_or_else(Notifications::default, |raw| Notifications {
        needs_you: raw.needs_you.unwrap_or(true),
        done: raw.done.unwrap_or(true),
        sound: raw.sound.unwrap_or_default(),
      });
    let mut theme = ThemeChoice::default();
    if let Some(raw) = raw.theme {
      theme.dark = raw.dark.unwrap_or(theme.dark);
      theme.light = raw.light.unwrap_or(theme.light);
    }
    Ok(Self {
      font,
      ui_font: raw.ui_font.filter(|family| !family.is_empty()),
      theme,
      unresolved_theme: None,
      keys,
      wallpaper,
      window,
      graph_view: raw.graph_view.unwrap_or(true),
      copy_on_select: raw.copy_on_select.unwrap_or(false),
      check_for_updates: raw.check_for_updates.unwrap_or(true),
      notifications,
      new_terminal_folder: raw
        .new_terminal_folder
        .filter(|folder| !folder.as_os_str().is_empty()),
      editor: raw.editor.filter(|name| !name.is_empty()),
      messages,
    })
  }

  /// A missing file is fine: the defaults apply.
  pub fn load(path: &Path) -> Result<Self, ConfigError> {
    match std::fs::read_to_string(path) {
      Ok(text) => Self::parse(&text).map(|mut config| {
        if let (Some(wallpaper), Some(folder)) = (&mut config.wallpaper, path.parent()) {
          // A relative image path is read from the config's own folder, so the file moves with it.
          wallpaper.image = folder.join(expand_home(&wallpaper.image, std::env::home_dir()));
        }
        if let (Some(start), Some(folder)) = (&mut config.new_terminal_folder, path.parent()) {
          *start = folder.join(expand_home(start, std::env::home_dir()));
        }
        for message in &mut config.messages {
          *message = format!("In {}, {message}", path.display());
        }
        if let Some(name) = single_theme(&text) {
          config.use_single_theme(&name, &path.with_file_name("themes"));
        }
        config
      }),
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::defaults()),
      Err(error) => Err(ConfigError(format!("{}: {error}", path.display()))),
    }
  }

  /// Uses the one theme an earlier version's file names for its own appearance, with the default
  /// for the other. One that can't be used leaves both defaults and a message.
  fn use_single_theme(&mut self, name: &str, themes_dir: &Path) {
    match LoadedTheme::find(name, themes_dir) {
      Ok(loaded) => self.theme = ThemeChoice::default().with(loaded.theme.appearance, name),
      Err(message) => {
        self.messages.push(message.clone());
        self.unresolved_theme = Some((name.to_owned(), message));
      }
    }
  }

  /// Retries a legacy file that could not be placed in either appearance on load.
  pub fn retry_legacy_theme(&mut self, themes_dir: &Path) -> bool {
    let Some((name, message)) = self.unresolved_theme.take() else {
      return false;
    };
    self.messages.retain(|entry| entry != &message);
    self.use_single_theme(&name, themes_dir);
    self.unresolved_theme.is_none()
  }

  /// An explicit selection supersedes any missing legacy theme.
  pub fn discard_legacy_theme(&mut self) {
    if let Some((_, message)) = self.unresolved_theme.take() {
      self.messages.retain(|entry| entry != &message);
    }
  }
}

/// A `[font]` measure the terminals can be drawn with: `written`, or the closest one there is, with
/// a message. NaN is valid TOML and survives `clamp`, so it gives way to the default.
fn drawable(
  key: &str,
  written: f32,
  default: fn(&FontConfig) -> f32,
  messages: &mut Vec<String>,
) -> f32 {
  let (least, most) = FONT_FILE_RANGE.into_inner();
  let using = if written.is_nan() {
    default(&Config::defaults().font)
  } else {
    written.clamp(least, most)
  };
  if using != written {
    messages.push(format!(
      "font.{key} must be between {least} and {most}; using {using}"
    ));
  }
  using
}

/// The theme of a file that names only one, as in `theme = "nord"`.
fn single_theme(text: &str) -> Option<String> {
  let table = parse_table(text).ok()?;
  Some(table.get("theme")?.as_str()?.to_string())
}

/// `path` with a leading `~` replaced by the home folder, as a shell would read it.
fn expand_home(path: &Path, home: Option<PathBuf>) -> PathBuf {
  match (path.strip_prefix("~"), home) {
    (Ok(rest), Some(home)) => home.join(rest),
    _ => path.to_path_buf(),
  }
}

/// `VISR_CONFIG`, else `~/.config/visr/config.toml`, or `%APPDATA%\visr\config.toml` on Windows.
pub fn config_path() -> PathBuf {
  if let Some(path) = std::env::var_os("VISR_CONFIG") {
    return path.into();
  }
  let base = if cfg!(windows) {
    std::env::var_os("APPDATA").map(PathBuf::from)
  } else {
    std::env::home_dir().map(|home| home.join(".config"))
  };
  base.unwrap_or_default().join("visr").join("config.toml")
}

/// The folder of the user's themes: `themes/` next to the config file.
pub fn themes_dir() -> PathBuf {
  config_path().with_file_name("themes")
}

/// The folder of the user's wallpaper copies: `wallpapers/` next to the config file.
pub fn wallpapers_dir() -> PathBuf {
  config_path().with_file_name("wallpapers")
}

/// Every theme name the person can pick: the built-ins plus the `*.toml` files in `themes_dir`,
/// sorted and without repeats. A folder that can't be read adds nothing.
pub fn theme_names(themes_dir: &Path) -> Vec<String> {
  let mut names: Vec<String> = theme::builtin_names()
    .iter()
    .map(|name| (*name).to_owned())
    .collect();
  let files = std::fs::read_dir(themes_dir)
    .into_iter()
    .flatten()
    .flatten();
  names.extend(files.filter_map(|entry| {
    let path = entry.path();
    if path.extension()? != "toml" {
      return None;
    }
    path.file_stem()?.to_str().map(str::to_owned)
  }));
  names.sort();
  names.dedup();
  names
}

/// A theme ready to draw with, and what the person should be told about how it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTheme {
  pub theme: Theme,
  /// One entry per problem, in full sentences, some with a detail line after them. Empty when
  /// the theme loaded cleanly.
  pub messages: Vec<String>,
}

impl LoadedTheme {
  /// Reads the theme `choice` has for the `system` appearance. One that is missing, can't be parsed
  /// or is made for the other appearance gives the default and a message. Reads a file, so keep it
  /// off the render path.
  pub fn load(choice: &ThemeChoice, system: Appearance, themes_dir: &Path) -> Self {
    let name = choice.name(system);
    let found = Self::find(name, themes_dir).and_then(|loaded| {
      if loaded.theme.appearance == system {
        return Ok(loaded);
      }
      let (is, slot) = match system {
        Appearance::Dark => ("light", "dark"),
        Appearance::Light => ("dark", "light"),
      };
      Err(format!(
        "`{name}` is a {is} theme, so it can't be the {slot} one. Using the default theme."
      ))
    });
    found.unwrap_or_else(|message| {
      let source = format!("the built-in theme `{}`", default_name(system));
      let mut loaded = Self::from_parsed(theme::default_theme(system), &source);
      loaded.messages.insert(0, message);
      loaded
    })
  }

  /// Reads the theme called `name`: from `themes_dir` first, then among the built-ins. The error
  /// is a message that says why there is none.
  pub fn find(name: &str, themes_dir: &Path) -> Result<Self, String> {
    let missing = || {
      format!(
        "There is no theme called `{name}`: add it to {} or pick a built-in one. \
         Using the default theme.",
        themes_dir.display()
      )
    };
    let is_unusable_name = name.is_empty() || name.contains(['/', '\\']) || name.contains("..");
    if is_unusable_name {
      return Err(missing());
    }
    let path = themes_dir.join(format!("{name}.toml"));
    match std::fs::read_to_string(&path) {
      Ok(text) => match theme::parse(&text) {
        Ok(parsed) => Ok(Self::from_parsed(parsed, &path.display().to_string())),
        Err(error) => Err(format!(
          "The theme file {} is not valid TOML. Using the default theme.\n{error}",
          path.display()
        )),
      },
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => theme::builtin(name)
        .map(|parsed| Self::from_parsed(parsed, &format!("the built-in theme `{name}`")))
        .ok_or_else(missing),
      Err(error) => Err(format!(
        "The theme file {} can't be opened: {error}. Using the default theme.",
        path.display()
      )),
    }
  }

  fn from_parsed(parsed: theme::ParsedTheme, source: &str) -> Self {
    let messages = parsed
      .issues
      .iter()
      .map(|issue| format!("In {source}, {issue}."))
      .collect();
    Self {
      theme: parsed.theme,
      messages,
    }
  }
}

fn parse_table(text: &str) -> Result<Table, ConfigError> {
  text
    .parse::<Table>()
    .map_err(|error| ConfigError(error.to_string()))
}

/// Tables merge key by key; anything else in `over` replaces what `base` had.
fn merge(base: &mut Table, over: Table) {
  for (key, value) in over {
    match (base.get_mut(&key), value) {
      (Some(Value::Table(base_table)), Value::Table(over_table)) => merge(base_table, over_table),
      (_, value) => {
        base.insert(key, value);
      }
    }
  }
}

/// A key as pressed: the key's name (`t`, `]`, `enter`) and exactly which modifiers were held.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyPress {
  pub key: String,
  pub ctrl: bool,
  pub alt: bool,
  pub shift: bool,
  /// cmd on macOS, the Windows key elsewhere.
  pub platform: bool,
}

impl KeyPress {
  /// The press as `config.toml` and GPUI write it, such as `ctrl-shift-d` or `cmd--`.
  pub fn binding_text(&self) -> String {
    let modifiers = [
      (self.ctrl, "ctrl-"),
      (self.alt, "alt-"),
      (self.shift, "shift-"),
      (self.platform, "cmd-"),
    ];
    let mut text: String = modifiers
      .iter()
      .filter(|(held, _)| *held)
      .map(|(_, name)| *name)
      .collect();
    text.push_str(&self.key);
    text
  }

  /// The shortcut in one piece of text for this platform: `⌥⌘W` on macOS, `Alt+Win+W` elsewhere.
  pub fn label(&self) -> String {
    let separator = if cfg!(target_os = "macos") { "" } else { "+" };
    self.keys().join(separator)
  }

  /// Each key of the shortcut as this platform writes it: `⌥`, `⌘` and `W` on macOS, `Alt`, `Win`
  /// and `W` elsewhere.
  pub fn keys(&self) -> Vec<String> {
    let mac = cfg!(target_os = "macos");
    let key = match (self.key.as_str(), mac) {
      ("up", true) => "↑".to_string(),
      ("down", true) => "↓".to_string(),
      ("left", true) => "←".to_string(),
      ("right", true) => "→".to_string(),
      (key, true) => key.to_uppercase(),
      (key, false) => {
        let mut chars = key.chars();
        chars
          .next()
          .map(|first| first.to_uppercase().chain(chars).collect())
          .unwrap_or_default()
      }
    };
    let modifiers = [
      (self.ctrl, "⌃", "Ctrl"),
      (self.alt, "⌥", "Alt"),
      (self.shift, "⇧", "Shift"),
      (self.platform, "⌘", "Win"),
    ];
    modifiers
      .iter()
      .filter(|(held, _, _)| *held)
      .map(|(_, symbol, word)| if mac { *symbol } else { *word }.to_string())
      .chain([key])
      .collect()
  }
}

/// Something a keybinding can ask the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
  NewTab,
  SplitRight,
  SplitDown,
  ClosePane,
  CloseTab,
  FocusNext,
  FocusPrev,
  /// Zero-based.
  SelectTab(usize),
  MoveTabUp,
  MoveTabDown,
  /// Pins the active tab's line to the top of the sidebar, its folder's when it is in one, or
  /// unpins it.
  TogglePin,
  MoveToNewFolder,
  NewFolder,
  ToggleFolder,
  RemoveFromFolder,
  ToggleSidebar,
  ToggleGraph,
  /// Shows the side panel with the terminal's files, or hides it.
  ToggleFiles,
  /// Shows the side panel with the terminal's git changes, or hides it.
  ToggleChanges,
  /// Shows the project's instructions for agents in place of the panes, or hides them.
  ToggleInstructions,
  /// Opens the file shown in place of the panes in the code editor.
  OpenInEditor,
  /// Moves the keyboard to the side panel, opening it when it is closed, or back from it.
  FocusPanel,
  /// Opens the menu in the header of the active pane.
  OpenMoreMenu,
  /// Opens the menu of the active tab's row in the sidebar.
  OpenTabMenu,
  /// Opens the session of the latest notice.
  OpenNotification,
  /// Moves the keyboard to the notices' cards, or back from them.
  FocusNotifications,
  ZoomPane,
  Copy,
  Paste,
  IncreaseFontSize,
  DecreaseFontSize,
  /// Back to the size in the config.
  ResetFontSize,
  ReloadTheme,
  /// Opens the settings window, or brings it to the front when it is open.
  OpenSettings,
  Quit,
}

/// Every action with its name under `[keys]`, grouped as the settings window lists them: tabs,
/// panes, folders, then the rest.
pub const ACTIONS: [(&str, Action); 43] = [
  ("new_tab", Action::NewTab),
  ("close_tab", Action::CloseTab),
  ("move_tab_up", Action::MoveTabUp),
  ("move_tab_down", Action::MoveTabDown),
  ("toggle_pin", Action::TogglePin),
  ("select_tab_1", Action::SelectTab(0)),
  ("select_tab_2", Action::SelectTab(1)),
  ("select_tab_3", Action::SelectTab(2)),
  ("select_tab_4", Action::SelectTab(3)),
  ("select_tab_5", Action::SelectTab(4)),
  ("select_tab_6", Action::SelectTab(5)),
  ("select_tab_7", Action::SelectTab(6)),
  ("select_tab_8", Action::SelectTab(7)),
  ("select_tab_9", Action::SelectTab(8)),
  ("split_right", Action::SplitRight),
  ("split_down", Action::SplitDown),
  ("close_pane", Action::ClosePane),
  ("zoom_pane", Action::ZoomPane),
  ("focus_next", Action::FocusNext),
  ("focus_prev", Action::FocusPrev),
  ("new_folder", Action::NewFolder),
  ("move_to_new_folder", Action::MoveToNewFolder),
  ("toggle_folder", Action::ToggleFolder),
  ("remove_from_folder", Action::RemoveFromFolder),
  ("toggle_sidebar", Action::ToggleSidebar),
  ("toggle_graph", Action::ToggleGraph),
  ("toggle_files", Action::ToggleFiles),
  ("toggle_changes", Action::ToggleChanges),
  ("toggle_instructions", Action::ToggleInstructions),
  ("open_in_editor", Action::OpenInEditor),
  ("focus_panel", Action::FocusPanel),
  ("open_more_menu", Action::OpenMoreMenu),
  ("open_tab_menu", Action::OpenTabMenu),
  ("open_notification", Action::OpenNotification),
  ("focus_notifications", Action::FocusNotifications),
  ("copy", Action::Copy),
  ("paste", Action::Paste),
  ("increase_font_size", Action::IncreaseFontSize),
  ("decrease_font_size", Action::DecreaseFontSize),
  ("reset_font_size", Action::ResetFontSize),
  ("reload_theme", Action::ReloadTheme),
  ("open_settings", Action::OpenSettings),
  ("quit", Action::Quit),
];

impl Action {
  /// The action's name under `[keys]`, as in `split_right`.
  pub fn name(self) -> &'static str {
    ACTIONS
      .iter()
      .find(|(_, action)| *action == self)
      .map(|(name, _)| *name)
      .expect("every action is listed in ACTIONS")
  }
}

fn action_named(name: &str) -> Option<Action> {
  ACTIONS
    .iter()
    .find(|(listed, _)| *listed == name)
    .map(|(_, action)| *action)
}

/// Parses `cmd-shift-d`, `ctrl--`, `alt-enter`.
fn parse_binding(text: &str) -> Result<KeyPress, ConfigError> {
  // GPUI splits a binding on whitespace into a key sequence, which the keymap can't match.
  if text.contains(char::is_whitespace) {
    return Err(ConfigError(format!(
      "keys: `{text}` has whitespace, which a key can't contain"
    )));
  }
  let (modifiers, key) = match text.strip_suffix("--") {
    Some(modifiers) => (modifiers, "-"),
    None => text.rsplit_once('-').unwrap_or(("", text)),
  };
  if key.is_empty() {
    return Err(ConfigError(format!("keys: `{text}` has no key")));
  }
  let mut press = KeyPress {
    key: key.to_lowercase(),
    ctrl: false,
    alt: false,
    shift: false,
    platform: false,
  };
  for modifier in modifiers.split('-').filter(|modifier| !modifier.is_empty()) {
    match modifier {
      "cmd" | "super" | "win" => press.platform = true,
      "ctrl" => press.ctrl = true,
      "alt" | "opt" | "option" => press.alt = true,
      "shift" => press.shift = true,
      _ => {
        return Err(ConfigError(format!(
          "keys: unknown modifier `{modifier}` in `{text}`"
        )));
      }
    }
  }
  Ok(press)
}

/// The bindings from keys to actions, built from the defaults and the user's `[keys]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Keymap {
  bindings: Vec<(KeyPress, Action)>,
}

/// What the person's `[keys]` says for one action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeySetting {
  /// No line: the platform's default key.
  Default,
  /// An empty line: no key at all.
  Unbound,
  Key(KeyPress),
}

impl KeySetting {
  /// The key `action` ends up on with this setting.
  fn press(&self, action: Action) -> Option<KeyPress> {
    match self {
      KeySetting::Default => Keymap::defaults().binding(action).cloned(),
      KeySetting::Unbound => None,
      KeySetting::Key(press) => Some(press.clone()),
    }
  }
}

/// An action whose binding was ignored because it used the quit key, and so fell back to its
/// default.
struct Restored<'a> {
  name: &'a str,
  /// The start of the message to show: what was ignored and why.
  ignored: String,
  default: &'a str,
  press: KeyPress,
}

impl Keymap {
  /// The platform's default keys, as if `config.toml` set none.
  pub fn defaults() -> Self {
    Config::defaults().keys
  }

  /// `user_keys` are the actions the user's file sets: their keys are theirs, so a default on the
  /// same key gives way. Two bindings left on one key is an error, not a silent winner. `quit`
  /// can't be changed and no other action may use its key. Neither is an error: the binding is
  /// ignored and the default stays, with a message for the person. `quit_ignored` says the user's
  /// file set `quit`, which `names` no longer carries. The messages come back with the keymap.
  fn from_names(
    names: &BTreeMap<String, String>,
    user_keys: &[String],
    quit_ignored: bool,
    platform_keys: &Table,
  ) -> Result<(Self, Vec<String>), ConfigError> {
    let default_binding = |name: &str| platform_keys.get(name).and_then(Value::as_str);
    let quit_binding = default_binding("quit").expect("the platform defaults bind quit");
    let quit_press = parse_binding(quit_binding).expect("the built-in quit key is valid");
    let mut messages = Vec::new();
    if quit_ignored {
      messages.push(format!(
        "keys: `quit` can't be changed, so that binding was ignored and its default \
         `{quit_binding}` is used."
      ));
    }
    // Actions that fell back to their default: that key gives way to the user's bindings.
    let mut restored: Vec<Restored> = Vec::new();
    let mut parsed = Vec::new();
    for (name, binding) in names {
      let action =
        action_named(name).ok_or_else(|| ConfigError(format!("keys: unknown action `{name}`")))?;
      if !binding.is_empty() {
        let mut press = parse_binding(binding)?;
        if action != Action::Quit && press == quit_press {
          let ignored = format!("keys: `{name}` can't use `{binding}`, which is kept for quit");
          let default = default_binding(name).expect("every action has a platform default");
          press = parse_binding(default).expect("the built-in defaults are valid");
          restored.push(Restored {
            name,
            ignored,
            default,
            press: press.clone(),
          });
        }
        parsed.push((name.as_str(), press, action));
      }
    }
    let is_user_key = |name: &str| {
      user_keys.iter().any(|key| key == name) && !restored.iter().any(|r| r.name == name)
    };
    let user_presses: Vec<&KeyPress> = parsed
      .iter()
      .filter(|(name, _, _)| is_user_key(name))
      .map(|(_, press, _)| press)
      .collect();
    let kept: Vec<&(&str, KeyPress, Action)> = parsed
      .iter()
      .filter(|(name, press, _)| is_user_key(name) || !user_presses.contains(&press))
      .collect();
    for (index, (name, press, _)) in kept.iter().enumerate() {
      if let Some((other, _, _)) = kept[..index].iter().find(|(_, other, _)| other == press) {
        return Err(ConfigError(format!(
          "keys: `{other}` and `{name}` are both bound to the same key"
        )));
      }
    }
    // A restored default can still lose to a user's binding, so say what really happened.
    for Restored {
      name,
      ignored,
      default,
      press: restored_press,
    } in &restored
    {
      let taker = kept
        .iter()
        .find(|(n, press, _)| n != name && press == restored_press)
        .map(|(n, _, _)| *n);
      messages.push(match taker {
        None => {
          format!("{ignored}, so that binding was ignored and its default `{default}` is used.")
        }
        Some(other) => format!(
          "{ignored}, so that binding was ignored. Its default `{default}` is taken by `{other}`, \
           so it has no key."
        ),
      });
    }
    let bindings = kept
      .into_iter()
      .map(|(_, press, action)| (press.clone(), *action))
      .collect();
    Ok((Self { bindings }, messages))
  }

  /// The key bound to `action`, if it has one.
  pub fn binding(&self, action: Action) -> Option<&KeyPress> {
    self
      .bindings
      .iter()
      .find(|(_, bound)| *bound == action)
      .map(|(press, _)| press)
  }

  /// Gives `action` the key `setting` asks for. Any other action on that key loses it, as two
  /// actions never share one.
  pub fn set(&mut self, action: Action, setting: &KeySetting) {
    let press = setting.press(action);
    self
      .bindings
      .retain(|(bound, other)| *other != action && Some(bound) != press.as_ref());
    if let Some(press) = press {
      self.bindings.push((press, action));
    }
  }

  /// What `[keys]` must say so `action` gets `setting`: that line, and an empty one for every
  /// other action now on the same key, which is left with none. A key equal to the action's
  /// default is written as the default, so the line goes away.
  pub fn changes_for(&self, action: Action, setting: KeySetting) -> Vec<(Action, KeySetting)> {
    let press = setting.press(action);
    let setting = match setting {
      KeySetting::Key(_) if press == KeySetting::Default.press(action) => KeySetting::Default,
      setting => setting,
    };
    let mut changes: Vec<(Action, KeySetting)> = self
      .bindings
      .iter()
      .filter(|(bound, other)| *other != action && Some(bound) == press.as_ref())
      .map(|(_, other)| (*other, KeySetting::Unbound))
      .collect();
    changes.push((action, setting));
    changes
  }

  /// The action bound to exactly this key press, if any. `=` also answers for `+`: they are one
  /// key on many keyboards, where `+` alone would need shift, and two on others.
  pub fn action(&self, press: &KeyPress) -> Option<Action> {
    let bound_to = |press: &KeyPress| {
      self
        .bindings
        .iter()
        .find(|(bound, _)| bound == press)
        .map(|(_, action)| *action)
    };
    bound_to(press).or_else(|| {
      if press.key != "=" {
        return None;
      }
      bound_to(&KeyPress {
        key: "+".to_string(),
        ..press.clone()
      })
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn theme_names_lists_builtins_and_user_files() {
    let dir = std::env::temp_dir().join("visr-config-theme-names");
    std::fs::create_dir_all(&dir).expect("temp dir");
    std::fs::write(dir.join("mine.toml"), "").expect("write");
    std::fs::write(dir.join("default.toml"), "").expect("write");
    std::fs::write(dir.join("notes.txt"), "").expect("write");
    let names = theme_names(&dir);
    std::fs::remove_dir_all(&dir).expect("cleanup");
    assert!(names.contains(&"mine".to_owned()));
    assert!(!names.contains(&"notes".to_owned()));
    assert_eq!(names.iter().filter(|name| *name == "default").count(), 1);
    assert!(
      theme::builtin_names()
        .iter()
        .all(|built_in| names.iter().any(|n| n == built_in))
    );
  }

  #[test]
  fn a_theme_that_cant_be_used_gives_the_default_with_a_message() {
    let nowhere = Path::new("/definitely/not/here");
    let gone = ThemeChoice {
      dark: "midnight".into(),
      light: "midnight".into(),
    };
    let swapped = ThemeChoice {
      dark: "github_light".into(),
      light: "nord".into(),
    };
    for choice in [gone, swapped] {
      for system in [Appearance::Dark, Appearance::Light] {
        let loaded = LoadedTheme::load(&choice, system, nowhere);
        assert_eq!(loaded.theme, theme::default_theme(system).theme);
        assert_eq!(loaded.messages.len(), 1);
      }
    }
  }

  #[test]
  fn a_theme_is_chosen_for_each_appearance() {
    let theme = |text| Config::parse(text).expect("valid").theme;
    assert_eq!(theme(""), ThemeChoice::default());
    assert_eq!(
      theme("[theme]\ndark = \"nord\"\n"),
      ThemeChoice::default().with(Appearance::Dark, "nord")
    );
    assert!(Config::parse("[theme]\ndusk = \"nord\"\n").is_err());
  }

  #[test]
  fn an_earlier_files_one_theme_goes_to_its_own_appearance() {
    let dir = std::env::temp_dir().join(format!("visr-config-one-theme-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("themes")).expect("temp dir");
    let mine = "[meta]\nname = \"Mine\"\nappearance = \"light\"\n";
    std::fs::write(dir.join("themes/mine.toml"), mine).expect("write");
    let path = dir.join("config.toml");
    let load = |name: &str| {
      std::fs::write(&path, format!("theme = \"{name}\"\n")).expect("write");
      Config::load(&path).expect("valid")
    };
    let default = ThemeChoice::default();
    let nord = default.clone().with(Appearance::Dark, "nord");
    assert_eq!(load("nord").theme, nord);
    let light = default.clone().with(Appearance::Light, "mine");
    assert_eq!(load("mine").theme, light);
    let mut gone = load("missing");
    let themes = dir.join("themes");
    assert_eq!(gone.theme, default);
    assert_eq!(gone.messages.len(), 1);
    assert!(!gone.retry_legacy_theme(&themes));
    std::fs::write(themes.join("missing.toml"), mine).expect("repair theme");
    assert!(gone.retry_legacy_theme(&themes));
    assert!(gone.messages.is_empty());
    assert_eq!(gone.theme, default.with(Appearance::Light, "missing"));
    std::fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn theme_names_without_a_folder_is_just_the_builtins() {
    let names = theme_names(Path::new("/definitely/not/here"));
    assert_eq!(names.len(), theme::builtin_names().len());
  }

  #[test]
  fn no_wallpaper_table_means_no_wallpaper() {
    assert_eq!(Config::parse("").expect("valid").wallpaper, None);
  }

  #[test]
  fn wallpaper_table_is_read_with_defaults() {
    let config = Config::parse("[wallpaper]\nimage = \"/a/b.png\"\n").expect("valid");
    assert_eq!(
      config.wallpaper,
      Some(Wallpaper {
        image: "/a/b.png".into(),
        dim: 0.0,
      })
    );
  }

  #[test]
  fn font_measures_that_cant_be_drawn_are_replaced_and_reported() {
    let default = Config::defaults().font;
    let (least, most) = FONT_FILE_RANGE.into_inner();
    for (written, size, line_height) in [
      ("0", least, least),
      ("-3", least, least),
      ("1e9", most, most),
      ("inf", most, most),
      ("nan", default.size, default.line_height),
    ] {
      let text = format!("[font]\nsize = {written}\nline_height = {written}\n");
      let config = Config::parse(&text).expect("valid");
      assert_eq!(
        (config.font.size, config.font.line_height),
        (size, line_height),
        "{written}"
      );
      for key in ["font.size", "font.line_height"] {
        assert!(
          config.messages.iter().any(|m| m.starts_with(key)),
          "{written}: {key}"
        );
      }
    }
  }

  #[test]
  fn a_font_bigger_than_settings_offers_is_kept() {
    let config = Config::parse("[font]\nsize = 40\nline_height = 80\n").expect("valid");
    assert_eq!((config.font.size, config.font.line_height), (40.0, 80.0));
    assert!(config.messages.is_empty());
  }

  #[test]
  fn wallpaper_dim_out_of_range_is_clamped_and_reported() {
    let config = Config::parse("[wallpaper]\nimage = \"/a.png\"\ndim = 3.0\n").expect("valid");
    assert_eq!(config.wallpaper.expect("set").dim, *DIM_RANGE.end());
    assert!(config.messages.iter().any(|m| m.contains("wallpaper.dim")));
  }

  #[test]
  fn wallpaper_dim_nan_is_reported_and_becomes_zero() {
    let config = Config::parse("[wallpaper]\nimage = \"/a.png\"\ndim = nan\n").expect("valid");
    assert_eq!(config.wallpaper.expect("set").dim, 0.0);
    assert!(config.messages.iter().any(|m| m.contains("wallpaper.dim")));
  }

  #[test]
  fn no_window_table_keeps_the_window_opaque() {
    assert_eq!(
      Config::parse("").expect("valid").window,
      WindowLook::default()
    );
  }

  #[test]
  fn notifications_are_on_until_the_file_turns_one_off() {
    let read = |text| Config::parse(text).expect("valid").notifications;
    let both = Notifications {
      needs_you: true,
      done: true,
      sound: Sound::Chime,
    };
    assert_eq!(read(""), both);
    assert_eq!(
      read("[notifications]\nsound = \"none\"\n").sound,
      Sound::None
    );
    assert_eq!(
      read("[notifications]\ndone = false\n"),
      Notifications {
        done: false,
        ..both
      }
    );
  }

  #[test]
  fn window_table_is_read() {
    let config = Config::parse("[window]\nopacity = 0.6\nblur = true\n").expect("valid");
    assert_eq!(
      config.window,
      WindowLook {
        opacity: Some(0.6),
        blur: true,
      }
    );
    assert!(config.messages.is_empty());
  }

  #[test]
  fn only_an_opacity_below_one_is_see_through() {
    let look = |opacity| WindowLook {
      opacity,
      blur: false,
    };
    assert_eq!(look(None).see_through(), None);
    assert_eq!(look(Some(1.0)).see_through(), None);
    assert_eq!(look(Some(0.6)).see_through(), Some(0.6));
    assert_eq!(look(Some(0.0)).see_through(), Some(0.0));
  }

  #[test]
  fn a_window_too_see_through_to_read_is_clamped_and_reported() {
    let config = Config::parse("[window]\nopacity = 0.2\n").expect("valid");
    assert_eq!(config.window.opacity, Some(*OPACITY_RANGE.start()));
    assert_eq!(
      config.messages,
      ["window.opacity must be between 0.6 and 1; using 0.6"]
    );
  }

  #[test]
  fn window_opacity_out_of_range_is_clamped_and_reported() {
    let config = Config::parse("[window]\nopacity = 1.5\n").expect("valid");
    assert_eq!(config.window.opacity, Some(1.0));
    assert!(config.messages.iter().any(|m| m.contains("window.opacity")));
  }

  #[test]
  fn window_opacity_nan_is_reported_and_ignored() {
    let config = Config::parse("[window]\nopacity = nan\n").expect("valid");
    assert_eq!(config.window.opacity, None);
    assert!(config.messages.iter().any(|m| m.contains("window.opacity")));
  }

  #[test]
  fn wallpaper_without_an_image_is_an_error() {
    assert!(Config::parse("[wallpaper]\ndim = 0.5\n").is_err());
  }

  #[test]
  fn a_leading_tilde_is_the_home_folder() {
    let expand = |path: &str| expand_home(Path::new(path), Some(PathBuf::from("/home/ana")));
    assert_eq!(expand("~"), Path::new("/home/ana"));
    assert_eq!(expand("~/code"), Path::new("/home/ana/code"));
    assert_eq!(expand("/srv/~/code"), Path::new("/srv/~/code"));
    assert_eq!(expand("~ana/code"), Path::new("~ana/code"));
  }

  #[test]
  fn relative_wallpaper_path_resolves_against_the_config_folder() {
    let dir = std::env::temp_dir().join("visr-config-wallpaper-rel");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("config.toml");
    std::fs::write(&path, "[wallpaper]\nimage = \"wallpapers/x.png\"\n").expect("write");
    let config = Config::load(&path).expect("valid");
    assert_eq!(
      config.wallpaper.expect("set").image,
      dir.join("wallpapers/x.png")
    );
  }

  #[test]
  fn a_wallpaper_path_can_start_at_the_home_folder() {
    let dir = std::env::temp_dir().join("visr-config-wallpaper-home");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("config.toml");
    std::fs::write(&path, "[wallpaper]\nimage = \"~/x.png\"\n").expect("write");
    let config = Config::load(&path).expect("valid");
    let home = std::env::home_dir().expect("a home folder");
    assert_eq!(config.wallpaper.expect("set").image, home.join("x.png"));
  }

  const DEFAULT_FILES: [(&str, &str); 2] = [
    ("macos", include_str!("../defaults/macos.toml")),
    ("other", include_str!("../defaults/other.toml")),
  ];

  fn default_keys(file: &str) -> BTreeMap<String, String> {
    parse_table(file)
      .expect("the default files are valid TOML")
      .get("keys")
      .and_then(Value::as_table)
      .expect("the default files have keys")
      .iter()
      .map(|(name, key)| {
        (
          name.clone(),
          key.as_str().expect("a key is text").to_string(),
        )
      })
      .collect()
  }

  #[test]
  fn folder_actions_have_a_default_key_on_every_platform() {
    for (platform, file) in DEFAULT_FILES {
      let keys = default_keys(file);
      for name in ["new_folder", "toggle_folder", "remove_from_folder"] {
        assert!(action_named(name).is_some(), "{name} is not an action");
        assert!(keys.contains_key(name), "{platform} has no key for {name}");
      }
    }
  }

  #[test]
  fn open_settings_has_a_default_key_on_every_platform() {
    for (platform, file) in DEFAULT_FILES {
      assert!(action_named("open_settings").is_some());
      assert!(
        default_keys(file).contains_key("open_settings"),
        "{platform} has no key for open_settings"
      );
    }
  }

  #[test]
  fn every_listed_action_has_a_default_key_and_one_name() {
    for (platform, file) in DEFAULT_FILES {
      let keys = default_keys(file);
      assert_eq!(keys.len(), ACTIONS.len(), "{platform}");
      for (name, action) in ACTIONS {
        assert!(keys.contains_key(name), "{platform} has no key for {name}");
        assert_eq!(action.name(), name);
      }
    }
  }

  #[test]
  fn default_keys_are_valid_and_never_shared() {
    for (platform, file) in DEFAULT_FILES {
      let mut seen: Vec<(KeyPress, String)> = Vec::new();
      for (name, binding) in default_keys(file) {
        assert!(
          action_named(&name).is_some(),
          "{platform}: unknown action {name}"
        );
        let press = parse_binding(&binding).expect("the default keys are valid");
        let taken = seen.iter().find(|(other, _)| *other == press);
        assert!(
          taken.is_none(),
          "{platform}: {name} shares a key with {taken:?}"
        );
        seen.push((press, name));
      }
    }
  }

  #[test]
  fn every_weight_reads_back_by_its_name() {
    for weight in Weight::ALL {
      let text = format!("[font]\nweight = \"{}\"\n", weight.name());
      assert_eq!(Config::parse(&text).expect("valid").font.weight, weight);
    }
    assert_eq!(Config::defaults().font.weight, Weight::Regular);
  }

  #[test]
  fn the_font_grows_and_shrinks_with_its_lines_within_limits() {
    let font = FontConfig {
      size: 14.0,
      line_height: 18.0,
      ..Config::defaults().font
    };
    assert_eq!(font.resized(0.0), font);
    let bigger = font.resized(14.0);
    assert_eq!((bigger.size, bigger.line_height), (28.0, 36.0));
    assert_eq!(font.resized(-100.0).size, *FONT_SIZE_RANGE.start());
    assert_eq!(font.resized(1000.0).size, *FONT_SIZE_RANGE.end());
    let flat = FontConfig {
      size: 32.0,
      line_height: 1.0,
      ..font
    };
    assert_eq!(flat.resized(-17.0).line_height, 1.0);
  }

  #[test]
  fn plus_answers_to_the_equals_key_unless_it_has_its_own_action() {
    let press = |text| parse_binding(text).expect("valid");
    let keys = |text| Config::parse(text).expect("valid").keys;
    let grow = "[keys]\nincrease_font_size = \"ctrl-+\"\n";
    assert_eq!(
      keys(grow).action(&press("ctrl-=")),
      Some(Action::IncreaseFontSize)
    );
    assert_eq!(
      keys(&format!("{grow}new_tab = \"ctrl-=\"\n")).action(&press("ctrl-=")),
      Some(Action::NewTab)
    );
  }
}
