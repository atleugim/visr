//! The kitty keyboard protocol's flags, as the program sets them on each of its two screens.
//!
//! `alacritty_terminal` can keep them too, but version 0.26 panics when a program pushes flags 4097
//! times, and forgets the ones set without a push when the program visits its other screen.

use alacritty_terminal::vte::{Params, Parser, Perform};

/// How many pushed flags are kept for each screen, so a program can't make them grow forever.
const SAVED_LIMIT: usize = 8;
/// "Disambiguate escape codes" and "report all keys as escape codes". Either one tells shift-enter
/// from enter. Visr sends the first one's codes for both, so with the second text is still text.
const TELLS_KEYS_APART: u16 = 1 | 8;
/// "Report alternate keys".
const ALTERNATES: u16 = 4;

/// Reads the flags from a program's output.
#[derive(Default)]
pub(crate) struct Keyboard {
  parser: Parser,
  screens: Screens,
}

impl Keyboard {
  pub(crate) fn feed(&mut self, bytes: &[u8]) {
    self.parser.advance(&mut self.screens, bytes);
  }

  /// The program asked for keys that otherwise send the same bytes to be told apart.
  pub(crate) fn disambiguates(&self) -> bool {
    self.screens.active().current & TELLS_KEYS_APART != 0
  }

  /// The program wants to know what a key typed with shift too.
  pub(crate) fn alternates(&self) -> bool {
    self.screens.active().current & ALTERNATES != 0
  }
}

/// The flags of the main and the alternate screen, which don't affect each other.
#[derive(Default)]
struct Screens {
  main: Flags,
  alternate: Flags,
  on_alternate: bool,
}

impl Screens {
  fn active(&self) -> &Flags {
    if self.on_alternate {
      &self.alternate
    } else {
      &self.main
    }
  }

  fn active_mut(&mut self) -> &mut Flags {
    if self.on_alternate {
      &mut self.alternate
    } else {
      &mut self.main
    }
  }
}

impl Perform for Screens {
  fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
    if ignore {
      return;
    }
    let mut values = params.iter().map(|param| param[0]);
    match (action, intermediates) {
      ('h' | 'l', b"?") if values.any(|mode| matches!(mode, 47 | 1047 | 1049)) => {
        self.on_alternate = action == 'h';
      }
      ('u', b">") => self.active_mut().push(values.next().unwrap_or(0)),
      // A count left out reads as 0, and means 1.
      ('u', b"<") => self.active_mut().pop(values.next().unwrap_or(0).max(1)),
      ('u', b"=") => {
        let flags = values.next().unwrap_or(0);
        let current = &mut self.active_mut().current;
        *current = match values.next() {
          Some(2) => *current | flags,
          Some(3) => *current & !flags,
          _ => flags,
        };
      }
      _ => {}
    }
  }

  fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
    // A full reset of the terminal.
    if intermediates.is_empty() && byte == b'c' {
      *self = Self::default();
    }
  }
}

/// One screen's flags, and the ones it goes back to.
#[derive(Default)]
struct Flags {
  current: u16,
  saved: Vec<u16>,
}

impl Flags {
  /// Past the limit the oldest ones are forgotten.
  fn push(&mut self, flags: u16) {
    if self.saved.len() == SAVED_LIMIT {
      self.saved.remove(0);
    }
    self.saved.push(self.current);
    self.current = flags;
  }

  fn pop(&mut self, count: u16) {
    for _ in 0..count {
      let Some(flags) = self.saved.pop() else {
        self.current = 0;
        return;
      };
      self.current = flags;
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Whether keys are told apart after each of these outputs, in order.
  fn check(steps: &[(&str, bool)]) {
    let mut keyboard = Keyboard::default();
    for (output, expected) in steps {
      keyboard.feed(output.as_bytes());
      assert_eq!(
        keyboard.disambiguates(),
        *expected,
        "{output:?} in {steps:?}"
      );
    }
  }

  #[test]
  fn a_program_turns_it_on_and_off() {
    check(&[("text", false), ("\x1b[>5u", true), ("\x1b[<u", false)]);
    check(&[("\x1b[=1;1u", true), ("\x1b[=1;3u", false)]);
    check(&[("\x1b[=4;1u", false), ("\x1b[=1;2u", true)]);
    check(&[("\x1b[>8u", true), ("\x1b[<u", false)]);
    check(&[("\x1b[>1u", true), ("\x1bc", false)]);
    // Output arrives cut anywhere.
    check(&[("\x1b[>", false), ("5", false), ("u", true)]);
    // A plain `CSI u` puts the cursor back, and a question changes nothing.
    check(&[("\x1b[>1u", true), ("\x1b[u\x1b[?u", true)]);
  }

  #[test]
  fn alternate_keys_are_asked_for_apart() {
    let mut keyboard = Keyboard::default();
    keyboard.feed(b"\x1b[>1u");
    assert!(!keyboard.alternates());
    keyboard.feed(b"\x1b[>5u");
    assert!(keyboard.alternates());
  }

  #[test]
  fn flags_survive_a_program_opened_inside_another() {
    for on in ["\x1b[>5u", "\x1b[=0;1u\x1b[=5;1u"] {
      check(&[(on, true), ("\x1b[>0u", false), ("\x1b[<u", true)]);
      check(&[(on, true), ("\x1b[?1049h", false), ("\x1b[?1049l", true)]);
    }
  }

  #[test]
  fn attaching_to_a_program_on_the_alternate_screen_restores_both() {
    // What herdr-core 0.1.23 sends for flags 1 on the main screen and 5 on the alternate.
    let attached = "\x1b[=0;1u\x1b[?1049l\x1b[?1047l\x1b[?47l\x1b[=1;1u\x1b[?1049htext\x1b[=5;1u";
    check(&[(attached, true), ("\x1b[<u", false), ("\x1b[?1049l", true)]);
  }

  #[test]
  fn endless_pushes_are_bounded() {
    let pushes = "\x1b[>1u".repeat(10_000);
    check(&[(&pushes, true), ("\x1b[<65535u", false)]);
    let mut keyboard = Keyboard::default();
    keyboard.feed(pushes.as_bytes());
    assert_eq!(keyboard.screens.main.saved.len(), SAVED_LIMIT);
  }
}
