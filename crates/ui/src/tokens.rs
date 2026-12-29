//! The window chrome's layout tokens: sizes, gaps, radii and offsets, in logical pixels.

/// Height of the strip the macOS traffic lights sit in, above the sidebar.
pub const TITLEBAR_HEIGHT: f32 = 40.0;
/// The height of a row in the sidebar.
pub const ROW_HEIGHT: f32 = 34.0;
/// The height of a row in the side panel.
pub const COMPACT_ROW_HEIGHT: f32 = 24.0;
/// The box a sidebar row's or a header button's icon is centered in.
pub const ICON_BOX: f32 = 18.0;
/// The drawn size of a sidebar row's action button.
pub const SIDEBAR_ACTION_SIZE: f32 = 20.0;
/// Room the macOS traffic lights take at the window's top left.
const TRAFFIC_LIGHTS_WIDTH: f32 = 72.0;
/// The buttons of the title bar and of a pane's header are this tall.
pub const TITLEBAR_BUTTON: f32 = CONTROL_HEIGHT_SMALL;
/// The gap between the window's edges and the panes, the same on every side and in every state.
pub const WINDOW_GAP: f32 = 8.0;
/// How far down the middle of a collapsed top left pane header is: what the traffic lights, the
/// sidebar toggle and the sidebar's + all center on.
const TITLE_CENTER: f32 = WINDOW_GAP + PANE_BORDER_WIDTH + PANE_HEADER_HEIGHT / 2.0;
/// Where the traffic lights' left edge is, in every window that has them.
pub const TRAFFIC_LIGHTS_LEFT: f32 = 14.0;
/// How tall the macOS traffic lights are.
const TRAFFIC_LIGHTS_HEIGHT: f32 = 14.0;
/// Where the traffic lights' top is, so that their middle is the title's.
pub const TRAFFIC_LIGHTS_TOP: f32 = TITLE_CENTER - TRAFFIC_LIGHTS_HEIGHT / 2.0;
/// Pushes the sidebar strip's content down until it is centered on the title's middle.
pub const TITLEBAR_NUDGE: f32 = 2.0 * TITLE_CENTER - TITLEBAR_HEIGHT;
/// Where a pane's card starts, with the sidebar gone: the main area's margin, then its border.
pub const PANE_EDGE: f32 = WINDOW_GAP + PANE_BORDER_WIDTH;
/// Where the sidebar toggle is fixed: past the traffic lights on macOS, else a little inside the
/// pane's edge.
pub const TOGGLE_LEFT: f32 = PANE_EDGE
  + if cfg!(target_os = "macos") {
    TRAFFIC_LIGHTS_WIDTH
  } else {
    4.0
  };
/// Where the sidebar toggle's top is, so that its middle is the title's.
pub const TOGGLE_TOP: f32 = TITLE_CENTER - TITLEBAR_BUTTON / 2.0;
/// The gap between the fixed toggle and what follows it.
pub const TOGGLE_GAP: f32 = 8.0;
/// Corner radii: keys and small marks.
pub const RADIUS_SM: f32 = 4.0;
/// Small buttons, compact rows, and the items of a menu.
pub const RADIUS_MD: f32 = 6.0;
/// Buttons, fields, rows, menus, cards and panes.
pub const RADIUS_LG: f32 = 8.0;
/// Notices, which float over the window on their own.
pub const RADIUS_XL: f32 = 12.0;
/// The corner radius of a pane's card.
pub const PANE_RADIUS: f32 = RADIUS_LG;
/// The radius of what is drawn inside a pane's border, so it follows the border's inner curve.
pub const PANE_INNER_RADIUS: f32 = PANE_RADIUS - PANE_BORDER_WIDTH;
/// The height of a pane's header.
pub const PANE_HEADER_HEIGHT: f32 = 30.0;
/// A pane header's left padding when nothing in the corner needs room.
pub const HEADER_PADDING: f32 = 12.0;
/// The gap between panes, which is also the handle that resizes them.
pub const DIVIDER_WIDTH: f32 = 8.0;
/// The width of a pane's border.
pub const PANE_BORDER_WIDTH: f32 = 1.0;
/// The padding between a pane's left border and its terminal.
pub const PANE_PADDING_LEFT: f32 = 8.0;
/// The padding between a pane's terminal and its bottom border.
pub const PANE_PADDING_BOTTOM: f32 = 4.0;
/// Where the notices' top is: under a pane's header, so its buttons stay in reach.
pub const NOTICE_TOP: f32 = PANE_EDGE + PANE_HEADER_HEIGHT + WINDOW_GAP;
/// How far in from the window's right edge the notices are.
pub const NOTICE_RIGHT: f32 = PANE_EDGE + WINDOW_GAP;
/// What a pane's card takes around its terminal, from the measures above: a new pane's size is
/// worked out with these, so the card must be styled from the same consts.
pub const PANE_CHROME_WIDTH: f32 = 2.0 * PANE_BORDER_WIDTH + PANE_PADDING_LEFT;
/// What a pane's card takes above and below its terminal, as the width above does on its sides.
pub const PANE_CHROME_HEIGHT: f32 =
  PANE_HEADER_HEIGHT + PANE_PADDING_BOTTOM + 2.0 * PANE_BORDER_WIDTH;
