//! Rewrites single settings in config.toml text, keeping everything else.

use toml_edit::{Decor, DocumentMut, Item, Table, Value, value};

use crate::{ConfigError, ThemeChoice, Wallpaper, WindowLook};

/// Sets or removes the `theme` line. `System` removes it so the theme follows the system.
pub fn set_theme(text: &str, choice: &ThemeChoice) -> Result<String, ConfigError> {
  let mut doc = parse(text)?;
  match choice {
    ThemeChoice::System => remove_keeping_comment(&mut doc, "theme"),
    ThemeChoice::Named(name) => set_value(doc.as_table_mut(), "theme", name.as_str().into()),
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
  let above = root
    .key(key)
    .and_then(|k| k.leaf_decor().prefix()?.as_str())
    .map(str::to_owned);
  root.remove(key);
  let Some(above) = above.filter(|text| !text.trim().is_empty()) else {
    return;
  };
  let Some(next) = root.iter().next().map(|(name, _)| name.to_owned()) else {
    let trailing = format!("{above}{}", doc.trailing().as_str().unwrap_or_default());
    doc.set_trailing(trailing);
    return;
  };
  let root = doc.as_table_mut();
  if let Some(Item::Table(table)) = root.get_mut(&next) {
    prepend_comment(table.decor_mut(), &above);
  } else if let Some(mut key) = root.key_mut(&next) {
    prepend_comment(key.leaf_decor_mut(), &above);
  }
}

fn prepend_comment(decor: &mut Decor, above: &str) {
  let rest = decor.prefix().and_then(|p| p.as_str()).unwrap_or_default();
  decor.set_prefix(format!("{above}{rest}"));
}

/// Two decimals, so `0.1 + 0.2` is written as `0.3` and not `0.30000000000000004`.
fn rounded(value: f32) -> f64 {
  (f64::from(value) * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Config;

  const HAND_WRITTEN: &str =
    "# my settings\ntheme = \"default\" # pinned\n\n[keys]\nnew_tab = \"cmd-t\"\n";

  #[test]
  fn set_theme_system_removes_only_the_theme_line() {
    let out = set_theme(HAND_WRITTEN, &ThemeChoice::System).expect("valid");
    assert!(!out.contains("theme ="));
    assert!(out.contains("# my settings") && out.contains("new_tab = \"cmd-t\""));
  }

  #[test]
  fn set_theme_named_replaces_the_value() {
    let out = set_theme(HAND_WRITTEN, &ThemeChoice::Named("custom".into())).expect("valid");
    assert!(out.contains("theme = \"custom\""));
    assert!(out.contains("# my settings"));
  }

  #[test]
  fn set_theme_named_keeps_the_trailing_comment() {
    let out = set_theme(HAND_WRITTEN, &ThemeChoice::Named("custom".into())).expect("valid");
    assert!(out.contains("theme = \"custom\" # pinned"));
  }

  #[test]
  fn set_theme_named_adds_the_key_when_missing() {
    let out = set_theme(
      "[keys]\nnew_tab = \"cmd-t\"\n",
      &ThemeChoice::Named("x".into()),
    )
    .expect("valid");
    assert_eq!(
      Config::parse(&out).expect("valid").theme,
      ThemeChoice::Named("x".into())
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
    assert!(set_theme("theme = = \"x\"", &ThemeChoice::System).is_err());
    assert!(set_wallpaper("theme = = \"x\"", None).is_err());
  }
}
