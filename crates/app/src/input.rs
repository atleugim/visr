//! GPUI keystrokes, the mouse and dropped files, as the input the terminal program expects.

use std::path::{Path, PathBuf};

use gpui::{Keystroke, MouseButton};
use term::keys::{Key, Mods, encode};
use term::mouse::Button;

/// The systems whose keyboards and shells differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Platform {
  MacOs,
  Windows,
}

impl Platform {
  const CURRENT: Self = if cfg!(windows) {
    Self::Windows
  } else {
    Self::MacOs
  };
}

/// `None` when the keystroke isn't for the key-down path: platform shortcuts (cmd on macOS),
/// a modifier on its own, or text, which the input handler types so IME and dead keys work.
pub(crate) fn keystroke_bytes(keystroke: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
  keystroke_bytes_with(keystroke, app_cursor, Platform::CURRENT)
}

fn keystroke_bytes_with(
  keystroke: &Keystroke,
  app_cursor: bool,
  platform: Platform,
) -> Option<Vec<u8>> {
  if platform == Platform::MacOs
    && let Some(bytes) = macos_editing_key(keystroke)
  {
    return Some(bytes.to_vec());
  }
  let modifiers = keystroke.modifiers;
  if modifiers.platform {
    return None;
  }
  let mods = Mods {
    ctrl: modifiers.control,
    alt: modifiers.alt,
    shift: modifiers.shift,
  };
  if let Some(key) = named_key(&keystroke.key) {
    return Some(encode(key, mods, app_cursor));
  }
  if is_composed(keystroke, platform) {
    return None;
  }
  let c = match keystroke.key.as_str() {
    "space" => ' ',
    key => {
      let mut chars = key.chars();
      match (chars.next(), chars.next()) {
        (Some(c), None) => c,
        _ => return None,
      }
    }
  };
  Some(encode(Key::Char(c), mods, app_cursor))
}

/// The keys that move and delete by word and by line in every macOS text field, as the control
/// keys shells have for the same. The usual codes for them mean nothing to zsh, macOS's shell.
/// These are the ones Ghostty sends.
fn macos_editing_key(keystroke: &Keystroke) -> Option<&'static [u8]> {
  let modifiers = keystroke.modifiers;
  if modifiers.control || modifiers.shift {
    return None;
  }
  match (modifiers.platform, modifiers.alt, keystroke.key.as_str()) {
    (true, false, "backspace") => Some(b"\x15"),
    (true, false, "left") => Some(b"\x01"),
    (true, false, "right") => Some(b"\x05"),
    (false, true, "left") => Some(b"\x1bb"),
    (false, true, "right") => Some(b"\x1bf"),
    _ => None,
  }
}

/// Whether the keystroke typed text, which the input handler takes, rather than a key for the
/// program. Composed text wins over meta, so option-2 types @ on Latin American Mac layouts. With
/// ctrl held it is a control key, except for AltGr on Windows, which reports it as ctrl+alt:
/// there a character the key doesn't already name (ignoring the case shift makes) is text.
fn is_composed(keystroke: &Keystroke, platform: Platform) -> bool {
  let modifiers = keystroke.modifiers;
  keystroke.key_char.as_deref().is_some_and(|typed| {
    if !modifiers.control {
      return true;
    }
    platform == Platform::Windows && modifiers.alt && !typed.eq_ignore_ascii_case(&keystroke.key)
  })
}

/// Files dropped on a terminal, as text to type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DroppedPaths {
  /// The paths, ready for a shell, with a space after each so the next drop starts a new word.
  pub(crate) text: String,
  /// The names of the files whose paths can't be typed safely.
  pub(crate) left_out: Vec<String>,
}

pub(crate) fn dropped_paths(paths: &[PathBuf]) -> DroppedPaths {
  dropped_paths_with(paths, Platform::CURRENT)
}

fn dropped_paths_with(paths: &[PathBuf], platform: Platform) -> DroppedPaths {
  let mut dropped = DroppedPaths {
    text: String::new(),
    left_out: Vec::new(),
  };
  for path in paths {
    if let Some(quoted) = quoted_path(path, platform) {
      dropped.text.push_str(&quoted);
      dropped.text.push(' ');
    } else {
      let name = path.file_name().unwrap_or(path.as_os_str());
      dropped
        .left_out
        .push(name.to_string_lossy().replace(char::is_control, " "));
    }
  }
  dropped
}

/// What to tell the person about dropped files that weren't typed; `None` when all were.
pub(crate) fn left_out_message(names: &[String]) -> Option<String> {
  match names {
    [] => None,
    [name] => Some(format!(
      "\"{name}\" was left out because a shell could misread its path. Rename it and drop it again."
    )),
    names => Some(format!(
      "{} files were left out because a shell could misread their paths. Rename them and drop them \
       again.",
      names.len()
    )),
  }
}

