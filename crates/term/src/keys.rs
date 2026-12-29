//! Keys to the bytes a program in a terminal expects: the xterm encoding, or the kitty keyboard
//! protocol when the program turns it on.

/// A key a terminal program can receive, independent of any UI framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
  Char(char),
  /// A key pressed with ctrl or alt, and with shift, which types another character than its own:
  /// `/` types `?`.
  Shifted {
    base: char,
    typed: char,
  },
  Enter,
  Backspace,
  Tab,
  Escape,
  Up,
  Down,
  Left,
  Right,
  Home,
  End,
  PageUp,
  PageDown,
  Insert,
  Delete,
  F(u8),
}

/// The modifier keys held with a key or mouse event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
  pub ctrl: bool,
  pub alt: bool,
  pub shift: bool,
}

impl Mods {
  fn any(self) -> bool {
    self.ctrl || self.alt || self.shift
  }

  /// The xterm modifier parameter: 1 + shift + 2·alt + 4·ctrl.
  fn param(self) -> u8 {
    1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.ctrl as u8
  }
}

/// How the program asked for its keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyModes {
  /// Application cursor keys (DECCKM).
  pub app_cursor: bool,
  /// The first level of the kitty keyboard protocol, which tells apart keys that otherwise send the
  /// same bytes, such as enter and shift-enter.
  pub disambiguate: bool,
  /// The protocol's alternate keys: what a key typed with shift goes along with the key itself.
  pub alternates: bool,
}

/// The bytes for a key pressed with `mods`.
pub fn encode(key: Key, mods: Mods, modes: KeyModes) -> Vec<u8> {
  if modes.disambiguate
    && let Some(bytes) = encode_disambiguated(key, mods, modes.alternates)
  {
    return bytes;
  }
  // The protocol's cursor keys have one form, whatever DECCKM says.
  let app_cursor = modes.app_cursor && !modes.disambiguate;
  match key {
    Key::Char(c) | Key::Shifted { typed: c, .. } => encode_char(c, mods),
    Key::Enter => byte_key(b'\r', mods),
    Key::Backspace if mods.ctrl => byte_key(0x08, mods),
    Key::Backspace => byte_key(0x7f, mods),
    Key::Tab if mods.shift => b"\x1b[Z".to_vec(),
    Key::Tab => byte_key(b'\t', mods),
    Key::Escape => byte_key(0x1b, mods),
    Key::Up => cursor_key(b'A', mods, app_cursor),
    Key::Down => cursor_key(b'B', mods, app_cursor),
    Key::Right => cursor_key(b'C', mods, app_cursor),
    Key::Left => cursor_key(b'D', mods, app_cursor),
    Key::Home => cursor_key(b'H', mods, app_cursor),
    Key::End => cursor_key(b'F', mods, app_cursor),
    Key::Insert => tilde_key(2, mods),
    Key::Delete => tilde_key(3, mods),
    Key::PageUp => tilde_key(5, mods),
    Key::PageDown => tilde_key(6, mods),
    Key::F(n @ 1..=4) => {
      let letter = b'P' + (n - 1);
      if mods.any() {
        format!("\x1b[1;{}{}", mods.param(), letter as char).into_bytes()
      } else {
        vec![0x1b, b'O', letter]
      }
    }
    Key::F(n) => match function_code(n) {
      Some(code) => tilde_key(code, mods),
      None => Vec::new(),
    },
  }
}

