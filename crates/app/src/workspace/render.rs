//! Drawing the workspace: the frame's motion bookkeeping and the whole window's element tree.

use super::*;

impl Workspace {
  /// The colors of the window's own controls and rows, which let the desktop through with it.
  pub(super) fn colors(&self, cx: &App) -> Colors {
    let colors = Colors::active(cx);
    if self.config.window.see_through().is_some() {
      colors.see_through()
    } else {
      colors
    }
  }

  /// How opaque a menu's own background is. What it opens over adds to it, so a menu shows less of
  /// the desktop than the sidebar does, and hides most of the text under it.
  pub(super) fn menu_opacity(&self) -> f32 {
    self.config.window.see_through().map_or(1.0, chrome_opacity)
  }

  /// Grows in lines new on the sidebar, as the rows of a folder just opened, and drops the
  /// motions that are done.
  fn track_motion(&mut self, items: &[SidebarItem], now: Instant) {
    let lines = visible_keys(items);
    if let Some(known) = &self.known_rows {
      for line in lines.difference(known) {
        let tween = Tween::new(0.0, 1.0, now, motion::duration());
        self.row_motion.insert(line.clone(), tween);
      }
    }
    self.row_motion.retain(|_, tween| !tween.done(now));
    self.known_rows = Some(lines);
  }
}