/// A path as one word of a shell command. `None` when it can't be typed safely: a control
/// character in a name, such as a line break, would act as a key press, and on Windows some names
/// have no quoting that both PowerShell and cmd respect.
fn quoted_path(path: &Path, platform: Platform) -> Option<String> {
  let path = path.to_str()?;
  if path.chars().any(char::is_control) {
    return None;
  }
  Some(match platform {
    Platform::MacOs => {
      let mut quoted = String::with_capacity(path.len());
      for c in path.chars() {
        if "\\ ()[]{}<>\"'`!#$&;|*?".contains(c) {
          quoted.push('\\');
        }
        quoted.push(c);
      }
      quoted
    }
    // Between two percent signs cmd sees a variable, which it replaces even inside quotes. The ones
    // the shell has can't be seen from here.
    Platform::Windows if path.matches('%').count() > 1 => return None,
    // PowerShell expands these inside double quotes, and takes curly quotes for straight ones. The
    // single quotes that would keep them mean nothing to cmd, which would split the path at spaces.
    Platform::Windows if path.contains(['$', '`', '\u{201c}', '\u{201d}', '\u{201e}']) => {
      return None;
    }
    Platform::Windows
      if path.contains(|c: char| !c.is_alphanumeric() && !r"\/:._-~".contains(c)) =>
    {
      format!("\"{path}\"")
    }
    Platform::Windows => path.to_string(),
  })
}

/// What the keymap matches against: the key's name and exactly which modifiers were held.
pub(crate) fn key_press(keystroke: &Keystroke) -> config::KeyPress {
  let modifiers = keystroke.modifiers;
  config::KeyPress {
    key: keystroke.key.clone(),
    ctrl: modifiers.control,
    alt: modifiers.alt,
    shift: modifiers.shift,
    platform: modifiers.platform,
  }
}

/// The `(row, col)` under a point in the terminal, clamped to the grid; `size` is `(cols, rows)`.
pub(crate) fn cell_at(
  x: f32,
  y: f32,
  cell_width: f32,
  line_height: f32,
  size: (u16, u16),
) -> (usize, usize) {
  let (cols, rows) = size;
  let clamp = |value: f32, cells: u16| (value.max(0.0) as usize).min(cells as usize - 1);
  (clamp(y / line_height, rows), clamp(x / cell_width, cols))
}

/// Adds up wheel deltas, which trackpads send in fractions of a line.
#[derive(Debug, Default)]
pub(crate) struct Wheel {
  remainder: f32,
}

impl Wheel {
  /// Whole lines to scroll for this delta in pixels; positive is up, into history.
  pub(crate) fn lines(&mut self, delta: f32, line_height: f32) -> i32 {
    self.remainder += delta;
    let lines = (self.remainder / line_height).trunc();
    self.remainder -= lines * line_height;
    lines as i32
  }
}

/// The button a terminal program can hear about. `None` for the ones that go back and forward.
pub(crate) fn button(button: MouseButton) -> Option<Button> {
  match button {
    MouseButton::Left => Some(Button::Left),
    MouseButton::Middle => Some(Button::Middle),
    MouseButton::Right => Some(Button::Right),
    MouseButton::Navigate(_) => None,
  }
}

/// The mouse buttons held down whose press the program was told about: it has to hear of each
/// one's release, and of no other's.
#[derive(Debug, Default)]
pub(crate) struct ReportedButtons {
  /// The last one pressed is at the end.
  held: Vec<Button>,
  /// The `(row, col)` the mouse was last over.
  cell: (usize, usize),
}

impl ReportedButtons {
  pub(crate) fn any(&self) -> bool {
    !self.held.is_empty()
  }

  pub(crate) fn press(&mut self, button: Button, cell: (usize, usize)) {
    self.held.retain(|held| *held != button);
    self.held.push(button);
    self.cell = cell;
  }

  /// The button to report as dragging, once the mouse is over another cell.
  pub(crate) fn drag_to(&mut self, cell: (usize, usize)) -> Option<Button> {
    let button = *self.held.last()?;
    (std::mem::replace(&mut self.cell, cell) != cell).then_some(button)
  }

  /// Whether the program was told about `button`'s press, so it has to hear that it went up.
  pub(crate) fn release(&mut self, button: Button) -> bool {
    let held = self.held.len();
    self.held.retain(|held| *held != button);
    self.held.len() < held
  }
}

