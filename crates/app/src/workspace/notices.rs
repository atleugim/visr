//! Telling the person about sessions they aren't looking at: cards over the window, and the
//! system's notifications while Visr isn't in front.

use std::path::Path;

use app_state::notices::{Notice, NoticeKind, in_sight, notice_kind, session_name};
use gpui::{AnyWindowHandle, SystemNotification};
use ui::notice_card::{NoticeCard, notice_card};
use ui::status::StatusMark;
use ui::tokens::{NOTICE_RIGHT, NOTICE_TOP};

use super::*;
use crate::agents::{Agent, cwd_of};

/// How long the card of a session that is done stays: enough to read it in passing.
const DONE_NOTICE_TIME: Duration = Duration::from_secs(8);

/// What a notice's card needs besides the notice.
pub(super) struct NoticeCardState {
  pub(super) shown: Tween,
  focus: FocusHandle,
  close_focus: FocusHandle,
  /// Takes the notice away after a while, when it doesn't wait for the person.
  _timer: Option<Task<()>>,
}

impl NoticeCardState {
  fn has_focus(&self, window: &Window) -> bool {
    self.focus.is_focused(window) || self.close_focus.is_focused(window)
  }
}

impl Workspace {
  /// Tells the person that `address` needs them or is done, when that is news: its status was
  /// `before`, and it isn't in sight.
  pub(super) fn raise_notice(
    &mut self,
    address: &str,
    before: Indicator,
    window: &Window,
    cx: &mut Context<Self>,
  ) {
    let Some(terminal) = self.terminals.get(address) else {
      return;
    };
    let is_subagent = self.terminals.owner(address).is_some();
    let Some(kind) = notice_kind(before, indicator(terminal), is_subagent) else {
      return;
    };
    let wanted = match kind {
      NoticeKind::NeedsYou => self.config.notifications.needs_you,
      NoticeKind::Done => self.config.notifications.done,
    };
    let away = !in_front(window, cx);
    if !wanted || (!away && self.in_sight().contains(&address)) {
      return;
    }
    if away {
      let (title, body) = self.notice_text_of(terminal, kind);
      // A newer one with the same tag takes the earlier one's place.
      cx.show_system_notification(SystemNotification {
        tag: address.to_string().into(),
        title: title.into(),
        body: body.into(),
        actions: Vec::new(),
      });
    } else {
      self.dismiss_notice(address, cx);
    }
    let expires = !away && kind == NoticeKind::Done;
    let timer = expires.then(|| {
      let address = address.to_string();
      cx.spawn(async move |this, cx| {
        cx.background_executor().timer(DONE_NOTICE_TIME).await;
        let _ = this.update(cx, |workspace, cx| workspace.dismiss_notice(&address, cx));
      })
    });
    self.notices.add(Notice {
      address: address.to_string(),
      kind,
      away,
    });
    let card = NoticeCardState {
      shown: Tween::new(0.0, 1.0, Instant::now(), motion::duration()),
      focus: cx.focus_handle(),
      close_focus: cx.focus_handle(),
      _timer: timer,
    };
    self.remove_card(address);
    self.notice_cards.insert(address.to_string(), card);
    self.play_sound(self.config.notifications.sound, cx);
    cx.notify();
  }

  pub(super) fn play_sound(&mut self, sound: config::Sound, cx: &App) {
    let playing = cx
      .background_executor()
      .spawn(async move { crate::sounds::play(sound) });
    self._sound = Some(playing);
  }

  /// Raises the notices of what `changed` while the core's events didn't reach Visr.
  pub(super) fn raise_missed_notices(
    &mut self,
    changed: &[(String, Indicator)],
    window: &Window,
    cx: &mut Context<Self>,
  ) {
    for (address, before) in changed {
      self.raise_notice(address, *before, window, cx);
    }
  }

  /// Takes away the notices the person has no more use for: the session came in sight, went on or
  /// ended.
  pub(super) fn settle_notices(&mut self, window: &Window, cx: &mut Context<Self>) {
    if self.notices.is_empty() {
      return;
    }
    let mut notices = std::mem::take(&mut self.notices);
    let seen = if in_front(window, cx) {
      self.in_sight()
    } else {
      Vec::new()
    };
    let settled = notices.settle(&self.terminals, &seen);
    self.notices = notices;
    for notice in settled {
      self.forget_notice(&notice, cx);
    }
  }

