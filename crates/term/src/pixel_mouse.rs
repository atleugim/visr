//! Whether the program asked for the mouse in pixels (mode 1016), which `alacritty_terminal` 0.26
//! does not know. The core tells programs that the mode is supported, so they turn it on.

use alacritty_terminal::vte::{Params, Parser, Perform};

/// Reads mode 1016 from a program's output.
#[derive(Default)]
pub(crate) struct PixelMouse {
  parser: Parser,
  mode: Mode,
}

impl PixelMouse {
  pub(crate) fn feed(&mut self, bytes: &[u8]) {
    self.parser.advance(&mut self.mode, bytes);
  }

  pub(crate) fn on(&self) -> bool {
    self.mode.on
  }
}

#[derive(Default)]
struct Mode {
  on: bool,
}

impl Perform for Mode {
  fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
    if ignore || intermediates != b"?" || !matches!(action, 'h' | 'l') {
      return;
    }
    let set = action == 'h';
    // As in xterm, one position encoding is in use at a time, and the last one set wins.
    for param in params.iter() {
      match param[0] {
        1016 => self.on = set,
        1005 | 1006 | 1015 if set => self.on = false,
        _ => {}
      }
    }
  }

  fn esc_dispatch(&mut self, intermediates: &[u8], _ignore: bool, byte: u8) {
    // A full reset of the terminal.
    if intermediates.is_empty() && byte == b'c' {
      self.on = false;
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_program_turns_it_on_and_off() {
    let mut mouse = PixelMouse::default();
    for (output, on) in [
      ("text", false),
      ("\x1b[?1006;1016h", true),
      ("\x1b[?1000l", true),
      ("\x1b[?1006l", true),
      ("\x1b[?1016;1006h", false),
      ("\x1b[?1016h", true),
      ("\x1b[?1006h", false),
      ("\x1b[?1016h", true),
      ("\x1b[?1016l", false),
      ("\x1b[?10", false),
      ("16h", true),
      ("\x1bc", false),
    ] {
      mouse.feed(output.as_bytes());
      assert_eq!(mouse.on(), on, "{output:?}");
    }
  }
}