fn named_key(key: &str) -> Option<Key> {
  let named = match key {
    "enter" => Key::Enter,
    "backspace" => Key::Backspace,
    "tab" => Key::Tab,
    "escape" => Key::Escape,
    "up" => Key::Up,
    "down" => Key::Down,
    "left" => Key::Left,
    "right" => Key::Right,
    "home" => Key::Home,
    "end" => Key::End,
    "pageup" => Key::PageUp,
    "pagedown" => Key::PageDown,
    "insert" => Key::Insert,
    "delete" => Key::Delete,
    _ => return key.strip_prefix('f')?.parse().ok().map(Key::F),
  };
  Some(named)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn bytes(keystroke: &'static str, platform: Platform) -> Option<Vec<u8>> {
    let keystroke = Keystroke::parse(keystroke).expect("valid");
    keystroke_bytes_with(&keystroke, false, platform)
  }

  #[test]
  fn macos_editing_keys_reach_the_shell_as_the_ones_it_knows() {
    for (keystroke, expected) in [
      ("alt-backspace", &b"\x1b\x7f"[..]),
      ("cmd-backspace", b"\x15"),
      ("cmd-left", b"\x01"),
      ("cmd-right", b"\x05"),
      ("alt-left", b"\x1bb"),
      ("alt-right", b"\x1bf"),
      // With another modifier the key is the program's.
      ("alt-shift-left", b"\x1b[1;4D"),
    ] {
      assert_eq!(
        bytes(keystroke, Platform::MacOs).as_deref(),
        Some(expected),
        "{keystroke}"
      );
    }
    assert_eq!(bytes("cmd-k", Platform::MacOs), None);
  }

  #[test]
  fn each_reported_button_is_released_once() {
    let mut reported = ReportedButtons::default();
    reported.press(Button::Left, (0, 0));
    // The right button went down with Shift held, so the program knows nothing of it.
    assert!(!reported.release(Button::Right));
    reported.press(Button::Right, (0, 0));
    assert!(reported.release(Button::Right));
    assert!(reported.any());
    assert!(reported.release(Button::Left));
    assert!(!reported.release(Button::Left));
    assert!(!reported.any());
  }

  #[test]
  fn a_drag_is_reported_once_for_each_cell() {
    let mut reported = ReportedButtons::default();
    assert_eq!(reported.drag_to((1, 1)), None);
    reported.press(Button::Left, (0, 0));
    assert_eq!(reported.drag_to((0, 0)), None);
    assert_eq!(reported.drag_to((0, 1)), Some(Button::Left));
    assert_eq!(reported.drag_to((0, 1)), None);
  }

  #[test]
  fn windows_keeps_its_own_editing_keys() {
    for (keystroke, expected) in [
      ("alt-backspace", &b"\x1b\x7f"[..]),
      ("ctrl-backspace", b"\x08"),
      ("ctrl-left", b"\x1b[1;5D"),
      ("alt-left", b"\x1b[1;3D"),
    ] {
      assert_eq!(
        bytes(keystroke, Platform::Windows).as_deref(),
        Some(expected),
        "{keystroke}"
      );
    }
    assert_eq!(bytes("cmd-backspace", Platform::Windows), None);
  }

  #[test]
  fn dropped_files_are_typed_as_quoted_paths() {
    let typed = |paths: &[&str], platform| {
      let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
      dropped_paths_with(&paths, platform).text
    };
    assert_eq!(
      typed(
        &["/a/Captura de pantalla (1).png", "/b/ñ.png"],
        Platform::MacOs
      ),
      r"/a/Captura\ de\ pantalla\ \(1\).png /b/ñ.png "
    );
    assert_eq!(
      typed(&["/a/$(x)'.png"], Platform::MacOs),
      r"/a/\$\(x\)\'.png "
    );
    assert_eq!(
      typed(&[r"C:\a\b.png", r"C:\a b\c.png"], Platform::Windows),
      r#"C:\a\b.png "C:\a b\c.png" "#
    );
    assert_eq!(
      typed(&[r"C:\it's.png"], Platform::Windows),
      r#""C:\it's.png" "#
    );
    assert_eq!(
      typed(&[r"C:\a&calc&.png"], Platform::Windows),
      r#""C:\a&calc&.png" "#
    );
    // No quotes keep these as they are in both PowerShell and cmd.
    assert_eq!(
      typed(
        &[r"C:\a$&calc&.png", r"C:\a$b c.png", r"C:\b.png"],
        Platform::Windows
      ),
      r"C:\b.png "
    );
    // Quotes don't keep cmd from expanding a variable, and any name can be one.
    assert_eq!(
      typed(
        &[r"C:\%DROPVAR%.png", r"C:\a%20b%20c.png", r"C:\50%.png"],
        Platform::Windows
      ),
      r#""C:\50%.png" "#
    );
    // A line break would run what was typed before it.
    assert_eq!(
      typed(&["/a/b\nrm.png", "/c.png"], Platform::MacOs),
      "/c.png "
    );
  }

  #[test]
  fn files_left_out_of_a_drop_are_named() {
    let dropped = dropped_paths_with(
      &[PathBuf::from("/a/b\nrm.png"), PathBuf::from("/c.png")],
      Platform::MacOs,
    );
    assert_eq!(dropped.left_out, ["b rm.png"]);
    let message = left_out_message(&dropped.left_out).expect("one was left out");
    assert!(message.starts_with("\"b rm.png\" was left out"));
    assert_eq!(left_out_message(&[]), None);
  }
}
