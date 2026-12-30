//! Rewrites single settings in config.toml text, keeping everything else.

use std::path::Path;

use toml_edit::{DocumentMut, Item, Table, Value, value};

use crate::{
  Action, Config, ConfigError, FontConfig, KeySetting, Notifications, ThemeChoice, Wallpaper,
  WindowLook,
};

/// Writes the `[theme]` table, or removes it when both themes are the defaults. The single `theme`
/// line of earlier versions gives way to the table.
fn set_theme(text: &str, choice: &ThemeChoice) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  let is_table = doc.get("theme").is_some_and(Item::is_table);
  let is_default = *choice == ThemeChoice::default();
  if is_default || !is_table {
    remove_keeping_comment(&mut doc, "theme");
  }
  if is_default {
    return Ok(doc.to_string());
  }
  if !is_table {
    doc.insert("theme", Item::Table(Table::new()));
  }
  let table = doc["theme"]
    .as_table_mut()
    .expect("the theme item was just made a table");
  set_value(table, "dark", choice.dark.as_str().into());
  set_value(table, "light", choice.light.as_str().into());
  Ok(doc.to_string())
}

/// Updates only the selected appearances, preserving the other slot from the file being edited.
pub fn set_theme_choices(
  text: &str,
  themes_dir: &Path,
  choices: &[(theme::Appearance, String)],
) -> Result<String, ConfigError> {
  let mut config = Config::parse(text)?;
  if let Some(name) = crate::single_theme(text) {
    config.use_single_theme(&name, themes_dir);
  }
  for (appearance, name) in choices {
    config.theme = config.theme.with(*appearance, name);
  }
  set_theme(text, &config.theme)
}

/// Sets or removes the `ui_font` line. `None` removes it so the app uses the system's font.
pub fn set_ui_font(text: &str, family: Option<&str>) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  match family {
    None => remove_keeping_comment(&mut doc, "ui_font"),
    Some(family) => set_value(doc.as_table_mut(), "ui_font", family.into()),
  }
  Ok(doc.to_string())
}

/// Writes `graph_view = false`, or removes the line for the default, which is on.
pub fn set_graph_view(text: &str, on: bool) -> Result<String, ConfigError> {
  set_on_by_default(text, "graph_view", on)
}

/// Writes `copy_on_select = true`, or removes the line for the default, which is off.
pub fn set_copy_on_select(text: &str, on: bool) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  if on {
    set_value(doc.as_table_mut(), "copy_on_select", true.into());
  } else {
    remove_keeping_comment(&mut doc, "copy_on_select");
  }
  Ok(doc.to_string())
}

/// Writes `check_for_updates = false`, or removes the line for the default, which is on.
pub fn set_check_for_updates(text: &str, on: bool) -> Result<String, ConfigError> {
  set_on_by_default(text, "check_for_updates", on)
}

fn set_on_by_default(text: &str, key: &str, on: bool) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  if on {
    remove_keeping_comment(&mut doc, key);
  } else {
    set_value(doc.as_table_mut(), key, false.into());
  }
  Ok(doc.to_string())
}

/// Writes the `[notifications]` table, or removes it for the default. Other keys,
/// comments and layout stay as they were.
pub fn set_notifications(text: &str, on: &Notifications) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  if *on == Notifications::default() {
    remove_keeping_comment(&mut doc, "notifications");
    return Ok(doc.to_string());
  }
  if !doc.get("notifications").is_some_and(Item::is_table) {
    doc.insert("notifications", Item::Table(Table::new()));
  }
  let table = doc["notifications"]
    .as_table_mut()
    .expect("the notifications item was just made a table");
  set_value(table, "needs_you", on.needs_you.into());
  set_value(table, "done", on.done.into());
  set_value(table, "sound", on.sound.name().into());
  Ok(doc.to_string())
}

/// Sets or removes the `new_terminal_folder` line. `None` removes it, for the home folder.
pub fn set_new_terminal_folder(text: &str, folder: Option<&Path>) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  match folder {
    None => remove_keeping_comment(&mut doc, "new_terminal_folder"),
    Some(folder) => set_value(
      doc.as_table_mut(),
      "new_terminal_folder",
      folder.to_string_lossy().as_ref().into(),
    ),
  }
  Ok(doc.to_string())
}

/// Sets or removes the `editor` line. `None` removes it, for the first editor found.
pub fn set_editor(text: &str, name: Option<&str>) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  match name {
    None => remove_keeping_comment(&mut doc, "editor"),
    Some(name) => set_value(doc.as_table_mut(), "editor", name.into()),
  }
  Ok(doc.to_string())
}