/// Room before a panel row's content; its highlight reaches both edges of the panel.
pub const ROW_INSET: f32 = 12.0;
/// The smallest height a clickable element may have, so it is easy to hit.
pub const MIN_HIT_HEIGHT: f32 = 24.0;
/// The height of a button, a field and a select.
pub const CONTROL_HEIGHT: f32 = 36.0;
/// The height of a small button or field.
pub const CONTROL_HEIGHT_SMALL: f32 = 26.0;
/// The height of a menu's item.
pub const MENU_ITEM_HEIGHT: f32 = 32.0;
/// Text sizes: keys, badges, small buttons and details.
pub const TEXT_XS: f32 = 12.0;
/// Rows, labels over lists, and notes.
pub const TEXT_SM: f32 = 13.0;
/// Controls, menus, settings and paragraphs.
pub const TEXT_BASE: f32 = 14.0;
/// Headings: the name of a part of a screen, and what a notice says.
pub const TEXT_LG: f32 = 16.0;
/// The title of a screen.
pub const TEXT_XL: f32 = 20.0;
/// The narrowest a sidebar menu is.
pub const MENU_MIN_WIDTH: f32 = 220.0;
/// The widest a sidebar menu is, before a long name truncates.
pub const MENU_MAX_WIDTH: f32 = 320.0;
/// Room a sidebar menu keeps from the window's edges: it snaps this far in, and its height is
/// capped by it on both sides.
pub const MENU_WINDOW_MARGIN: f32 = 16.0;
/// The gap between two lines in the sidebar's list.
pub const LINE_GAP: f32 = 2.0;
/// The height of the marker that shows where a dragged line lands. It sits in the gap between two
/// lines, so it is exactly as tall as that gap.
pub const DROP_MARKER_HEIGHT: f32 = LINE_GAP;
/// The most opaque a surface may be while a wallpaper shows behind it: low enough for the image
/// to read through, high enough to keep text on it legible.
pub const GLASS_ALPHA: f32 = 0.72;

/// The widest a document's text is: past it, lines are hard to follow.
pub const DOCUMENT_WIDTH: f32 = 800.0;

/// The two sizes a button or a field comes in, and the measures that go with each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlSize {
  /// Inside a row, a header or a bar.
  Small,
  /// Everywhere else.
  Base,
}

impl ControlSize {
  pub(crate) fn height(self) -> f32 {
    match self {
      Self::Small => CONTROL_HEIGHT_SMALL,
      Self::Base => CONTROL_HEIGHT,
    }
  }

  pub(crate) fn radius(self) -> f32 {
    match self {
      Self::Small => RADIUS_MD,
      Self::Base => RADIUS_LG,
    }
  }

  pub(crate) fn padding(self) -> f32 {
    match self {
      Self::Small => 8.0,
      Self::Base => 12.0,
    }
  }

  pub(crate) fn text(self) -> f32 {
    match self {
      Self::Small => TEXT_XS,
      Self::Base => TEXT_BASE,
    }
  }
}
