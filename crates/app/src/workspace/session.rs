//! Talking to the core: the connection's notices, saving the layout, and starting and ending
//! terminals.

use gpui::ClipboardItem;

use super::*;
use crate::agents::Agent;

impl Workspace {
  /// A new connection after the old one dropped: fresh state, and every pane attaches again.
  pub(super) fn reconnected(
    &mut self,
    client: Arc<Client>,
    snapshot: SubscribeResult,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    crate::about::set_core_version(&client.hello().version, cx);
    self.client = client;
    let changed = self.terminals.reset(snapshot);
    self.reconnecting = false;
    self.panes.clear();
    for address in panes_to_close(&self.layout, &self.terminals) {
      self.layout.stop_showing(&address);
    }
    self.remove_clean_exits();
    self.reset_model_looks(cx);
    self.raise_missed_notices(&changed, window, cx);
    self.keep_overlay_focus(window, cx, Self::changed);
  }

  pub(super) fn remove_clean_exits(&self) {
    for terminal in clean_exits(&self.terminals) {
      let _ = self
        .client
        .call::<_, RemoveResult>("terminal.rm", &TerminalParams { terminal });
    }
  }

  pub(super) fn save(&mut self) {
    let saved = self
      .client
      .doc_set(LAYOUT_DOC, &self.layout, self.layout_version);
    // Someone else wrote it since: this window's layout wins. Any other failure is not a reason
    // to write again.
    let saved = match saved {
      Err(error) if error.is_conflict() => self
        .client
        .doc_get::<serde_json::Value>(LAYOUT_DOC)
        .and_then(|(_, version)| self.client.doc_set(LAYOUT_DOC, &self.layout, version)),
      other => other,
    };
    if let Ok(version) = saved {
      self.layout_version = version;
    }
  }

