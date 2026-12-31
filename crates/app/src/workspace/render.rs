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

  /// Tracks folder expansion and grows in new sidebar lines.
  fn track_motion(&mut self, items: &[SidebarItem], now: Instant) {
    track_folders(items, &mut self.folder_motion, now, motion::duration());
    let lines = sidebar_keys(items);
    if let Some(known) = &self.known_rows {
      for line in lines.difference(known) {
        let tween = Tween::new(0.0, 1.0, now, motion::duration());
        self.row_motion.insert(line.clone(), tween);
      }
    }
    self.row_motion.retain(|_, tween| !tween.done(now));
    self.known_rows = Some(lines);
    let target = f32::from(items.first().is_some_and(SidebarItem::pinned));
    let pinned = self
      .pinned_motion
      .get_or_insert_with(|| Tween::settled(target));
    if pinned.target() != target {
      *pinned = pinned.retarget(target, now, motion::duration());
    }
  }
}

/// Retargets a folder from its current expansion, including when it reverses mid-animation.
fn track_folders(
  items: &[SidebarItem],
  motions: &mut HashMap<FolderId, Tween>,
  now: Instant,
  duration: Duration,
) {
  let mut present = HashSet::new();
  for item in items {
    let SidebarItem::Folder(folder) = item else {
      continue;
    };
    present.insert(folder.id);
    let target = f32::from(!folder.collapsed);
    let tween = motions
      .entry(folder.id)
      .or_insert_with(|| Tween::settled(target));
    if tween.target() != target {
      *tween = tween.retarget(target, now, duration);
    }
  }
  motions.retain(|id, _| present.contains(id));
}