/// Writes the `[wallpaper]` table, or removes it for `None`. Other keys, comments and layout stay
/// as they were.
pub fn set_wallpaper(text: &str, wallpaper: Option<&Wallpaper>) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  let Some(wallpaper) = wallpaper else {
    remove_keeping_comment(&mut doc, "wallpaper");
    return Ok(doc.to_string());
  };
  if !doc.get("wallpaper").is_some_and(Item::is_table) {
    doc.insert("wallpaper", Item::Table(Table::new()));
  }
  let table = doc["wallpaper"]
    .as_table_mut()
    .expect("the wallpaper item was just made a table");
  set_value(
    table,
    "image",
    wallpaper.image.to_string_lossy().as_ref().into(),
  );
  set_value(table, "dim", rounded(wallpaper.dim).into());
  Ok(doc.to_string())
}

/// Writes the `[window]` table, or removes it when `look` is the default: an opaque window with no
/// blur. Other keys, comments and layout stay as they were.
pub fn set_window(text: &str, look: &WindowLook) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  if *look == WindowLook::default() {
    remove_keeping_comment(&mut doc, "window");
    return Ok(doc.to_string());
  }
  if !doc.get("window").is_some_and(Item::is_table) {
    doc.insert("window", Item::Table(Table::new()));
  }
  let table = doc["window"]
    .as_table_mut()
    .expect("the window item was just made a table");
  match look.opacity {
    Some(opacity) => {
      let existing = table.get("opacity").and_then(Item::as_float);
      if existing.is_none_or(|value| value as f32 != opacity) {
        set_value(table, "opacity", rounded(opacity).into());
      }
    }
    None => {
      table.remove("opacity");
    }
  }
  set_value(table, "blur", look.blur.into());
  Ok(doc.to_string())
}

/// Writes the `[font]` table, or removes it when `font` is the platform's default. Other keys,
/// comments and layout stay as they were.
pub fn set_font(text: &str, font: &FontConfig) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  if *font == Config::defaults().font {
    remove_keeping_comment(&mut doc, "font");
    return Ok(doc.to_string());
  }
  if !doc.get("font").is_some_and(Item::is_table) {
    doc.insert("font", Item::Table(Table::new()));
  }
  let table = doc["font"]
    .as_table_mut()
    .expect("the font item was just made a table");
  set_value(table, "family", font.family.as_str().into());
  set_value(table, "size", rounded(font.size).into());
  set_value(table, "line_height", rounded(font.line_height).into());
  if font.weight == crate::Weight::default() {
    table.remove("weight");
  } else {
    set_value(table, "weight", font.weight.name().into());
  }
  Ok(doc.to_string())
}

/// Writes each action's line under `[keys]`: the key, an empty string for none, or no line for
/// the default. The table goes away once it is empty. Other keys, comments and layout stay as they
/// were, except that a table written on one line gets its own header.
pub fn set_keys(text: &str, keys: &[(Action, KeySetting)]) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  if !doc.get("keys").is_some_and(Item::is_table) {
    // `keys = { … }` on one line holds shortcuts too: they move under the header, with the comments
    // above and after the line. It keeps its place among the settings.
    let above = comment_above(&doc, "keys").map(str::to_owned);
    let inline = doc.get_mut("keys").map(std::mem::take);
    let after = inline
      .as_ref()
      .and_then(|item| item.as_value()?.decor().suffix()?.as_str())
      .map(str::to_owned);
    let mut table = inline
      .and_then(|item| item.into_table().ok())
      .unwrap_or_default();
    if let Some(above) = above {
      table.decor_mut().set_prefix(above);
    }
    if let Some(after) = after {
      table.decor_mut().set_suffix(after);
    }
    doc["keys"] = Item::Table(table);
    if let Some(mut key) = doc.key_mut("keys") {
      key.leaf_decor_mut().clear();
    }
  }
  let table = doc["keys"]
    .as_table_mut()
    .expect("the keys item was just made a table");
  for (action, setting) in keys {
    let name = action.name();
    match setting {
      KeySetting::Default => {
        table.remove(name);
      }
      KeySetting::Unbound => set_value(table, name, "".into()),
      KeySetting::Key(press) => set_value(table, name, press.binding_text().as_str().into()),
    }
  }
  if table.is_empty() {
    remove_keeping_comment(&mut doc, "keys");
  }
  Ok(doc.to_string())
}