/// The keys the kitty protocol's first level changes; `None` for those it leaves as they were.
/// Enter, tab and backspace on their own stay the same, so a shell is usable even if a program
/// ends without turning the protocol off.
fn encode_disambiguated(key: Key, mut mods: Mods, alternates: bool) -> Option<Vec<u8>> {
  let (code, typed) = match key {
    Key::Escape => (27, None),
    Key::Enter if mods.any() => (13, None),
    Key::Tab if mods.any() => (9, None),
    Key::Backspace if mods.any() => (127, None),
    Key::Char(c) if mods.ctrl || mods.alt => {
      let typed = (mods.shift && c.is_ascii_alphabetic()).then(|| c.to_ascii_uppercase());
      (u32::from(c.to_ascii_lowercase()), typed)
    }
    Key::Shifted { base, typed } => {
      mods.shift = true;
      (u32::from(base), (typed != base).then_some(typed))
    }
    // F3 has a code of its own: its usual one reads as a report of where the cursor is.
    Key::F(3) => return Some(tilde_key(13, mods)),
    Key::F(n @ 1..=4) if !mods.any() => return Some(vec![0x1b, b'[', b'P' + (n - 1)]),
    _ => return None,
  };
  let alternate = typed
    .filter(|_| alternates)
    .map_or_else(String::new, |typed| format!(":{}", u32::from(typed)));
  let sequence = if mods.any() {
    format!("\x1b[{code}{alternate};{}u", mods.param())
  } else {
    format!("\x1b[{code}u")
  };
  Some(sequence.into_bytes())
}

/// Pasted text as the program should get it. In bracketed mode escapes are dropped,
/// so the text can't close the bracket early and run as typed commands.
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
  let text = text.replace("\r\n", "\r").replace('\n', "\r");
  if !bracketed {
    return text.into_bytes();
  }
  let mut bytes = b"\x1b[200~".to_vec();
  bytes.extend(text.replace('\x1b', "").as_bytes());
  bytes.extend(b"\x1b[201~");
  bytes
}

/// A key that is a single byte. Alt puts an escape before it, as it does with letters: that is how
/// a shell tells alt-backspace, which deletes a word, from backspace.
fn byte_key(byte: u8, mods: Mods) -> Vec<u8> {
  if mods.alt {
    vec![0x1b, byte]
  } else {
    vec![byte]
  }
}

fn encode_char(c: char, mods: Mods) -> Vec<u8> {
  let mut bytes = Vec::new();
  if mods.alt {
    bytes.push(0x1b);
  }
  match (mods.ctrl, c) {
    (true, ' ' | '@' | '2') => bytes.push(0x00),
    (true, 'a'..='z' | 'A'..='Z') => bytes.push(c.to_ascii_lowercase() as u8 & 0x1f),
    (true, '[' | '\\' | ']' | '^' | '_') => bytes.push(c as u8 & 0x1f),
    // The same byte as ctrl-_, which is what programs read as undo.
    (true, '/') => bytes.push(0x1f),
    _ => bytes.extend(c.to_string().as_bytes()),
  }
  bytes
}

fn cursor_key(letter: u8, mods: Mods, app_cursor: bool) -> Vec<u8> {
  if mods.any() {
    format!("\x1b[1;{}{}", mods.param(), letter as char).into_bytes()
  } else if app_cursor {
    vec![0x1b, b'O', letter]
  } else {
    vec![0x1b, b'[', letter]
  }
}

fn tilde_key(code: u8, mods: Mods) -> Vec<u8> {
  if mods.any() {
    format!("\x1b[{code};{}~", mods.param())
  } else {
    format!("\x1b[{code}~")
  }
  .into_bytes()
}

