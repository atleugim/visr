//! GPUI keystrokes, the mouse and dropped files, as the input the terminal program expects.

use std::path::{Path, PathBuf};

use gpui::{Keystroke, Modifiers, MouseButton};
use term::keys::{Key, KeyModes, Mods, encode};
use term::mouse::Button;
use term::screen::{Half, MouseMode, Screen};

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
/// `base` is what `shifted_base` says of the keystroke.
pub(crate) fn keystroke_bytes(
  keystroke: &Keystroke,
  base: Option<char>,
  modes: KeyModes,
) -> Option<Vec<u8>> {
  keystroke_bytes_with(keystroke, base, modes, Platform::CURRENT)
}

/// The own character of a key pressed with ctrl or alt, when GPUI names it by the one it types with
/// shift and drops the shift, as it does with symbols. `held` is what is really held down.
/// `unshifted` finds that character; when it can't, the typed one stands for the key, so that the
/// shift still reaches the program.
pub(crate) fn shifted_base(
  keystroke: &Keystroke,
  held: Modifiers,
  unshifted: impl Fn(char) -> Option<char>,
) -> Option<char> {
  let modifiers = keystroke.modifiers;
  if !held.shift || modifiers.shift || !(modifiers.control || modifiers.alt) {
    return None;
  }
  let typed = single_char(&keystroke.key)?;
  Some(unshifted(typed).unwrap_or(typed))
}

fn keystroke_bytes_with(
  keystroke: &Keystroke,
  base: Option<char>,
  modes: KeyModes,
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
    return Some(encode(key, mods, modes));
  }
  if is_composed(keystroke, platform) {
    return None;
  }
  let c = match keystroke.key.as_str() {
    "space" => ' ',
    key => single_char(key)?,
  };
  let key = match base {
    Some(base) => Key::Shifted { base, typed: c },
    None => Key::Char(c),
  };
  Some(encode(key, mods, modes))
}