fn parse(text: &str) -> Result<DocumentMut, ConfigError> {
  text
    .parse()
    .map_err(|error: toml_edit::TomlError| ConfigError(error.to_string()))
}

/// Sets `key`, keeping the comment and spacing around the old value when there is one.
fn set_value(table: &mut Table, key: &str, mut new: Value) {
  match table.get_mut(key) {
    Some(item) => {
      if let Some(old) = item.as_value() {
        *new.decor_mut() = old.decor().clone();
      }
      *item = value(new);
    }
    None => {
      table.insert(key, value(new));
    }
  }
}

/// Removes `key`, but hands the comments written above it to whatever comes next, so a file's
/// header comment isn't lost with the first key.
fn remove_keeping_comment(doc: &mut DocumentMut, key: &str) {
  let root = doc.as_table_mut();
  let above = comment_above(root, key).map(str::to_owned);
  let next = root
    .iter()
    .map(|(name, _)| name)
    .skip_while(|name| *name != key)
    .nth(1)
    .map(str::to_owned);
  root.remove(key);
  let Some(above) = above.filter(|text| !text.trim().is_empty()) else {
    return;
  };
  let Some(next) = next else {
    let trailing = format!("{above}{}", doc.trailing().as_str().unwrap_or_default());
    doc.set_trailing(trailing);
    return;
  };
  prepend_comment(doc.as_table_mut(), &next, &above);
}

/// What is written above `key`. A table's is over its header, and that of a dotted key such as
/// `font.size` is on its last part.
fn comment_above<'a>(table: &'a Table, key: &str) -> Option<&'a str> {
  let decor = match table.get(key) {
    Some(Item::Table(inner)) if inner.is_dotted() => {
      return comment_above(inner, inner.iter().next()?.0);
    }
    Some(Item::Table(inner)) => inner.decor(),
    _ => table.key(key)?.leaf_decor(),
  };
  decor.prefix()?.as_str()
}

/// Writes `above` before what [`comment_above`] reads for `key`.
fn prepend_comment(table: &mut Table, key: &str, above: &str) {
  let prefix = format!("{above}{}", comment_above(table, key).unwrap_or_default());
  if let Some(Item::Table(inner)) = table.get_mut(key) {
    let first = inner.iter().next().map(|(name, _)| name.to_owned());
    match first.filter(|_| inner.is_dotted()) {
      Some(first) => prepend_comment(inner, &first, above),
      None => inner.decor_mut().set_prefix(prefix),
    }
  } else if let Some(mut key) = table.key_mut(key) {
    key.leaf_decor_mut().set_prefix(prefix);
  }
}