  /// Opens the session of the latest notice, if there is one.
  pub(super) fn open_latest_notice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    if let Some(address) = self.notices.latest().map(|notice| notice.address.clone()) {
      self.open_notice(&address, window, cx);
    }
  }

  /// A click on one of the system's notifications brings Visr forward and opens its session.
  pub(super) fn open_from_system_notices(window: AnyWindowHandle, cx: &mut Context<Self>) {
    let workspace = cx.weak_entity();
    cx.on_system_notification_response(move |response, cx| {
      // Both fail only when the window closed, and Visr quits with it.
      let _ = cx.update_window(window, |_, window, cx| {
        cx.activate(true);
        window.activate_window();
        workspace.update(cx, |workspace, cx| {
          workspace.open_notice(&response.tag, window, cx);
        })
      });
    });
  }

  /// The cards, newest on top, in the window's top right corner.
  pub(super) fn render_notices(
    &self,
    now: Instant,
    window: &Window,
    cx: &mut Context<Self>,
  ) -> Option<impl IntoElement + use<>> {
    let notices = self.notices.cards();
    if notices.is_empty() {
      return None;
    }
    let colors = Colors::active(cx);
    // Tab stays inside an open menu.
    let tab_stop = !self.menu_open();
    let cards: Vec<_> = notices
      .into_iter()
      .filter_map(|notice| {
        let terminal = self.terminals.get(&notice.address)?;
        let state = self.notice_cards.get(&notice.address)?;
        let (title, details) = self.notice_text_of(terminal, notice.kind);
        let card = NoticeCard {
          mark: match notice.kind {
            NoticeKind::NeedsYou => StatusMark::NeedsYou,
            NoticeKind::Done => StatusMark::Done,
          },
          title: title.into(),
          details: details.into(),
          focus: state.focus.clone().tab_stop(tab_stop),
          close_focus: state.close_focus.clone().tab_stop(tab_stop),
        };
        let shown = state.shown.value(now);
        let (opened, closed) = (notice.address.clone(), notice.address.clone());
        let id = SharedString::from(format!("notice-{}", notice.address));
        let close = cx.listener(move |workspace, _, _, cx| workspace.dismiss_notice(&closed, cx));
        Some(
          notice_card(id, card, colors, window, close)
            .opacity(shown)
            .on_click(cx.listener(move |workspace, _, window, cx| {
              workspace.open_notice(&opened, window, cx);
            })),
        )
      })
      .collect();
    Some(
      div()
        .absolute()
        .top(px(NOTICE_TOP))
        .right(px(NOTICE_RIGHT))
        .flex()
        .flex_col()
        .gap_2()
        .on_key_down(cx.listener(Self::on_overlay_key))
        .children(cards),
    )
  }

  fn open_notice(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
    self.dismiss_notice(address, cx);
    self.open_session(address, window, cx);
  }

  fn dismiss_notice(&mut self, address: &str, cx: &mut Context<Self>) {
    if let Some(notice) = self.notices.remove(address) {
      self.forget_notice(&notice, cx);
    }
  }

  /// Moves the keyboard to the newest card, or back to the terminal when a card has it.
  pub(super) fn toggle_notices_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    if self.notices_focused(window) {
      self.focus_content(window, cx);
    } else {
      self.focus_first_notice(window, cx);
    }
  }

  /// Moves the keyboard to the newest card, and says whether there was one.
  pub(super) fn focus_first_notice(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
    let notices = self.notices.cards();
    let newest = notices
      .first()
      .and_then(|notice| self.notice_cards.get(&notice.address));
    if let Some(card) = newest {
      window.focus(&card.focus, cx);
    }
    newest.is_some()
  }

  pub(super) fn notices_focused(&self, window: &Window) -> bool {
    self
      .notice_cards
      .values()
      .any(|card| card.has_focus(window))
  }

  /// Whether the keyboard is on a card that is no longer drawn, as newer ones took its place.
  pub(super) fn hidden_card_focused(&self, window: &Window) -> bool {
    let shown = self.notices.cards();
    self.notice_cards.iter().any(|(address, card)| {
      card.has_focus(window) && !shown.iter().any(|notice| notice.address == *address)
    })
  }

  fn remove_card(&mut self, address: &str) {
    if let Some(card) = self.notice_cards.remove(address) {
      self.left_cards.extend([card.focus, card.close_focus]);
    }
  }

  /// Clears what a notice just taken off the list left on screen.
  fn forget_notice(&mut self, notice: &Notice, cx: &mut Context<Self>) {
    self.remove_card(&notice.address);
    if notice.away {
      // The dismissal goes on without its task.
      drop(cx.dismiss_system_notification(&notice.address));
    }
    cx.notify();
  }

  /// The terminals drawn in the window now. A pane on its way out of its zoom shows the rest.
  fn in_sight(&self) -> Vec<&str> {
    let zoomed = self
      .zoomed()
      .filter(|zoom| zoom.tween.target() > 0.0)
      .map(|zoom| zoom.address.as_str());
    in_sight(&self.layout, zoomed, self.graph_open())
  }

  fn notice_text_of(&self, terminal: &Terminal, kind: NoticeKind) -> (String, String) {
    let who =
      Agent::of(terminal).map_or_else(|| display_name(terminal), |agent| agent.name().to_string());
    let folder = Path::new(cwd_of(terminal))
      .file_name()
      .map(|name| name.to_string_lossy());
    let session = session_name(&self.layout, &self.terminals, &terminal.address);
    notice_text(&who, kind, folder.as_deref(), &session)
  }
}

/// Whether the person is in Visr: in the main window, which is being updated, or another one.
fn in_front(window: &Window, cx: &mut App) -> bool {
  window.is_window_active()
    || cx.windows().into_iter().any(|other| {
      // The window being updated can't be reached this way, and was asked above.
      other
        .update(cx, |_, window, _| window.is_window_active())
        .unwrap_or(false)
    })
}

/// A notice's title and the line under it. The agent's own message is left out, as the system
/// shows notifications on a locked screen too.
fn notice_text(
  who: &str,
  kind: NoticeKind,
  folder: Option<&str>,
  session: &str,
) -> (String, String) {
  let title = match kind {
    NoticeKind::NeedsYou => format!("{who} needs you"),
    NoticeKind::Done => format!("{who} is done"),
  };
  let details = match folder {
    Some(folder) => format!("{folder} · {session}"),
    None => session.to_string(),
  };
  (title, details)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_notice_names_the_agent_the_folder_and_the_session() {
    let text = |kind, folder| notice_text("Claude", kind, folder, "fix login");
    assert_eq!(
      text(NoticeKind::NeedsYou, Some("visr")),
      ("Claude needs you".into(), "visr · fix login".into())
    );
    assert_eq!(
      text(NoticeKind::Done, None),
      ("Claude is done".into(), "fix login".into())
    );
  }
}
