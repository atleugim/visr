//! Mouse events for programs that ask for them (vim with `mouse=a`, htop, Claude Code), in the
//! xterm encodings: SGR (`ESC [ < b ; x ; y M`) when the program enables it, in cells or in pixels,
//! else the legacy `ESC [ M` with each value as one byte.

use crate::keys::Mods;

/// The button an event is about; the wheel counts as two buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
  Left,
  Middle,
  Right,
  WheelUp,
  WheelDown,
}

/// What the button did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
  Press,
  Release,
  /// Moved with the button held.
  Drag,
}

/// A mouse event over the cell at `col`, `row` (zero-based, in the view).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseEvent {
  pub button: Button,
  pub kind: Kind,
  pub col: usize,
  pub row: usize,
  pub mods: Mods,
}

/// How the program wants positions written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
  Legacy,
  Sgr,
  /// SGR with the position in pixels (mode 1016).
  SgrPixels,
}

/// The legacy encoding's values are one byte each, offset by 32.
const LEGACY_MAX: usize = 255 - 32;
/// The size of a cell in pixels, `(width, height)`, that the core gives programs when no viewer has
/// told it one, and Visr doesn't. A position in pixels has to use the same size, or the program
/// finds another cell.
const CORE_CELL_PIXELS: (usize, usize) = (10, 20);

/// The bytes to send the program for `event`.
pub fn encode(event: MouseEvent, encoding: Encoding) -> Vec<u8> {
  let sgr = encoding != Encoding::Legacy;
  let mut code = match event.button {
    Button::Left => 0,
    Button::Middle => 1,
    Button::Right => 2,
    Button::WheelUp => 64,
    Button::WheelDown => 65,
  };
  // The legacy encoding cannot say which button went up.
  if !sgr && event.kind == Kind::Release {
    code = 3;
  }
  if event.kind == Kind::Drag {
    code += 32;
  }
  if event.mods.shift {
    code += 4;
  }
  if event.mods.alt {
    code += 8;
  }
  if event.mods.ctrl {
    code += 16;
  }
  // Positions count from 1. In pixels, the cell's first pixel is sent.
  let (col, row) = match encoding {
    Encoding::SgrPixels => (
      event.col * CORE_CELL_PIXELS.0 + 1,
      event.row * CORE_CELL_PIXELS.1 + 1,
    ),
    Encoding::Legacy | Encoding::Sgr => (event.col + 1, event.row + 1),
  };
  if sgr {
    let end = if event.kind == Kind::Release {
      'm'
    } else {
      'M'
    };
    return format!("\x1b[<{code};{col};{row}{end}").into_bytes();
  }
  let byte = |value: usize| (value.min(LEGACY_MAX) + 32) as u8;
  vec![0x1b, b'[', b'M', byte(code), byte(col), byte(row)]
}

#[cfg(test)]
mod tests {
  use super::*;

  fn press(col: usize, row: usize) -> MouseEvent {
    MouseEvent {
      button: Button::Left,
      kind: Kind::Press,
      col,
      row,
      mods: Mods::default(),
    }
  }

  #[test]
  fn a_position_is_sent_in_cells_or_in_the_cores_pixels() {
    assert_eq!(encode(press(3, 50), Encoding::Sgr), b"\x1b[<0;4;51M");
    assert_eq!(
      encode(press(3, 50), Encoding::SgrPixels),
      b"\x1b[<0;31;1001M"
    );
  }
}