impl Render for Workspace {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let now = Instant::now();
    let colors = Colors::active(cx);
    self.files_dragged &= cx.has_active_drag();
    if self
      .split_motion
      .as_ref()
      .is_some_and(|(_, _, tween)| tween.done(now))
    {
      self.split_motion = None;
    }
    if self
      .graph
      .as_ref()
      .is_some_and(|graph| !graph.open && graph.fade.done(now))
    {
      self.graph = None;
      if !self.config.graph_view {
        self.clear_model_looks();
      }
    }
    self.retire_documents(now);
    self.open_wanted_tab_menu(now, window, cx);
    self.place_more_menu(now, window);
    self.settle_focus(window, cx);
    self.show_picked(window);
    self.active_row_bounds.take();
    self.more_bounds.borrow_mut().clear();
    self.zoom_bounds.borrow_mut().clear();
    let items = self.sidebar_items();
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
      .more_menu
      .as_ref()
      .is_some_and(|menu| is_closed(&menu.shown, now))
    {
      self.more_menu = None;
    }
    let fading = !self.entrance.done(now)
      || self.panel_switch.is_some()
      || !self.row_motion.is_empty()
      || self.folder_motion.values().any(|tween| !tween.done(now))
      || self
        .pinned_motion
        .as_ref()
        .is_some_and(|tween| !tween.done(now))
      || self.menu.as_ref().is_some_and(|menu| !menu.shown.done(now))
      || self
        .more_menu
        .as_ref()
        .is_some_and(|menu| !menu.shown.done(now))
      || self
        .graph
        .as_ref()
        .is_some_and(|graph| !graph.fade.done(now))
      || self
        .document()
        .is_some_and(|document| !document.fade.done(now));
    let fading = fading || self.notice_cards.values().any(|card| !card.shown.done(now));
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
    // Once the graph or a document has faded in, the panes under it are not drawn. Their views
    // live on and keep their size, as an inactive tab's do.
    let covered = self
      .graph
      .as_ref()
      .is_some_and(|graph| graph.open && graph.fade.done(now))
      || self
        .document()
        .is_some_and(|document| document.open && document.fade.done(now));
    let panes = match self.layout.active() {
      _ if covered => div().into_any_element(),
      Some(tab) => self.render_node(&tab.root, Vec::new(), (true, true), cx),
      None => self.render_empty(cx),
    };
    // With no pane to hold the keyboard, the window does, or no shortcut would get to run. A
    // rename's field holds it meanwhile: the check looks at the last frame, which a field just
    // made isn't in yet.
    if self.layout.active().is_none()
      && self.renaming.is_none()
      && !self.focus_handle.contains_focused(window, cx)
      && !self.overlay_focused(window, cx)
    {
      window.focus(&self.focus_handle, cx);
    }
    // The graph and a document hide the panes, so the window holds the keyboard and no key
    // reaches a hidden terminal. `is_focused`, since `contains_focused` is also true while a pane
    // holds it.
    if self.cover_open()
      && self.renaming.is_none()
      && !self.focus_handle.is_focused(window)
      && !self.overlay_focused(window, cx)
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
    let drop_notice = self
      .drop_notice
      .clone()
      .map(|notice| banner(notice, colors).mt_2());
    let reconnecting = self
      .reconnecting
      .then(|| banner("Lost the connection to herdr-core. Reconnecting…", colors).mt_2());
    // A see-through window paints the terminals' background once, behind everything, so a pane
    // shows at the terminals' opacity. The frame around the panes, with the sidebar and the side
    // panel in it, adds a layer of the window's color over it, which makes it always more opaque
    // than the panes.
    let see_through = self.config.window.see_through();
    let base = see_through.map_or(colors.surface, |opacity| {
      glass(hsla(TerminalColors::palette(cx).background), opacity)
    });
    let frame = see_through.map(|opacity| {
      let color = glass(
        colors.surface,
        layer_opacity(opacity, chrome_opacity(opacity)),
      );
      window_frame(color, self.panes_in_sight())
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
          .when(!covered, |area| area.children(self.render_zoom(now, cx)))
          .children(self.render_document(now, window, cx))
          // Over the document, which is still there when it closes.
          .children(self.render_graph(&items, now, window, cx)),
      )
      .children(reconnecting)
      .children(config_error)
      .children(theme_notice)
      .children(wallpaper_notice)
      .children(appearance_notice)
      .children(drop_notice);
    div()
      .when_some(crate::ui_font(cx), |root, family| root.font_family(family))
      .track_focus(&self.focus_handle)
      // A press on something that doesn't take the keyboard leaves it where it was. Without this,
      // the window itself would take it, and what the person types next would go nowhere.
      .on_any_mouse_down(|_, window, _| window.prevent_default())
      .capture_key_down(cx.listener(Self::on_key_down))
      .on_mouse_move(cx.listener(Self::on_drag_move))
      .on_mouse_up(MouseButton::Left, cx.listener(Self::on_drag_end))
      .on_drag_move(cx.listener(Self::on_path_dragged))
      .on_drag_move(cx.listener(Self::on_files_over))
      .relative()
      .flex()
      .size_full()
      .bg(base)
      .children(frame)
      .text_color(colors.text)
      .when(shown > 0.0, |root| {
        root.child(
          div()
            .w(px(self.sidebar_drawn * shown))
            .h_full()
            .flex_none()
            .overflow_hidden()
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
            .child(
              div()
                .w(px(self.panel_drawn))
                .h_full()
                .child(self.render_panel(now, window, cx)),
            ),
        )
      })
      .when(shown > 0.0, |root| {
        root.child(
          self
            .edge_handle(Edge::Sidebar, cx)
            .left(px(self.sidebar_drawn * shown - resize::EDGE_STRIP)),
        )
      })
      .when(panel_shown > 0.0, |root| {
        root.child(
          self
            .edge_handle(Edge::Panel, cx)
            .right(px(self.panel_drawn * panel_shown + 2.0)),
        )
      })
      .children(self.render_more_menu(now, cx))
      .children(self.render_notices(now, window, cx))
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

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn collapsing_a_folder_does_not_make_its_rows_new_on_reopening() {
    let id: FolderId = serde_json::from_str("1").expect("a folder id is a number");
    let mut folder = SidebarFolder {
      id,
      name: "folder".into(),
      collapsed: false,
      pinned: false,
      rows: vec![Entry::Loose("t1".into())],
    };
    let open = sidebar_keys(&[SidebarItem::Folder(folder.clone())]);
    folder.collapsed = true;
    let closed = sidebar_keys(&[SidebarItem::Folder(folder)]);
    assert!(open.contains(&SidebarKey::Row("t1".into())));
    assert_eq!(open, closed);
  }

  #[test]
  fn folder_motion_reverses_without_jumping_and_respects_reduced_motion() {
    let id: FolderId = serde_json::from_str("1").expect("a folder id is a number");
    let mut folder = SidebarFolder {
      id,
      name: "folder".into(),
      collapsed: false,
      pinned: false,
      rows: Vec::new(),
    };
    let mut motions = HashMap::new();
    let start = Instant::now();
    let duration = Duration::from_millis(200);
    track_folders(
      &[SidebarItem::Folder(folder.clone())],
      &mut motions,
      start,
      duration,
    );
    assert_eq!(motions[&id].value(start), 1.0);

    folder.collapsed = true;
    track_folders(
      &[SidebarItem::Folder(folder.clone())],
      &mut motions,
      start,
      duration,
    );
    let halfway = start + Duration::from_millis(100);
    let closing = motions[&id].value(halfway);
    assert!(closing > 0.0 && closing < 1.0);

    folder.collapsed = false;
    track_folders(
      &[SidebarItem::Folder(folder.clone())],
      &mut motions,
      halfway,
      duration,
    );
    assert_eq!(motions[&id].value(halfway), closing);
    assert_eq!(motions[&id].value(halfway + duration), 1.0);

    folder.collapsed = true;
    track_folders(
      &[SidebarItem::Folder(folder)],
      &mut motions,
      halfway,
      Duration::ZERO,
    );
    assert_eq!(motions[&id].value(halfway), 0.0);
    track_folders(&[], &mut motions, halfway, duration);
    assert!(motions.is_empty());
  }
}
