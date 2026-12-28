//! Closing a pane, a tab or a sidebar row, which ends its terminals. It asks first when a program
//! would end with them.

use app_state::running_program;
use gpui::{PromptButton, PromptLevel};

use super::*;
use crate::agents::Agent;

impl Workspace {
  /// Closes the focused pane of the active tab.
  pub(super) fn close_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let focused = self.layout.focused().map(str::to_string);
    self.close_asking(focused.into_iter().collect(), window, cx);
  }

  /// Closes the active tab with all its panes.
  pub(super) fn close_active_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let shown = self.layout.active().map(|tab| tab.root.leaves());
    let shown = shown.into_iter().flatten().map(str::to_string).collect();
    self.close_asking(shown, window, cx);
  }

  /// Closes a sidebar row: a tab's panes, or the one loose terminal.
  pub(super) fn close_row(&mut self, row: &str, window: &mut Window, cx: &mut Context<Self>) {
    let Some(entry) = self.find_row(row) else {
      // The row went away under its open menu, which still has to be drawn closing.
      cx.notify();
      return;
    };
    let addresses = entry.terminals().into_iter().map(str::to_string).collect();
    self.close_asking(addresses, window, cx);
  }

  /// Closes the terminals at once when they are only waiting for a command, else once the person
  /// says so. It keeps their addresses, as the layout may change while the question is open.
  fn close_asking(&mut self, addresses: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
    let running: Vec<&str> = addresses
      .iter()
      .filter_map(|address| {
        let terminal = self.terminals.get(address)?;
        let program = running_program(terminal)?;
        Some(Agent::of(terminal).map_or(program, |agent| agent.name()))
      })
      .collect();
    let Some((question, detail)) = close_question(&running) else {
      self.close_terminals(&addresses, window, cx);
      return;
    };
    // The button that asked may have moved the focus: the keyboard follows it, whatever the answer.
    self.changed(window, cx);
    let answer = window.prompt(
      PromptLevel::Warning,
      &question,
      Some(detail),
      &[PromptButton::cancel("Cancel"), PromptButton::new("Close")],
      cx,
    );
    self._confirm_close = Some(cx.spawn_in(window, async move |this, cx| {
      if answer.await != Ok(1) {
        return;
      }
      let _ = this.update_in(cx, |workspace, window, cx| {
        workspace.close_terminals(&addresses, window, cx);
      });
    }));
  }

  /// Ends the terminals and takes their panes away: a pane closed without ending its terminal
  /// would only come back in the sidebar. One that couldn't be ended keeps its pane.
  fn close_terminals(&mut self, addresses: &[String], window: &mut Window, cx: &mut Context<Self>) {
    let closed: Vec<&String> = addresses
      .iter()
      .filter(|address| self.close_address(address))
      .collect();
    if let [address] = closed[..] {
      self.close_pane(address, window, cx);
    } else {
      for address in closed {
        self.layout.stop_showing(address);
      }
    }
    self.changed(window, cx);
  }
}

/// The question to ask before ending these programs, and what closing does. `None` with nothing
/// running.
fn close_question(running: &[&str]) -> Option<(String, &'static str)> {
  match running {
    [] => None,
    [program] => Some((
      format!("{program} is still running"),
      "Closing will end it.",
    )),
    [first, second] => Some((
      format!("{first} and {second} are still running"),
      "Closing will end them.",
    )),
    more => Some((
      format!("{} programs are still running", more.len()),
      "Closing will end them.",
    )),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn closing_asks_only_about_what_is_running() {
    let question = |running: &[&str]| close_question(running).map(|(question, _)| question);
    assert_eq!(question(&[]), None);
    assert_eq!(
      question(&["Claude"]).as_deref(),
      Some("Claude is still running")
    );
    assert_eq!(
      question(&["Claude", "npm"]).as_deref(),
      Some("Claude and npm are still running")
    );
    assert_eq!(
      question(&["Claude", "npm", "vim"]).as_deref(),
      Some("3 programs are still running")
    );
  }
}
