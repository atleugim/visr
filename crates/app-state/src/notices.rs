//! What to tell the person about their sessions while they look at something else: which status
//! changes raise a notice, and for how long it holds.

use crate::layout::Layout;
use crate::{Indicator, Terminals, display_name, indicator};

/// The most cards shown at once, so they never cover the terminals.
const MAX_CARDS: usize = 3;

/// What a notice says about its session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
  /// It is blocked or in error: a person should look.
  NeedsYou,
  /// It finished its turn.
  Done,
}

/// News of one session the person wasn't looking at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
  /// The session's terminal.
  pub address: String,
  pub kind: NoticeKind,
  /// Raised while Visr wasn't in front, so the system shows it too.
  pub away: bool,
}

impl Notice {
  /// A session that finished while the person was away was told by the system: a card on their
  /// return would only repeat it.
  fn has_card(&self) -> bool {
    !(self.away && self.kind == NoticeKind::Done)
  }

  fn holds(&self, terminals: &Terminals) -> bool {
    let now = terminals.get(&self.address).map(indicator);
    now
      == Some(match self.kind {
        NoticeKind::NeedsYou => Indicator::NeedsYou,
        NoticeKind::Done => Indicator::Done,
      })
  }
}

/// The notices that still hold, oldest first, one per terminal at most.
#[derive(Debug, Default)]
pub struct Notices {
  list: Vec<Notice>,
}

impl Notices {
  /// Adds a notice as the latest, in place of an earlier one of its terminal.
  pub fn add(&mut self, notice: Notice) {
    self.remove(&notice.address);
    self.list.push(notice);
  }

  /// Takes the terminal's notice away, if it has one.
  pub fn remove(&mut self, address: &str) -> Option<Notice> {
    let index = self
      .list
      .iter()
      .position(|notice| notice.address == address)?;
    Some(self.list.remove(index))
  }

  /// Takes away the notices of terminals that are in sight, changed status or ended, and returns
  /// them.
  pub fn settle(&mut self, terminals: &Terminals, in_sight: &[&str]) -> Vec<Notice> {
    self
      .list
      .extract_if(.., |notice| {
        in_sight.contains(&notice.address.as_str()) || !notice.holds(terminals)
      })
      .collect()
  }

  pub fn is_empty(&self) -> bool {
    self.list.is_empty()
  }

  /// The notice raised last, with a card or not.
  pub fn latest(&self) -> Option<&Notice> {
    self.list.last()
  }

  /// The notices to show as cards, newest first. Older ones wait for these to go.
  pub fn cards(&self) -> Vec<&Notice> {
    self
      .list
      .iter()
      .rev()
      .filter(|notice| notice.has_card())
      .take(MAX_CARDS)
      .collect()
  }
}

/// The notice a session's change of indicator raises. A subagent reports to the session that
/// started it, so it tells the person only when it needs them.
pub fn notice_kind(before: Indicator, after: Indicator, is_subagent: bool) -> Option<NoticeKind> {
  match (before, after) {
    (Indicator::NeedsYou, Indicator::NeedsYou) => None,
    (_, Indicator::NeedsYou) => Some(NoticeKind::NeedsYou),
    (Indicator::Working | Indicator::NeedsYou, Indicator::Done) if !is_subagent => {
      Some(NoticeKind::Done)
    }
    _ => None,
  }
}

/// The terminals the person can see: the active tab's, unless the graph covers them or one of them
/// is zoomed over the rest.
pub fn in_sight<'a>(layout: &'a Layout, zoomed: Option<&'a str>, graph_open: bool) -> Vec<&'a str> {
  if graph_open {
    return Vec::new();
  }
  match (zoomed, layout.active()) {
    (Some(zoomed), _) => vec![zoomed],
    (None, Some(tab)) => tab.root.leaves(),
    (None, None) => Vec::new(),
  }
}

/// What the person knows a session by: the name they gave its tab or its row, else its terminal's.
pub fn session_name(layout: &Layout, terminals: &Terminals, address: &str) -> String {
  let tab = layout
    .tabs
    .iter()
    .find(|tab| tab.root.leaves().contains(&address));
  let custom = match tab {
    Some(tab) => tab.name.as_ref(),
    None => layout.names.get(address),
  };
  custom
    .cloned()
    .or_else(|| terminals.get(address).map(display_name))
    .unwrap_or_else(|| address.to_string())
}

#[cfg(test)]
mod tests {
  use hc_proto::types::{Status, StatusState, TerminalState};

  use super::*;
  use crate::layout::Axis;
  use crate::layout::testing::{core, layout_with};

  fn notice(address: &str, kind: NoticeKind) -> Notice {
    Notice {
      address: address.into(),
      kind,
      away: false,
    }
  }