/// Two decimals, so `0.1 + 0.2` is written as `0.3` and not `0.30000000000000004`.
fn rounded(value: f32) -> f64 {
  (f64::from(value) * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Sound;
  use crate::{Config, KeyPress, Keymap, parse_binding};

  const HAND_WRITTEN: &str =
    "# my settings\ntheme = \"default\" # pinned\n\n[keys]\nnew_tab = \"cmd-t\"\n";

  fn nord_and_latte() -> ThemeChoice {
    ThemeChoice {
      dark: "nord".into(),
      light: "catppuccin_latte".into(),
    }
  }

  #[test]
  fn set_theme_to_the_defaults_removes_only_the_theme() {
    let table = "# my settings\n[theme]\ndark = \"nord\"\n\n[keys]\nnew_tab = \"cmd-t\"\n";
    for text in [HAND_WRITTEN, table] {
      let out = set_theme(text, &ThemeChoice::default()).expect("valid");
      assert!(!out.contains("theme"), "{out}");
      assert!(out.contains("# my settings") && out.contains("new_tab = \"cmd-t\""));
    }
  }

  #[test]
  fn a_removed_settings_comment_goes_to_the_one_after_it() {
    let before = "# header\neditor = \"zed\"\n";
    let removed = "# about the font\nui_font = \"Inter\"\n";
    let out = |after: &str| set_ui_font(&format!("{before}{removed}{after}"), None).expect("valid");
    for after in [
      "graph_view = false\n",
      "[keys]\nnew_tab = \"cmd-t\"\n",
      "font.size = 14\n",
      // Nothing comes after it: the comment stays where it was.
      "",
    ] {
      assert_eq!(out(after), format!("{before}# about the font\n{after}"));
    }
  }

  #[test]
  fn a_removed_dotted_settings_comment_is_kept() {
    let text = "editor = \"zed\"\n# about the font\nfont.size = 14\ngraph_view = false\n";
    let out = set_font(text, &Config::defaults().font).expect("valid");
    assert_eq!(
      out,
      "editor = \"zed\"\n# about the font\ngraph_view = false\n"
    );
  }

  #[test]
  fn removing_the_last_shortcut_of_an_inline_table_keeps_its_comment_in_place() {
    let text = "editor = \"zed\"\n# my keys\nkeys = { new_tab = \"ctrl-alt-y\" }\n\
                [theme]\ndark = \"nord\"\n";
    let out = set_keys(text, &[(Action::NewTab, KeySetting::Default)]).expect("valid");
    assert_eq!(
      out,
      "editor = \"zed\"\n# my keys\n[theme]\ndark = \"nord\"\n"
    );
  }

  #[test]
  fn set_theme_turns_the_single_line_into_a_table() {
    let out = set_theme(HAND_WRITTEN, &nord_and_latte()).expect("valid");
    assert!(out.contains("# my settings") && out.contains("new_tab = \"cmd-t\""));
    assert_eq!(Config::parse(&out).expect("valid").theme, nord_and_latte());
    assert_eq!(set_theme(&out, &nord_and_latte()).expect("valid"), out);
  }

  #[test]
  fn changing_one_theme_keeps_the_latest_choice_for_the_other() {
    use theme::Appearance;

    let dir = std::path::Path::new("/definitely/not/here");
    for input in [
      "theme = \"github_light\"\n",
      "[theme]\nlight = \"github_light\"\n",
    ] {
      let out =
        set_theme_choices(input, dir, &[(Appearance::Dark, "nord".into())]).expect("theme saved");
      let choice = Config::parse(&out).expect("valid").theme;
      assert_eq!(choice.dark, "nord");
      assert_eq!(choice.light, "github_light");
    }
  }

  #[test]
  fn set_theme_keeps_the_tables_comments() {
    let text = "[theme]\ndark = \"ayu\" # night\nlight = \"catppuccin_latte\"\n";
    let out = set_theme(text, &nord_and_latte()).expect("valid");
    assert_eq!(
      out,
      "[theme]\ndark = \"nord\" # night\nlight = \"catppuccin_latte\"\n"
    );
  }

  #[test]
  fn set_wallpaper_keeps_comments_and_keys() {
    let w = Wallpaper {
      image: "/p/sea.jpg".into(),
      dim: 0.4,
    };
    let out = set_wallpaper(HAND_WRITTEN, Some(&w)).expect("valid");
    assert!(out.starts_with("# my settings\ntheme = \"default\" # pinned\n"));
    assert!(out.contains("new_tab = \"cmd-t\""));
    assert_eq!(Config::parse(&out).expect("valid").wallpaper, Some(w));
  }

  #[test]
  fn set_wallpaper_twice_updates_the_table() {
    let a = Wallpaper {
      image: "/a.jpg".into(),
      dim: 0.1,
    };
    let b = Wallpaper {
      image: "/b.jpg".into(),
      dim: -0.25,
    };
    let once = set_wallpaper("", Some(&a)).expect("valid");
    let twice = set_wallpaper(&once, Some(&b)).expect("valid");
    assert_eq!(twice.matches("[wallpaper]").count(), 1);
    assert_eq!(Config::parse(&twice).expect("valid").wallpaper, Some(b));
  }

  #[test]
  fn set_wallpaper_none_removes_the_table() {
    let w = Wallpaper {
      image: "/p.jpg".into(),
      dim: 0.0,
    };
    let with = set_wallpaper("", Some(&w)).expect("valid");
    assert_eq!(set_wallpaper(&with, None).expect("valid").trim(), "");
  }

  #[test]
  fn dim_is_written_rounded_to_two_decimals() {
    let w = Wallpaper {
      image: "/p.jpg".into(),
      dim: 0.1 + 0.2,
    };
    let out = set_wallpaper("", Some(&w)).expect("valid");
    assert!(out.contains("dim = 0.3\n"), "{out}");
  }

  #[test]
  fn wallpaper_path_with_backslashes_round_trips() {
    let w = Wallpaper {
      image: r"C:\Users\me\sea.jpg".into(),
      dim: 0.0,
    };
    let out = set_wallpaper("", Some(&w)).expect("valid");
    assert_eq!(
      Config::parse(&out)
        .expect("valid")
        .wallpaper
        .expect("set")
        .image,
      w.image
    );
  }

  #[test]
  fn set_window_writes_and_reads_back() {
    let look = WindowLook {
      opacity: Some(0.6),
      blur: true,
    };
    let out = set_window(HAND_WRITTEN, &look).expect("valid");
    assert!(out.starts_with("# my settings\ntheme = \"default\" # pinned\n"));
    assert_eq!(Config::parse(&out).expect("valid").window, look);
  }

  #[test]
  fn toggling_blur_preserves_the_existing_opacity() {
    let text = "[window]\nopacity = 0.999 # almost opaque\nblur = false\n";
    let mut look = Config::parse(text).expect("valid").window;
    look.blur = true;
    let out = set_window(text, &look).expect("valid");
    assert_eq!(
      out,
      "[window]\nopacity = 0.999 # almost opaque\nblur = true\n"
    );
    assert_eq!(Config::parse(&out).expect("valid").window, look);
  }

  #[test]
  fn set_window_default_removes_the_table() {
    let look = WindowLook {
      opacity: Some(0.6),
      blur: false,
    };
    let with = set_window("", &look).expect("valid");
    assert_eq!(
      set_window(&with, &WindowLook::default())
        .expect("valid")
        .trim(),
      ""
    );
  }

  #[test]
  fn unparsable_text_is_an_error_not_a_rewrite() {
    assert!(set_theme("theme = = \"x\"", &ThemeChoice::default()).is_err());
    assert!(set_wallpaper("theme = = \"x\"", None).is_err());
  }

  #[test]
  fn taking_another_actions_key_leaves_it_with_none() {
    let config = Config::parse("").expect("valid");
    let split = config
      .keys
      .binding(Action::SplitRight)
      .cloned()
      .expect("split right has a default key");
    let changes = config
      .keys
      .changes_for(Action::NewTab, KeySetting::Key(split.clone()));
    let out = set_keys(HAND_WRITTEN, &changes).expect("valid");
    assert!(out.contains("# my settings"));
    let read = Config::parse(&out).expect("valid").keys;
    let mut in_memory = config.keys.clone();
    for (action, setting) in &changes {
      in_memory.set(*action, setting);
    }
    for keys in [read, in_memory] {
      assert_eq!(keys.binding(Action::NewTab), Some(&split));
      assert_eq!(keys.binding(Action::SplitRight), None);
    }
  }

  #[test]
  fn changing_a_shortcut_keeps_the_others_of_an_inline_table() {
    let text = "ui_font = \"Inter\"\n# my keys\n\
                keys = { new_tab = \"ctrl-alt-y\", close_tab = \"\" } # mine\n\n[theme]\ndark = \"nord\"\n";
    let split = parse_binding("ctrl-alt-u").expect("a key");
    let changes = [(Action::SplitRight, KeySetting::Key(split.clone()))];
    let out = set_keys(text, &changes).expect("valid");
    let read = Config::parse(&out).expect("valid");
    let new_tab = parse_binding("ctrl-alt-y").expect("a key");
    assert_eq!(read.keys.binding(Action::NewTab), Some(&new_tab));
    assert_eq!(read.keys.binding(Action::CloseTab), None);
    assert_eq!(read.keys.binding(Action::SplitRight), Some(&split));
    assert_eq!(read.theme.dark, "nord");
    assert!(out.contains("# my keys\n[keys] # mine\n"), "{out}");
  }

  #[test]
  fn going_back_to_the_default_removes_the_line_and_the_empty_table() {
    let text = "theme = \"default\"\n\n[keys]\nnew_tab = \"ctrl-alt-y\"\n";
    let keys = Config::parse(text).expect("valid").keys;
    let default = Keymap::defaults().binding(Action::NewTab).cloned();
    let as_key = KeySetting::Key(default.clone().expect("new tab has a default key"));
    let changes = keys.changes_for(Action::NewTab, as_key);
    assert_eq!(changes, vec![(Action::NewTab, KeySetting::Default)]);
    let out = set_keys(text, &changes).expect("valid");
    assert!(!out.contains("keys"));
    let read = Config::parse(&out).expect("valid").keys;
    assert_eq!(read.binding(Action::NewTab), default.as_ref());
  }

  #[test]
  fn binding_text_reads_back_as_the_same_press() {
    for text in [
      "cmd--",
      "ctrl-shift-]",
      "alt-enter",
      "ctrl-alt-shift-cmd-f5",
    ] {
      let press: KeyPress = parse_binding(text).expect("valid");
      assert_eq!(parse_binding(&press.binding_text()), Ok(press));
    }
  }

  #[test]
  fn set_font_writes_and_reads_back_and_the_default_removes_it() {
    let font = FontConfig {
      family: "Menlo".into(),
      size: 15.0,
      line_height: 20.0,
      weight: crate::Weight::Medium,
    };
    let out = set_font(HAND_WRITTEN, &font).expect("valid");
    assert!(out.contains("# my settings"));
    assert_eq!(Config::parse(&out).expect("valid").font, font);
    let back = set_font(&out, &Config::defaults().font).expect("valid");
    assert!(!back.contains("[font]"));
    assert_eq!(
      Config::parse(&back).expect("valid").font,
      Config::defaults().font
    );
  }

  #[test]
  fn the_graph_view_is_on_until_the_file_turns_it_off() {
    assert!(Config::parse(HAND_WRITTEN).expect("valid").graph_view);
    let off = set_graph_view(HAND_WRITTEN, false).expect("valid");
    assert!(!Config::parse(&off).expect("valid").graph_view);
    assert_eq!(set_graph_view(&off, true).expect("valid"), HAND_WRITTEN);
  }

  #[test]
  fn selecting_copies_only_once_the_file_turns_it_on() {
    assert!(!Config::parse(HAND_WRITTEN).expect("valid").copy_on_select);
    let on = set_copy_on_select(HAND_WRITTEN, true).expect("valid");
    assert!(Config::parse(&on).expect("valid").copy_on_select);
    assert_eq!(set_copy_on_select(&on, false).expect("valid"), HAND_WRITTEN);
  }

  #[test]
  fn updates_are_looked_for_until_the_file_turns_it_off() {
    assert!(
      Config::parse(HAND_WRITTEN)
        .expect("valid")
        .check_for_updates
    );
    let off = set_check_for_updates(HAND_WRITTEN, false).expect("valid");
    assert!(!Config::parse(&off).expect("valid").check_for_updates);
    assert_eq!(
      set_check_for_updates(&off, true).expect("valid"),
      HAND_WRITTEN
    );
  }

  #[test]
  fn set_notifications_writes_and_removes_the_table() {
    let quiet = Notifications {
      done: false,
      ..Notifications::default()
    };
    let out = set_notifications(HAND_WRITTEN, &quiet).expect("valid");
    assert_eq!(Config::parse(&out).expect("valid").notifications, quiet);
    assert!(out.contains("# my settings"));
    for sound in Sound::ALL {
      let on = Notifications { sound, ..quiet };
      let out = set_notifications(HAND_WRITTEN, &on).expect("valid");
      assert_eq!(Config::parse(&out).expect("valid").notifications, on);
    }
    let back = set_notifications(&out, &Notifications::default()).expect("valid");
    assert_eq!(back, HAND_WRITTEN);
  }

  #[test]
  fn set_new_terminal_folder_writes_and_removes_the_line() {
    let folder = Path::new("/srv/my code");
    let out = set_new_terminal_folder(HAND_WRITTEN, Some(folder)).expect("valid");
    let read = Config::parse(&out).expect("valid").new_terminal_folder;
    assert_eq!(read.as_deref(), Some(folder));
    assert_eq!(
      set_new_terminal_folder(&out, None).expect("valid"),
      HAND_WRITTEN
    );
    let empty = Config::parse("new_terminal_folder = \"\"").expect("valid");
    assert_eq!(empty.new_terminal_folder, None);
  }

  #[test]
  fn set_editor_writes_and_removes_the_line() {
    let out = set_editor(HAND_WRITTEN, Some("VS Code")).expect("valid");
    assert_eq!(
      Config::parse(&out).expect("valid").editor.as_deref(),
      Some("VS Code")
    );
    assert_eq!(set_editor(&out, None).expect("valid"), HAND_WRITTEN);
    assert_eq!(Config::parse("editor = \"\"").expect("valid").editor, None);
  }

  #[test]
  fn set_ui_font_writes_and_removes_the_line() {
    let out = set_ui_font(HAND_WRITTEN, Some("Inter")).expect("valid");
    assert_eq!(
      Config::parse(&out).expect("valid").ui_font.as_deref(),
      Some("Inter")
    );
    assert!(out.contains("# my settings"));
    let back = set_ui_font(&out, None).expect("valid");
    assert!(!back.contains("ui_font"));
    assert_eq!(Config::parse(&back).expect("valid").ui_font, None);
  }
}
