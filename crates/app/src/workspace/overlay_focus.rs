//! The keyboard in what opens over the panes, the menus and the notices' cards: how it moves there
//! and how it goes back to the terminal.

use super::*;

impl Workspace {
  pub(super) fn close_menus(&mut self) {
    self.tab_menu_wanted = false;
    self.close_menu();
    self.close_toolbar_menu();
  }

  /// Whether a menu is open. One on its way out is not.
  pub(super) fn menu_open(&self) -> bool {
    let sidebar = self.menu.as_ref().map(|menu| &menu.shown);
    let toolbar = self.toolbar_menu.as_ref().map(|menu| &menu.shown);
    sidebar
      .into_iter()
      .chain(toolbar)
      .any(|shown| shown.target() > 0.0)
  }

  /// Whether a menu or a notice's card has the keyboard, so nothing under it may take it.
  pub(super) fn overlay_focused(&self, window: &Window, cx: &App) -> bool {
    self.menu_focus.contains_focused(window, cx) || self.notices_focused(window)
  }

  /// Makes a change the person didn't ask for, and leaves the keyboard in the menu or the card that
  /// has it.
  pub(super) fn keep_overlay_focus(
    &mut self,
    window: &mut Window,
    cx: &mut Context<Self>,
    change: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
  ) {
    let held = window
      .focused(cx)
      .filter(|_| self.overlay_focused(window, cx));
    change(self, window, cx);
    if let Some(held) = held {
      window.focus(&held, cx);
    }
  }

  /// Gives the keyboard back when the menu or the card that had it went away, or when newer cards
  /// took the card's place. Runs before the frame that no longer draws it, as GPUI only knows what
  /// the last frame held.
  pub(super) fn settle_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let left_card = std::mem::take(&mut self.left_cards)
      .iter()
      .any(|handle| handle.is_focused(window))
      || self.hidden_card_focused(window);
    if left_card && self.focus_first_notice(window, cx) {
      return;
    }
    let left_menu =
      !self.menu_open() && !self.tab_menu_wanted && self.menu_focus.contains_focused(window, cx);
    if left_card || left_menu {
      self.focus_content(window, cx);
    }
  }

  /// Moves the keyboard to the active terminal, or to the window when no terminal is in sight.
  pub(super) fn focus_content(&self, window: &mut Window, cx: &mut Context<Self>) {
    let view = self.focused_view().filter(|_| !self.graph_open());
    match view {
      Some(view) => view.update(cx, |view, cx| view.focus(window, cx)),
      None => window.focus(&self.focus_handle, cx),
    }
  }

  /// Brings the item the keyboard is on into view, in a menu too long for the window.
  fn scroll_menu_to_focus(&self, window: &Window, cx: &App) {
    let Some(menu) = &self.menu else {
      return;
    };
    let focused = menu
      .lines
      .borrow()
      .iter()
      .position(|line| line.contains_focused(window, cx));
    if let Some(index) = focused {
      menu.scroll.scroll_to_item(index);
    }
  }

  /// The keys of a menu or of the cards: the arrows and Tab move, and Escape leaves. Enter and
  /// Space click what the keyboard is on, which GPUI does.
  pub(super) fn on_overlay_key(
    &mut self,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let modifiers = &event.keystroke.modifiers;
    if modifiers.control || modifiers.platform || modifiers.alt {
      return;
    }
    match event.keystroke.key.as_str() {
      "down" => window.focus_next(cx),
      "up" => window.focus_prev(cx),
      "tab" if modifiers.shift => window.focus_prev(cx),
      "tab" => window.focus_next(cx),
      "escape" if self.menu_open() => {
        self.close_menus();
        cx.notify();
      }
      "escape" => self.focus_content(window, cx),
      _ => return,
    }
    self.scroll_menu_to_focus(window, cx);
    cx.stop_propagation();
  }
}