  pub(super) fn sync_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    // Every tab keeps its views, not just the one in sight: coming back to a tab shows its
    // screen as it is, instead of attaching again and redrawing at a new size.
    let shown: Vec<String> = self
      .layout
      .shown()
      .into_iter()
      .map(str::to_string)
      .collect();
    self.panes.retain(|address, _| shown.contains(address));
    for address in &shown {
      if self.panes.contains_key(address) {
        continue;
      }
      match self.open_pane(address.clone(), window, cx) {
        Some(pane) => {
          self.panes.insert(address.clone(), pane);
        }
        // Gone or finished since the layout was saved: drop its pane.
        None => self.layout.stop_showing(address),
      }
    }
    // A pane that left the layout starts in its place if it is shown again.
    self
      .zoom
      .take_if(|zoom| !self.panes.contains_key(&zoom.address));
    self.retire_more_menu();
    // A row or folder being renamed keeps the keyboard until it is done, and the graph or
    // a document keeps it while it hides the panes.
    if self.renaming.is_none()
      && !self.cover_open()
      && let Some(focused) = self.layout.focused()
      && let Some(pane) = self.panes.get(focused)
    {
      pane.view.update(cx, |view, cx| view.focus(window, cx));
    }
  }

  fn open_pane(
    &mut self,
    address: String,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> Option<Pane> {
    let size = self.started_sizes.remove(&address);
    let font = self.drawn_font();
    let attachment =
      TerminalView::attach(&self.client, address.clone(), size, &font, window).ok()?;
    let view = cx.new(|cx| TerminalView::new(attachment, &font, window, cx));
    let printed = address.clone();
    let output = cx.subscribe(&view, move |workspace, _, _: &Output, cx| {
      workspace.note_output(&printed, cx);
    });
    let focused = cx.subscribe(&view, move |workspace, _, _: &PaneFocused, cx| {
      workspace.layout.focus(&address);
      workspace.save();
      workspace.note_focus(cx);
      cx.notify();
    });
    let dropped = cx.subscribe(&view, |workspace, _, dropped: &FilesDropped, cx| {
      workspace.note_dropped(&dropped.left_out, cx);
    });
    let selected = cx.subscribe(&view, |workspace, _, selected: &Selected, cx| {
      if workspace.config.copy_on_select {
        cx.write_to_clipboard(ClipboardItem::new_string(selected.0.clone()));
      }
    });
    Some(Pane {
      view,
      _dropped: dropped,
      _focused: focused,
      _output: output,
      _selected: selected,
    })
  }

  /// Shows which dropped files weren't typed, for a while. A drop with none clears the last one's.
  fn note_dropped(&mut self, left_out: &[String], cx: &mut Context<Self>) {
    self.drop_notice = crate::input::left_out_message(left_out).map(Into::into);
    self._drop_notice_timer = self.drop_notice.is_some().then(|| {
      cx.spawn(async move |this, cx| {
        cx.background_executor().timer(DROP_NOTICE_TIME).await;
        let _ = this.update(cx, |workspace, cx| {
          workspace.drop_notice = None;
          cx.notify();
        });
      })
    });
    cx.notify();
  }

  pub(super) fn on_notice(&mut self, notice: Notice, window: &mut Window, cx: &mut Context<Self>) {
    let before = self.layout.clone();
    let mut reattach = false;
    let mut finished = false;
    match notice {
      Notice::Event(event) => {
        match event.change {
          // Its stream ended with the lost program; dropping the pane makes it attach again.
          Change::Restarted => reattach = self.panes.remove(&event.terminal).is_some(),
          Change::Removed => {
            self.layout.forget(&event.terminal);
            // A pane folding away leaves the layout when its motion ends.
            if !self.is_closing(&event.terminal) {
              self.layout.stop_showing(&event.terminal);
            }
          }
          Change::Finished { .. } => finished = true,
          _ => {}
        }
        let model_status = |terminals: &Terminals| {
          let terminal = terminals.get(&event.terminal);
          (
            terminal.and_then(Agent::of),
            terminal.and_then(|terminal| terminal.status.as_ref().map(|status| status.state)),
          )
        };
        let before_status = model_status(&self.terminals);
        let before_dot = self.terminals.get(&event.terminal).map(indicator);
        self.terminals.apply(&event);
        match event.change {
          Change::Restarted => self.forget_model(&event.terminal),
          Change::Created(_) => {
            self.forget_model(&event.terminal);
            self.sync_model_looks(Some(&event.terminal), cx);
          }
          Change::Foreground(_) | Change::Finished { .. } | Change::Removed => {
            self.sync_model_looks(Some(&event.terminal), cx);
          }
          Change::Status { .. } => {
            if let Some(before) = before_dot {
              self.raise_notice(&event.terminal, before, window, cx);
            }
            let after_status = model_status(&self.terminals);
            if before_status.0 != after_status.0 {
              self.sync_model_looks(Some(&event.terminal), cx);
            } else if before_status.1 != after_status.1 {
              // An agent writes its session when it starts or ends a turn.
              self.look_at_model(&event.terminal, cx);
            }
          }
          _ => {}
        }
        // What the panel shows follows the active terminal's folder, which changes with its
        // foreground program and status.
        let of_panel = matches!(
          event.change,
          Change::Foreground(_) | Change::Status { .. } | Change::Finished { .. }
        );
        if of_panel && self.layout.focused() == Some(event.terminal.as_str()) {
          self.refresh_panel(cx);
        }
        if finished {
          self.remove_clean_exits();
          // An editor run in a pane may have just saved `config.toml`.
          self.check_config(window, cx);
        }
      }
      Notice::Missed(params) => {
        if let Some(snapshot) = missed_snapshot(params) {
          let changed = self.terminals.reset(snapshot);
          self.reset_model_looks(cx);
          self.raise_missed_notices(&changed, window, cx);
        }
      }
      Notice::Heartbeat | Notice::Other { .. } => {}
    }
    for address in panes_to_close(&self.layout, &self.terminals) {
      if self.is_closing(&address) {
        continue;
      }
      // An open subagent that ended gives way to the session it worked for.
      let alone = self.layout.focused() == Some(address.as_str())
        && self
          .layout
          .active()
          .is_some_and(|tab| tab.root.leaves().len() == 1);
      let owner = self.terminals.owner(&address).map(str::to_string);
      match owner.filter(|_| alone && self.subagents() == Subagents::InGraph) {
        Some(owner) => {
          self.layout.stop_showing(&address);
          self.layout.show(&owner);
        }
        None => self.close_pane(&address, window, cx),
      }
    }
    // Saving only on a real change: a save is itself a `doc` event, so saving on every notice
    // would never stop.
    if self.layout != before {
      self.keep_overlay_focus(window, cx, Self::changed);
    } else {
      let graph_was_open = self.graph_open();
      self.refresh_graph(window, cx);
      if reattach || (graph_was_open && !self.graph_open()) {
        self.keep_overlay_focus(window, cx, Self::sync_panes);
      }
      self.settle_notices(window, cx);
      cx.notify();
    }
  }

  /// An empty argv starts the machine's own shell; a template name starts that template.
  /// `size` is what the program should first think its pane is: no bigger than the pane will be,
  /// or its first lines wrap (zsh shows a stray `%`).
  /// Without a `cwd` it starts in the folder set for new terminals, or in the home folder when
  /// none is set or it is gone.
  pub(super) fn start(
    &mut self,
    argv: Vec<String>,
    size: Option<(u16, u16)>,
    cwd: Option<String>,
  ) -> Option<String> {
    let cwd = cwd.or_else(|| {
      let set = self.config.new_terminal_folder.clone();
      let folder = set
        .filter(|folder| folder.is_dir())
        .or_else(std::env::home_dir)?;
      Some(folder.to_string_lossy().into_owned())
    });
    let params = RunParams {
      argv,
      cwd,
      size: size.map(|(cols, rows)| Size { cols, rows }),
      ..Default::default()
    };
    let terminal = self
      .client
      .call::<_, Terminal>("terminal.run", &params)
      .ok()?;
    // Its first attach keeps this size, so its shell is not resized right after it starts.
    self
      .started_sizes
      .insert(terminal.address.clone(), (terminal.cols, terminal.rows));
    Some(terminal.address)
  }

  /// Kills a live terminal or removes a finished one. Returns whether its pane may close.
  pub(super) fn close_address(&mut self, address: &str) -> bool {
    let Some(terminal) = self.terminals.get(address) else {
      return true;
    };
    let params = TerminalParams {
      terminal: address.to_string(),
    };
    let ended = if terminal.state == TerminalState::Live {
      self
        .client
        .call::<_, Terminal>("terminal.kill", &params)
        .is_ok()
    } else {
      self
        .client
        .call::<_, RemoveResult>("terminal.rm", &params)
        .is_ok()
    };
    if ended {
      self.terminals.close(address);
    }
    ended
  }
}