fn single_char(key: &str) -> Option<char> {
  let mut chars = key.chars();
  chars.next().filter(|_| chars.next().is_none())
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

/// The press as `keys` knows it. GPUI names a symbol or digit pressed with shift by the character
/// it types and drops the shift, so on Windows Ctrl+Shift+, arrives as Ctrl+<, while the keymap
/// writes `ctrl-shift-,`. The press as GPUI names it wins when it is bound, so `ctrl-+` and keys
/// recorded that way still match. `base` is what `shifted_base` says of the keystroke.
pub(crate) fn bound_press(
  keystroke: &Keystroke,
  base: Option<char>,
  keys: &config::Keymap,
) -> config::KeyPress {
  let press = key_press(keystroke);
  let Some(base) = base.filter(|base| single_char(&keystroke.key) != Some(*base)) else {
    return press;
  };
  let unshifted = config::KeyPress {
    key: base.to_string(),
    shift: true,
    ..press.clone()
  };
  if keys.action(&press).is_none() && keys.action(&unshifted).is_some() {
    unshifted
  } else {
    press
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

/// Which half of its cell a point `x` pixels into the terminal is on. Past the last column it is
/// the right half of that column.
pub(crate) fn half_at(x: f32, cell_width: f32, cols: u16) -> Half {
  let cells = x.max(0.0) / cell_width;
  let past_middle = cells >= f32::from(cols) || cells.fract() >= 0.5;
  if past_middle { Half::Right } else { Half::Left }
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

/// The mouse buttons pressed on a terminal and still down. A program has to hear of the release of
/// each press it was told about, and of no other.
#[derive(Debug, Default)]
pub(crate) struct PressedButtons {
  /// The last one pressed is at the end.
  pressed: Vec<PressedButton>,
  /// The `(row, col)` the mouse was last over.
  cell: (usize, usize),
}

/// One button held down on a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PressedButton {
  pub(crate) button: Button,
  /// Whether the program was told about the press.
  pub(crate) reported: bool,
}

impl PressedButtons {
  pub(crate) fn any_reported(&self) -> bool {
    self.pressed.iter().any(|pressed| pressed.reported)
  }

  pub(crate) fn press(&mut self, new: PressedButton, cell: (usize, usize)) {
    self.pressed.retain(|pressed| pressed.button != new.button);
    self.pressed.push(new);
    self.cell = cell;
  }

  /// Notes a button that went down outside the terminal while another is held on it, so its release
  /// isn't taken for the held one's.
  pub(crate) fn press_elsewhere(&mut self, button: Button) {
    if !self.pressed.is_empty() {
      // Beside the held one, even under the same name: ctrl and the left button is a right one too.
      self.pressed.push(PressedButton {
        button,
        reported: false,
      });
    }
  }

  /// The button to report as dragging, once the mouse is over another cell.
  pub(crate) fn drag_to(&mut self, cell: (usize, usize)) -> Option<Button> {
    let dragging = self.pressed.iter().rfind(|pressed| pressed.reported)?;
    (std::mem::replace(&mut self.cell, cell) != cell).then_some(dragging.button)
  }

  /// The press that `button` going up ends. `None` when it began somewhere else.
  pub(crate) fn release(&mut self, button: Button) -> Option<PressedButton> {
    self.release_on(button, Platform::CURRENT)
  }

  fn release_on(&mut self, button: Button, platform: Platform) -> Option<PressedButton> {
    let find = |button| {
      self
        .pressed
        .iter()
        .rposition(|pressed| pressed.button == button)
    };
    // On macOS GPUI calls the left button right while ctrl is held, so a press can end under the
    // other name when ctrl went down or up in between.
    let other_name = match (platform, button) {
      (Platform::MacOs, Button::Left) => Some(Button::Right),
      (Platform::MacOs, Button::Right) => Some(Button::Left),
      _ => None,
    };
    let index = find(button).or_else(|| find(other_name?))?;
    Some(self.pressed.remove(index))
  }
}

/// How to tell the program about the mouse, if it asked. Shift keeps the mouse for selecting text,
/// as other terminals do.
pub(crate) fn mouse_for_program(screen: &Screen, modifiers: Modifiers) -> Option<MouseMode> {
  screen.mouse().filter(|_| !modifiers.shift)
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

  #[test]
  fn the_half_of_a_cell_turns_at_its_middle() {
    let half = |x| half_at(x, 10.0, 4);
    assert_eq!(half(-3.0), Half::Left);
    assert_eq!(half(14.9), Half::Left);
    assert_eq!(half(15.0), Half::Right);
    assert_eq!(half(41.0), Half::Right);
  }

  fn bytes(keystroke: &'static str, platform: Platform) -> Option<Vec<u8>> {
    let keystroke = Keystroke::parse(keystroke).expect("valid");
    keystroke_bytes_with(&keystroke, None, KeyModes::default(), platform)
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
  fn a_symbol_with_shift_finds_the_shortcut_written_with_its_own_key() {
    use config::{Action, KeySetting, Keymap};
    let press = |text| key_press(&Keystroke::parse(text).expect("valid"));
    let mut keys = Keymap::defaults();
    for (action, text) in [
      (Action::OpenSettings, "ctrl-shift-,"),
      (Action::IncreaseFontSize, "ctrl-+"),
      (Action::DecreaseFontSize, "ctrl-shift-="),
    ] {
      keys.set(action, &KeySetting::Key(press(text)));
    }
    for (keystroke, base, expected) in [
      // What GPUI says of Ctrl+Shift+, on Windows.
      ("ctrl-<", Some(','), "ctrl-shift-,"),
      // As GPUI names it wins when both are bound.
      ("ctrl-+", Some('='), "ctrl-+"),
      // Nothing is bound to either: kept as GPUI names it.
      ("ctrl-:", Some(';'), "ctrl-:"),
      // The system couldn't tell the key.
      ("ctrl-<", Some('<'), "ctrl-<"),
      ("ctrl-<", None, "ctrl-<"),
    ] {
      let pressed = Keystroke::parse(keystroke).expect("valid");
      assert_eq!(
        bound_press(&pressed, base, &keys),
        press(expected),
        "{keystroke} {base:?}"
      );
    }
  }

  #[test]
  fn a_symbol_with_shift_reaches_a_program_that_tells_keys_apart() {
    let modes = KeyModes {
      disambiguate: true,
      ..KeyModes::default()
    };
    let sent = |keystroke: &Keystroke, held, base| {
      let base = shifted_base(keystroke, held, |_| base);
      keystroke_bytes_with(keystroke, base, modes, Platform::MacOs)
        .map(|bytes| String::from_utf8(bytes).expect("ASCII"))
    };
    let key = |text| Keystroke::parse(text).expect("valid");
    let shift = Modifiers::shift();
    for (keystroke, held, base, expected) in [
      ("ctrl-?", shift, Some('/'), "\x1b[47;6u"),
      ("ctrl-alt-?", shift, Some('/'), "\x1b[47;8u"),
      // The system can't tell the key, or it types the same with shift, as on a number pad.
      ("ctrl-&", shift, None, "\x1b[38;6u"),
      ("ctrl-+", shift, Some('+'), "\x1b[43;6u"),
      ("ctrl-+", Modifiers::default(), Some('='), "\x1b[43;5u"),
      ("ctrl-shift-c", shift, Some('x'), "\x1b[99;6u"),
      ("shift-enter", shift, Some('x'), "\x1b[13;2u"),
    ] {
      assert_eq!(
        sent(&key(keystroke), held, base).as_deref(),
        Some(expected),
        "{keystroke}"
      );
    }
    // Option composes text on macOS, which the input handler types.
    let composed = Keystroke {
      key_char: Some("¿".into()),
      ..key("alt-?")
    };
    assert_eq!(sent(&composed, shift, Some('/')), None);
  }

  const LEFT: PressedButton = PressedButton {
    button: Button::Left,
    reported: true,
  };
  const RIGHT: PressedButton = PressedButton {
    button: Button::Right,
    reported: true,
  };

  #[test]
  fn each_button_ends_its_own_press_once() {
    // Pressed with Shift held, so the program knows nothing of it.
    let unreported = PressedButton {
      reported: false,
      ..RIGHT
    };
    for platform in [Platform::MacOs, Platform::Windows] {
      for right in [RIGHT, unreported] {
        let mut pressed = PressedButtons::default();
        pressed.press(LEFT, (0, 0));
        pressed.press(right, (0, 0));
        assert_eq!(pressed.release_on(Button::Right, platform), Some(right));
        assert!(pressed.any_reported());
        assert_eq!(pressed.release_on(Button::Left, platform), Some(LEFT));
        assert_eq!(pressed.release_on(Button::Left, platform), None);
        assert!(!pressed.any_reported());
      }
    }
  }

  #[test]
  fn on_macos_a_press_ends_under_the_name_ctrl_gives_its_button() {
    for (press, release) in [(LEFT, Button::Right), (RIGHT, Button::Left)] {
      let mut pressed = PressedButtons::default();
      pressed.press(press, (0, 0));
      assert_eq!(pressed.release_on(release, Platform::Windows), None);
      assert_eq!(pressed.release_on(release, Platform::MacOs), Some(press));
    }
  }

  #[test]
  fn a_click_elsewhere_leaves_the_held_button_alone() {
    for platform in [Platform::MacOs, Platform::Windows] {
      let mut pressed = PressedButtons::default();
      pressed.press_elsewhere(Button::Right);
      assert_eq!(pressed.release_on(Button::Right, platform), None);
      pressed.press(LEFT, (0, 0));
      pressed.press_elsewhere(Button::Right);
      let elsewhere = pressed.release_on(Button::Right, platform);
      assert!(elsewhere.is_some_and(|press| !press.reported));
      assert_eq!(pressed.release_on(Button::Left, platform), Some(LEFT));
    }
  }

  #[test]
  fn a_click_elsewhere_with_the_same_name_keeps_the_held_press() {
    // Ctrl and left, held as right after ctrl goes up, and then a real right click elsewhere.
    let mut pressed = PressedButtons::default();
    pressed.press(RIGHT, (0, 0));
    pressed.press_elsewhere(Button::Right);
    let elsewhere = pressed.release_on(Button::Right, Platform::MacOs);
    assert!(elsewhere.is_some_and(|press| !press.reported));
    assert_eq!(
      pressed.release_on(Button::Left, Platform::MacOs),
      Some(RIGHT)
    );
  }

  #[test]
  fn a_drag_is_reported_once_for_each_cell() {
    let mut pressed = PressedButtons::default();
    assert_eq!(pressed.drag_to((1, 1)), None);
    pressed.press(LEFT, (0, 0));
    assert_eq!(pressed.drag_to((0, 0)), None);
    assert_eq!(pressed.drag_to((0, 1)), Some(Button::Left));
    assert_eq!(pressed.drag_to((0, 1)), None);
  }

  #[test]
  fn a_program_gets_the_mouse_it_asked_for_unless_shift_is_held() {
    let mut screen = Screen::new(20, 3);
    assert_eq!(mouse_for_program(&screen, Modifiers::default()), None);
    screen.feed(b"\x1b[?1002h");
    assert!(mouse_for_program(&screen, Modifiers::default()).is_some());
    assert_eq!(mouse_for_program(&screen, Modifiers::shift()), None);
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