fn function_code(n: u8) -> Option<u8> {
  match n {
    5 => Some(15),
    6 => Some(17),
    7 => Some(18),
    8 => Some(19),
    9 => Some(20),
    10 => Some(21),
    11 => Some(23),
    12 => Some(24),
    _ => None,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const LEGACY: KeyModes = KeyModes {
    app_cursor: false,
    disambiguate: false,
    alternates: false,
  };

  /// The expected bytes are the ones herdr-core 0.1.23 sends for the same keys (`hc keys`).
  #[test]
  fn a_program_can_ask_to_tell_keys_apart() {
    let mods = |held: &str| Mods {
      ctrl: held.contains('c'),
      alt: held.contains('a'),
      shift: held.contains('s'),
    };
    for app_cursor in [false, true] {
      let modes = KeyModes {
        app_cursor,
        disambiguate: true,
        alternates: false,
      };
      for (key, held, expected) in [
        (Key::Enter, "", "\r"),
        (Key::Enter, "s", "\x1b[13;2u"),
        (Key::Enter, "c", "\x1b[13;5u"),
        (Key::Enter, "a", "\x1b[13;3u"),
        (Key::Tab, "", "\t"),
        (Key::Tab, "s", "\x1b[9;2u"),
        (Key::Backspace, "", "\x7f"),
        (Key::Backspace, "a", "\x1b[127;3u"),
        (Key::Escape, "", "\x1b[27u"),
        (Key::Escape, "a", "\x1b[27;3u"),
        (Key::Char('a'), "", "a"),
        (Key::Char('c'), "c", "\x1b[99;5u"),
        (Key::Char('C'), "cs", "\x1b[99;6u"),
        (Key::Char('x'), "a", "\x1b[120;3u"),
        (Key::Char(' '), "c", "\x1b[32;5u"),
        (Key::Up, "", "\x1b[A"),
        (Key::Up, "s", "\x1b[1;2A"),
        (Key::Home, "", "\x1b[H"),
        (Key::Delete, "c", "\x1b[3;5~"),
        (Key::F(1), "", "\x1b[P"),
        (Key::F(1), "s", "\x1b[1;2P"),
        (Key::F(3), "", "\x1b[13~"),
        (Key::F(3), "s", "\x1b[13;2~"),
        (Key::F(5), "", "\x1b[15~"),
      ] {
        let sent = encode(key, mods(held), modes);
        assert_eq!(sent, expected.as_bytes(), "{held} {key:?}");
      }
    }
  }

  #[test]
  fn a_key_typed_with_shift_keeps_its_own_character() {
    let ctrl = Mods {
      ctrl: true,
      ..Mods::default()
    };
    let question = Key::Shifted {
      base: '/',
      typed: '?',
    };
    let asked = |alternates| KeyModes {
      disambiguate: true,
      alternates,
      ..LEGACY
    };
    assert_eq!(encode(question, ctrl, asked(false)), b"\x1b[47;6u");
    assert_eq!(encode(question, ctrl, asked(true)), b"\x1b[47:63;6u");
    let same = Key::Shifted {
      base: '+',
      typed: '+',
    };
    assert_eq!(encode(same, ctrl, asked(true)), b"\x1b[43;6u");
    let ctrl_shift = Mods {
      shift: true,
      ..ctrl
    };
    let letter = Key::Char('a');
    assert_eq!(encode(letter, ctrl, asked(true)), b"\x1b[97;5u");
    assert_eq!(encode(letter, ctrl_shift, asked(true)), b"\x1b[97:65;6u");
    // Without the protocol it is the character it typed, as ever: ctrl-_ is undo.
    assert_eq!(encode(question, ctrl, LEGACY), b"?");
    let underscore = Key::Shifted {
      base: '-',
      typed: '_',
    };
    assert_eq!(encode(underscore, ctrl, LEGACY), [0x1f]);
  }

  #[test]
  fn shift_enter_is_enter_until_a_program_asks() {
    let shift = Mods {
      shift: true,
      ..Mods::default()
    };
    assert_eq!(encode(Key::Enter, shift, LEGACY), b"\r");
  }

  #[test]
  fn alt_puts_escape_before_the_keys_that_send_one_byte() {
    let alt = Mods {
      alt: true,
      ..Mods::default()
    };
    let plain = Mods::default();
    for (key, byte) in [
      (Key::Backspace, 0x7f),
      (Key::Enter, b'\r'),
      (Key::Tab, b'\t'),
      (Key::Escape, 0x1b),
    ] {
      assert_eq!(encode(key, plain, LEGACY), [byte], "{key:?}");
      assert_eq!(encode(key, alt, LEGACY), [0x1b, byte], "alt {key:?}");
    }
    let ctrl = Mods {
      ctrl: true,
      ..Mods::default()
    };
    assert_eq!(encode(Key::Backspace, ctrl, LEGACY), [0x08]);
  }

  #[test]
  fn ctrl_slash_is_the_undo_byte() {
    let slash = |ctrl, alt| {
      let mods = Mods {
        ctrl,
        alt,
        ..Mods::default()
      };
      encode(Key::Char('/'), mods, LEGACY)
    };
    assert_eq!(slash(true, false), [0x1f]);
    assert_eq!(slash(true, true), [0x1b, 0x1f]);
    assert_eq!(slash(false, false), b"/");
  }
}