impl Render for Workspace {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let now = Instant::now();
    let colors = Colors::active(cx);
    if self
      .split_motion
      .as_ref()
      .is_some_and(|(_, _, tween)| tween.done(now))
    {
      self.split_motion = None;
    }
    let items = sidebar_items(&self.layout, &self.terminals);
    self.track_motion(&items, now);
    let zooming = self.zoom.as_ref().is_some_and(|zoom| !zoom.tween.done(now));
    let resizing = !self.sidebar.done(now)
      || self.edge_drag.is_some()
      || !self.panel_motion.done(now)
      || self.split_motion.is_some()
      || self.closing_pane.is_some()
      || zooming;
    if self
      .panel_switch
      .as_ref()
      .is_some_and(|switch| switch.tween.done(now))
    {
      self.panel_switch = None;
    }
    if self
      .menu
      .as_ref()
      .is_some_and(|menu| is_closed(&menu.shown, now))
    {
      self.menu = None;
    }
    if self
      .toolbar_menu
      .as_ref()
      .is_some_and(|menu| is_closed(&menu.shown, now))
    {
      self.toolbar_menu = None;
    }
    let fading = !self.entrance.done(now)
      || self.panel_switch.is_some()
      || !self.row_motion.is_empty()
      || self.menu.as_ref().is_some_and(|menu| !menu.shown.done(now))
      || self
        .toolbar_menu
        .as_ref()
        .is_some_and(|menu| !menu.shown.done(now));
    if resizing || fading {
      window.request_animation_frame();
    }
    // Resizing a grid every frame reflows its text and makes programs redraw mid-way; panes keep
    // their size while things move and take the final one when they stop.
    for pane in self.panes.values() {
      pane.view.update(cx, |view, _| view.set_frozen(resizing));
    }
    let shown = self.sidebar.value(now);
    let panel_shown = self.panel_motion.value(now);
    (self.sidebar_drawn, self.panel_drawn) = resize::fit_widths(
      f32::from(window.viewport_size().width),
      (self.sidebar_width, self.sidebar_open),
      (self.panel_width, self.panel.is_some()),
    );
    let panes = match self.layout.active() {
      Some(tab) => self.render_node(&tab.root, Vec::new(), (true, true), cx),
      None => self.render_empty(cx),
    };
    // With no pane to hold the keyboard, the window does, or no shortcut would get to run. A
    // rename's field holds it meanwhile: the check looks at the last frame, which a field just
    // made isn't in yet.
    if self.layout.active().is_none()
      && self.renaming.is_none()
      && !self.focus_handle.contains_focused(window, cx)
    {
      window.focus(&self.focus_handle, cx);
    }
    let config_error = self.config_error.as_ref().map(|error| {
      banner(
        format!("Config not applied, keeping the last good one: {error}"),
        colors,
      )
      .mt_2()
    });
    let theme_notice = self
      .theme_notice
      .clone()
      .map(|notice| banner(notice, colors).mt_2());
    let wallpaper_notice = self
      .wallpaper_error
      .clone()
      .map(|notice| banner(notice, colors).mt_2());
    let appearance_notice = self
      .appearance_notice
      .clone()
      .map(|notice| banner(notice, colors).mt_2());
    let reconnecting = self
      .reconnecting
      .then(|| banner("Lost the connection to herdr-core. Reconnecting…", colors).mt_2());
    // A see-through window paints the terminals' background once, behind everything, so a pane
    // shows at the terminals' opacity. The sidebar and side panel add a layer of the window's color
    // over it, which makes them always more opaque than the panes.
    let see_through = self.config.window.see_through();
    let base = see_through.map_or(colors.surface, |opacity| {
      glass(hsla(TerminalColors::palette(cx).background), opacity)
    });
    let chrome = see_through.map(|opacity| {
      glass(
        colors.surface,
        layer_opacity(opacity, chrome_opacity(opacity)),
      )
    });
    let main = div()
      .flex_1()
      .min_w_0()
      .h_full()
      .flex()
      .flex_col()
      // The same margin on every edge, the sidebar's and the side panel's included, so the panes
      // stand apart from them as from the window's edges.
      .p(px(WINDOW_GAP))
      .child(
        div()
          .relative()
          .flex_1()
          .min_h_0()
          .child(
            div()
              .size_full()
              .opacity(self.panes_opacity(now))
              .child(panes),
          )
          .child(self.measure_area())
          .children(self.render_zoom(now, cx)),
      )
      .children(reconnecting)
      .children(config_error)
      .children(theme_notice)
      .children(wallpaper_notice)
      .children(appearance_notice)
      // The toolbar is drawn over the window's corner; this keeps its room.
      .when(self.layout.focused().is_some(), |main| {
        main.child(div().h(px(TOOLBAR_HEIGHT)).flex_none())
      });
    div()
      .when_some(crate::ui_font(cx), |root, family| root.font_family(family))
      .track_focus(&self.focus_handle)
      .capture_key_down(cx.listener(Self::on_key_down))
      .on_mouse_move(cx.listener(Self::on_drag_move))
      .on_mouse_up(MouseButton::Left, cx.listener(Self::on_drag_end))
      .relative()
      .flex()
      .size_full()
      .bg(base)
      .text_color(colors.text)
      .when(shown > 0.0, |root| {
        root.child(
          div()
            .w(px(self.sidebar_drawn * shown))
            .h_full()
            .flex_none()
            .overflow_hidden()
            .when_some(chrome, |sidebar, chrome| sidebar.bg(chrome))
            .child(self.render_sidebar(&items, cx)),
        )
      })
      .child(main)
      .when(panel_shown > 0.0, |root| {
        root.child(
          div()
            .w(px(self.panel_drawn * panel_shown))
            .h_full()
            .flex_none()
            .overflow_hidden()
            .when_some(chrome, |panel, chrome| panel.bg(chrome))
            .child(
              div()
                .w(px(self.panel_drawn))
                .h_full()
                .child(self.render_panel(now, cx)),
            ),
        )
      })
      .when(shown > 0.0, |root| {
        root.child(
          self
            .edge_handle(Edge::Sidebar, cx)
            .left(px(self.sidebar_drawn * shown - 6.0)),
        )
      })
      .when(panel_shown > 0.0, |root| {
        root.child(
          self
            .edge_handle(Edge::Panel, cx)
            .right(px(self.panel_drawn * panel_shown + 2.0)),
        )
      })
      .children(self.render_toolbar(cx))
      .children(self.render_toolbar_menu(now, cx))
      // The one sidebar toggle: fixed in the corner and over everything but the menus, which are
      // deferred, so it never moves with the sidebar nor shows twice.
      .child(
        div()
          .absolute()
          .top(px(TOGGLE_TOP))
          .left(px(TOGGLE_LEFT))
          .child(self.sidebar_toggle(cx)),
      )
      .when(!self.entrance.done(now), |root| {
        // The cover is the window's own background, so in a see-through window it is as
        // see-through as the panes and they fade in from there, not from nothing. An opaque cover
        // would flash a solid frame the window never shows otherwise.
        root.child(
          div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .bg(base)
            .opacity(1.0 - self.entrance.value(now)),
        )
      })
      .children(self.menu.as_ref().map(|menu| {
        deferred(
          anchored()
            .position(menu.position)
            .snap_to_window_with_margin(px(MENU_WINDOW_MARGIN))
            .child(popup(
              self.render_menu(menu, &items, window.viewport_size().height, cx),
              menu.shown.value(now),
              menu.shown.target() == 0.0,
              PopupSide::Below,
            )),
        )
      }))
  }
}