  fn set_status(terminals: &mut Terminals, address: &str, state: StatusState) {
    let terminal = terminals
      .terminals
      .iter_mut()
      .find(|terminal| terminal.address == address)
      .expect("the fixture has this terminal");
    terminal.status = Some(Status {
      state,
      app: String::new(),
      title: String::new(),
      msg: String::new(),
      progress: None,
    });
  }

  fn addresses(notices: &[&Notice]) -> Vec<String> {
    notices
      .iter()
      .map(|notice| notice.address.clone())
      .collect()
  }

  #[test]
  fn a_notice_is_raised_once_when_the_status_changes() {
    use Indicator::*;
    let raised = |before, after| notice_kind(before, after, false);
    assert_eq!(raised(Working, NeedsYou), Some(NoticeKind::NeedsYou));
    assert_eq!(raised(NeedsYou, NeedsYou), None);
    assert_eq!(raised(Working, Done), Some(NoticeKind::Done));
    assert_eq!(raised(NeedsYou, Done), Some(NoticeKind::Done));
    assert_eq!(raised(Quiet, Done), None);
    assert_eq!(raised(Done, Done), None);
    assert_eq!(raised(Working, Finished), None);
  }

  #[test]
  fn a_subagent_tells_only_that_it_needs_you() {
    use Indicator::*;
    assert_eq!(
      notice_kind(Working, NeedsYou, true),
      Some(NoticeKind::NeedsYou)
    );
    assert_eq!(notice_kind(Working, Done, true), None);
  }

  #[test]
  fn the_graph_and_a_zoomed_pane_hide_the_rest() {
    let mut layout = layout_with(&["t3", "t1"], Vec::new());
    layout.split(Axis::Horizontal, "t2");
    assert_eq!(in_sight(&layout, None, false), vec!["t1", "t2"]);
    assert_eq!(in_sight(&layout, Some("t1"), false), vec!["t1"]);
    assert!(in_sight(&layout, None, true).is_empty());
    assert!(in_sight(&Layout::default(), None, false).is_empty());
  }

  #[test]
  fn a_notice_goes_when_it_no_longer_holds() {
    let mut terminals = core(&["seen", "resumed", "ended", "waiting"]);
    set_status(&mut terminals, "seen", StatusState::Blocked);
    set_status(&mut terminals, "resumed", StatusState::Working);
    set_status(&mut terminals, "waiting", StatusState::Error);
    terminals.terminals[2].state = TerminalState::Finished;
    let mut notices = Notices::default();
    for address in ["seen", "resumed", "ended", "gone", "waiting"] {
      notices.add(notice(address, NoticeKind::NeedsYou));
    }
    let removed = notices.settle(&terminals, &["seen"]);
    assert_eq!(
      addresses(&removed.iter().collect::<Vec<_>>()),
      ["seen", "resumed", "ended", "gone"]
    );
    assert_eq!(addresses(&notices.cards()), ["waiting"]);
  }

  #[test]
  fn the_newest_three_have_cards() {
    let mut notices = Notices::default();
    for address in ["t1", "t2", "t3", "t4"] {
      notices.add(notice(address, NoticeKind::NeedsYou));
    }
    assert_eq!(addresses(&notices.cards()), ["t4", "t3", "t2"]);
    assert!(notices.remove("t4").is_some());
    assert_eq!(addresses(&notices.cards()), ["t3", "t2", "t1"]);
    assert_eq!(notices.remove("t4"), None);
  }

  #[test]
  fn a_done_notice_raised_away_has_no_card_but_is_the_latest() {
    let mut notices = Notices::default();
    let away = |address: &str, kind| Notice {
      away: true,
      ..notice(address, kind)
    };
    notices.add(away("t1", NoticeKind::NeedsYou));
    notices.add(away("t2", NoticeKind::Done));
    assert_eq!(addresses(&notices.cards()), ["t1"]);
    assert_eq!(
      notices.latest().map(|notice| notice.address.as_str()),
      Some("t2")
    );
  }

  #[test]
  fn a_new_notice_replaces_the_terminals_earlier_one() {
    let mut notices = Notices::default();
    notices.add(notice("t1", NoticeKind::NeedsYou));
    notices.add(notice("t1", NoticeKind::Done));
    assert_eq!(notices.cards(), [&notice("t1", NoticeKind::Done)]);
  }

  #[test]
  fn a_session_is_called_what_its_row_is() {
    let mut terminals = core(&["t1", "t2", "t3"]);
    for terminal in &mut terminals.terminals {
      terminal.title = format!("title of {}", terminal.address);
    }
    let mut layout = layout_with(&["t1"], Vec::new());
    layout.tabs[0].name = Some("my tab".into());
    layout.names.insert("t2".into(), "my row".into());
    let name = |address| session_name(&layout, &terminals, address);
    assert_eq!(name("t1"), "my tab");
    assert_eq!(name("t2"), "my row");
    assert_eq!(name("t3"), "title of t3");
  }
}
