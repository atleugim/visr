//! What the app knows about the core's terminals, kept current from `events.subscribe`.

pub mod graph;
pub mod layout;
pub mod notices;
pub mod sidebar;

use hc_proto::types::{Change, Event, StatusState, SubscribeResult, Terminal, TerminalState};

/// The terminals the core reports, kept current by applying its events in order.
#[derive(Debug, Default)]
pub struct Terminals {
  /// The last sequence applied; older events are already in the state.
  seq: u64,
  terminals: Vec<Terminal>,
  /// Closed by the user: on their way out, and removed as soon as they end.
  closing: Vec<String>,
}

impl Terminals {
  /// Starts from the snapshot `events.subscribe` returned.
  pub fn from_snapshot(snapshot: SubscribeResult) -> Self {
    Self {
      seq: snapshot.seq,
      terminals: snapshot.terminals,
      closing: Vec::new(),
    }
  }

  /// After a `missed` notice or a lost connection: the fresh snapshot replaces everything. Returns
  /// the terminals whose indicator changed unseen meanwhile, with the one each had.
  pub fn reset(&mut self, snapshot: SubscribeResult) -> Vec<(String, Indicator)> {
    self.seq = snapshot.seq;
    let before = std::mem::replace(&mut self.terminals, snapshot.terminals);
    self.closing.clear();
    before
      .into_iter()
      .map(|terminal| (indicator(&terminal), terminal.address))
      .filter(|(before, address)| {
        self
          .get(address)
          .is_some_and(|now| indicator(now) != *before)
      })
      .map(|(before, address)| (address, before))
      .collect()
  }

  /// Marks a terminal as closed by the user: the sidebar stops listing it on its own, and
  /// `clean_exits` reports it once it ends.
  pub fn close(&mut self, address: &str) {
    self.closing.push(address.to_string());
  }

  /// Ended cleanly or closed by the user: about to be removed, so no longer listed.
  fn is_leaving(&self, terminal: &Terminal) -> bool {
    let finished = terminal.state == TerminalState::Finished;
    let closed = self.closing.contains(&terminal.address);
    closed || (finished && terminal.exit_code == Some(0))
  }

  /// Every terminal, in the core's order.
  pub fn list(&self) -> &[Terminal] {
    &self.terminals
  }

  /// The terminal at `address`, if the core has it.
  pub fn get(&self, address: &str) -> Option<&Terminal> {
    self
      .terminals
      .iter()
      .find(|terminal| terminal.address == address)
  }

  /// The session that `address` works for: the one at the top of the terminals that started each
  /// other. `None` when nothing live started it, so it is a session of its own.
  pub fn owner(&self, address: &str) -> Option<&str> {
    let mut current = self.get(address)?;
    let mut owner = None;
    // Bounded, as terminals that name each other as parent have no top.
    for _ in 0..self.terminals.len() {
      let parent = current
        .parent
        .as_deref()
        .and_then(|parent| self.get(parent));
      let Some(parent) = parent.filter(|parent| parent.state == TerminalState::Live) else {
        return owner;
      };
      owner = Some(parent.address.as_str());
      current = parent;
    }
    None
  }

  /// Applies one event; events at or before the last applied sequence are ignored.
  pub fn apply(&mut self, event: &Event) {
    if event.seq <= self.seq {
      return;
    }
    self.seq = event.seq;
    let index = self
      .terminals
      .iter()
      .position(|terminal| terminal.address == event.terminal);
    match (&event.change, index) {
      (Change::Created(terminal), None) => self.terminals.push((**terminal).clone()),
      (Change::Created(terminal), Some(index)) => self.terminals[index] = (**terminal).clone(),
      (Change::Removed, Some(index)) => {
        let removed = self.terminals.remove(index);
        self.closing.retain(|address| *address != removed.address);
      }
      (change, Some(index)) => update(&mut self.terminals[index], change),
      (_, None) => {}
    }
  }
}

fn update(terminal: &mut Terminal, change: &Change) {
  match change {
    Change::Foreground(foreground) => terminal.foreground = Some(foreground.clone()),
    Change::Labels { labels } => terminal.labels = labels.clone(),
    Change::Title { title } => terminal.title = title.clone(),
    Change::Status { status } => terminal.status = status.clone(),
    Change::Finished {
      exit_code, reason, ..
    } => {
      terminal.state = TerminalState::Finished;
      terminal.exit_code = *exit_code;
      terminal.reason = reason.clone();
      terminal.status = None;
      terminal.foreground = None;
    }
    Change::Created(_)
    | Change::Removed
    | Change::Restarted
    | Change::Doc { .. }
    | Change::Other => {}
  }
}

/// Shown terminals that finished: their panes close, as a shell's window closes on `exit`.
/// They stay in the list until removed. One not seen yet was likely just started, so it stays.
pub fn panes_to_close(layout: &layout::Layout, terminals: &Terminals) -> Vec<String> {
  layout
    .shown()
    .into_iter()
    .filter(|address| {
      terminals
        .get(address)
        .is_some_and(|terminal| terminal.state == TerminalState::Finished)
    })
    .map(str::to_string)
    .collect()
}

/// Ended terminals with nothing to look at: exit code 0, like a shell closed with `exit`, or
/// closed by the user. One that failed or was killed on its own stays, to see what happened.
pub fn clean_exits(terminals: &Terminals) -> Vec<String> {
  terminals
    .list()
    .iter()
    .filter(|terminal| terminal.state == TerminalState::Finished && terminals.is_leaving(terminal))
    .map(|terminal| terminal.address.clone())
    .collect()
}

/// A row in the sidebar: a tab with every terminal its panes show, or a terminal shown nowhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
  /// A tab and the terminals its panes show, in reading order.
  Tab {
    index: usize,
    terminals: Vec<String>,
  },
  /// The address of a terminal that no tab shows.
  Loose(String),
}

impl Entry {
  /// The addresses of the terminals this row stands for.
  pub fn terminals(&self) -> Vec<&str> {
    match self {
      Entry::Tab { terminals, .. } => terminals.iter().map(String::as_str).collect(),
      Entry::Loose(address) => vec![address.as_str()],
    }
  }
}

/// What a sidebar row reads: the user's name for it, else its (focused) terminal's.
pub fn entry_label(layout: &layout::Layout, terminals: &Terminals, entry: &Entry) -> String {
  let (custom, address) = match entry {
    Entry::Tab { index, .. } => {
      let tab = &layout.tabs[*index];
      (tab.name.clone(), tab.focused.clone())
    }
    Entry::Loose(address) => (layout.names.get(address).cloned(), address.clone()),
  };
  custom.unwrap_or_else(|| terminals.get(&address).map(display_name).unwrap_or(address))
}

/// The dot next to a terminal in a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indicator {
  /// Idle, or a program that never reports status.
  Quiet,
  /// Running something.
  Working,
  /// Blocked on a permission or a question, or in error: a person should look.
  NeedsYou,
  /// Reported done.
  Done,
  /// The terminal's program ended.
  Finished,
}

/// The dot a terminal gets in a list, from its state and reported status.
pub fn indicator(terminal: &Terminal) -> Indicator {
  if terminal.state == TerminalState::Finished {
    return Indicator::Finished;
  }
  match terminal.status.as_ref().map(|status| status.state) {
    Some(StatusState::Working) => Indicator::Working,
    Some(StatusState::Blocked | StatusState::Error) => Indicator::NeedsYou,
    Some(StatusState::Done) => Indicator::Done,
    Some(StatusState::Idle | StatusState::Unknown) | None => Indicator::Quiet,
  }
}

/// The dot for a group of terminals: the one that needs a person most.
pub fn most_urgent(indicators: impl IntoIterator<Item = Indicator>) -> Indicator {
  let urgency = |indicator: &Indicator| match indicator {
    Indicator::NeedsYou => 4,
    Indicator::Working => 3,
    Indicator::Done => 2,
    Indicator::Finished => 1,
    Indicator::Quiet => 0,
  };
  indicators
    .into_iter()
    .max_by_key(urgency)
    .unwrap_or(Indicator::Quiet)
}

/// The most blocked sessions a count shows exactly; more reads as `9+`.
const BLOCKED_COUNT_CAP: usize = 9;

/// The second cue, besides color, for a group that has terminals needing a person: how many
/// rows do, as a short label. `None` when none do.
pub fn blocked_label(indicators: impl IntoIterator<Item = Indicator>) -> Option<String> {
  let count = indicators
    .into_iter()
    .filter(|indicator| *indicator == Indicator::NeedsYou)
    .count();
  match count {
    0 => None,
    1..=BLOCKED_COUNT_CAP => Some(count.to_string()),
    _ => Some(format!("{BLOCKED_COUNT_CAP}+")),
  }
}

/// Whether a subagent of one of the row's terminals needs a person. The row says so for it while
/// the sidebar doesn't list subagents.
pub fn has_blocked_subagent(entry: &Entry, terminals: &Terminals) -> bool {
  let members = entry.terminals();
  terminals
    .list()
    .iter()
    .filter(|terminal| indicator(terminal) == Indicator::NeedsYou)
    .filter_map(|terminal| terminals.owner(&terminal.address))
    .any(|owner| members.contains(&owner))
}

/// Whether one of the row's terminals started another one.
pub fn has_subagents(entry: &Entry, terminals: &Terminals) -> bool {
  let members = entry.terminals();
  terminals.list().iter().any(|terminal| {
    !terminals.is_leaving(terminal)
      && terminals
        .owner(&terminal.address)
        .is_some_and(|owner| members.contains(&owner))
  })
}

/// The dot a sidebar row shows: a loose terminal's own, or the most urgent of a tab's panes.
/// A tab's finished panes don't count: they fold away and close right after, so their color
/// would only flash on the tab.
pub fn row_indicator(entry: &Entry, terminals: &Terminals) -> Indicator {
  match entry {
    Entry::Tab {
      terminals: panes, ..
    } => most_urgent(
      panes
        .iter()
        .filter_map(|address| terminals.get(address))
        .map(indicator)
        .filter(|dot| *dot != Indicator::Finished),
    ),
    Entry::Loose(address) => terminals.get(address).map_or(Indicator::Quiet, indicator),
  }
}

/// What to call a terminal in a list: its name, the title its program set, or what runs in it.
pub fn display_name(terminal: &Terminal) -> String {
  if let Some(name) = &terminal.name {
    return name.clone();
  }
  if !terminal.title.is_empty() {
    return terminal.title.clone();
  }
  match &terminal.foreground {
    Some(foreground) => foreground.name.clone(),
    None => terminal
      .argv
      .first()
      .cloned()
      .unwrap_or_else(|| terminal.address.clone()),
  }
}

/// The shells a terminal waits for a command in.
const SHELLS: &[&str] = &[
  "bash",
  "cmd",
  "csh",
  "dash",
  "elvish",
  "fish",
  "ksh",
  "nu",
  "powershell",
  "pwsh",
  "sh",
  "tcsh",
  "xonsh",
  "zsh",
];

/// How the prompt hook the core starts PowerShell with begins (`own_shell` in herdr-core).
const CORE_PROMPT_HOOK: &str = "$global:__hc_prompt";

/// The program that would be lost if the terminal ended now. `None` when it already ended, or when
/// it is only a shell waiting for a command. A shell given something to run, like a script, counts.
/// The core reports the foreground program alone, so a job in a shell's background isn't seen.
pub fn running_program(terminal: &Terminal) -> Option<&str> {
  if terminal.state == TerminalState::Finished {
    return None;
  }
  let launched = terminal
    .argv
    .split_first()
    .map(|(command, args)| (program_name(command), args));
  let (name, args) = match &terminal.foreground {
    Some(foreground) => {
      let name = program_name(&foreground.name);
      let args = match foreground.argv.split_first() {
        Some((_, args)) => args,
        // The core couldn't read its command; the terminal's own is known if that is what runs.
        None => launched
          .filter(|(launched, _)| *launched == name)
          .map_or(&[][..], |(_, args)| args),
      };
      (name, args)
    }
    None => launched?,
  };
  // A login shell's name can start with a dash.
  let shell = name.trim_start_matches('-').to_ascii_lowercase();
  let is_shell = SHELLS.contains(&shell.as_str());
  let is_option = |arg: &str| arg.starts_with('-') || (shell == "cmd" && arg.starts_with('/'));
  let core_powershell = matches!(shell.as_str(), "powershell" | "pwsh")
    && is_core_powershell(args)
    && !terminal
      .argv
      .first()
      .is_some_and(|command| is_from_store(command));
  let has_work = !core_powershell && args.iter().any(|arg| !is_option(arg));
  (!is_shell || has_work).then_some(name)
}

/// Whether a program is an app from the Microsoft Store. The core can't see what a Store
/// PowerShell runs (herdr-core#340): it keeps reporting the shell, even with a program running in
/// it, so such a shell can't be taken to be waiting for a command.
fn is_from_store(command: &str) -> bool {
  command.to_ascii_lowercase().contains("\\windowsapps\\")
}

/// Whether these are the arguments the core starts every PowerShell with: its prompt hook, which
/// returns at once and leaves PowerShell waiting for a command. Any other command given with
/// `-NoExit` may still be running, as PowerShell runs scripts in its own process.
fn is_core_powershell(args: &[String]) -> bool {
  matches!(args, [stay, command, hook]
    if stay == "-NoExit" && command == "-Command" && hook.starts_with(CORE_PROMPT_HOOK))
}

/// A command's name, without its folder or a program's extension.
fn program_name(command: &str) -> &str {
  let file = command.rsplit(['/', '\\']).next().unwrap_or(command);
  match file.rsplit_once('.') {
    Some((name, extension)) if extension.eq_ignore_ascii_case("exe") => name,
    _ => file,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_shell_waiting_for_a_command_is_not_a_running_program() {
    use hc_proto::types::Foreground;
    let running = |launched: &[&str], foreground: Option<(&str, &[&str])>, state| {
      let owned = |argv: &[&str]| argv.iter().map(|part| part.to_string()).collect::<Vec<_>>();
      let mut terminals = crate::layout::testing::core(&["t1"]);
      let terminal = &mut terminals.terminals[0];
      terminal.state = state;
      terminal.argv = owned(launched);
      terminal.foreground = foreground.map(|(name, argv)| Foreground {
        pid: 7,
        name: name.into(),
        argv: owned(argv),
        cwd: String::new(),
      });
      running_program(terminal).map(str::to_string)
    };
    let shell = &["/bin/zsh", "-l"][..];
    // How the core starts a PowerShell, with its prompt hook cut short.
    let hook = "$global:__hc_prompt = $function:prompt; function global:prompt { ... }";
    let pwsh = &[
      "C:\\Program Files\\PowerShell\\7\\pwsh.exe",
      "-NoExit",
      "-Command",
      hook,
    ][..];
    let store_pwsh = &[
      "C:\\Users\\me\\AppData\\Local\\Microsoft\\WindowsApps\\pwsh.exe",
      "-NoExit",
      "-Command",
      hook,
    ][..];
    for (launched, foreground, expected) in [
      (shell, Some(("zsh", shell)), None),
      (shell, Some(("-zsh", &["-zsh"][..])), None),
      (shell, None, None),
      (&["C:\\Windows\\PowerShell.exe", "-NoLogo"], None, None),
      (&["C:\\Windows\\CMD.EXE", "/K"], None, None),
      (&["cmd.exe", "/K", "build.bat"], None, Some("cmd")),
      (pwsh, Some(("pwsh.exe", pwsh)), None),
      (store_pwsh, Some(("pwsh.exe", store_pwsh)), Some("pwsh")),
      (&["pwsh.exe", "-Command", "build.ps1"], None, Some("pwsh")),
      (
        &["powershell.exe", "-NoExit", "-Command", "ls"],
        None,
        Some("powershell"),
      ),
      (
        &["pwsh.exe", "-NoExit", "-File", "long.ps1"],
        None,
        Some("pwsh"),
      ),
      (
        &["pwsh.exe", "-File", "work.ps1", "-NoExit"],
        None,
        Some("pwsh"),
      ),
      (shell, Some(("vim", &["vim", "a.txt"])), Some("vim")),
      (shell, Some(("bash", &["bash", "build.sh"])), Some("bash")),
      (shell, Some(("zsh", &[])), None),
      (&["bash", "build.sh"], Some(("bash", &[])), Some("bash")),
      (&["claude"], None, Some("claude")),
    ] {
      let program = running(launched, foreground, TerminalState::Live);
      assert_eq!(program.as_deref(), expected, "{launched:?} {foreground:?}");
    }
    let ended = running(&["claude"], None, TerminalState::Finished);
    assert_eq!(ended, None);
  }

  #[test]
  fn the_most_urgent_indicator_wins() {
    let urgent = |dots: &[Indicator]| most_urgent(dots.iter().copied());
    assert_eq!(
      urgent(&[Indicator::Quiet, Indicator::Done, Indicator::Working]),
      Indicator::Working
    );
    assert_eq!(
      urgent(&[Indicator::Finished, Indicator::NeedsYou]),
      Indicator::NeedsYou
    );
    assert_eq!(
      urgent(&[Indicator::Finished, Indicator::Done]),
      Indicator::Done
    );
    assert_eq!(
      urgent(&[Indicator::Quiet, Indicator::Finished]),
      Indicator::Finished
    );
    assert_eq!(urgent(&[]), Indicator::Quiet);
  }

  #[test]
  fn a_fresh_snapshot_says_what_the_changed_terminals_were() {
    use hc_proto::types::Status;
    let dotted = |states: &[(&str, StatusState)]| {
      let addresses: Vec<&str> = states.iter().map(|(address, _)| *address).collect();
      let mut terminals = crate::layout::testing::core(&addresses);
      for (terminal, (_, state)) in terminals.terminals.iter_mut().zip(states) {
        terminal.status = Some(Status {
          state: *state,
          app: String::new(),
          title: String::new(),
          msg: String::new(),
          progress: None,
        });
      }
      terminals
    };
    let mut terminals = dotted(&[
      ("t1", StatusState::Working),
      ("t2", StatusState::Working),
      ("gone", StatusState::Working),
    ]);
    let after = dotted(&[
      ("t1", StatusState::Blocked),
      ("t2", StatusState::Working),
      ("new", StatusState::Blocked),
    ]);
    let changed = terminals.reset(SubscribeResult {
      seq: 9,
      channel: None,
      terminals: after.terminals,
    });
    assert_eq!(changed, vec![("t1".to_string(), Indicator::Working)]);
  }

  #[test]
  fn blocked_rows_are_counted_in_a_short_label() {
    let label = |dots: &[Indicator]| blocked_label(dots.iter().copied());
    assert_eq!(label(&[]), None);
    assert_eq!(label(&[Indicator::Working, Indicator::Done]), None);
    assert_eq!(
      label(&[Indicator::NeedsYou, Indicator::Quiet]).as_deref(),
      Some("1")
    );
    assert_eq!(label(&[Indicator::NeedsYou; 9]).as_deref(), Some("9"));
    assert_eq!(label(&[Indicator::NeedsYou; 10]).as_deref(), Some("9+"));
  }

  #[test]
  fn a_tab_dot_skips_finished_panes_and_a_loose_one_shows_its_own() {
    use hc_proto::types::{Status, StatusState, TerminalState};
    let mut terminals = crate::layout::testing::core(&["t1", "t2", "t3"]);
    terminals.terminals[1].state = TerminalState::Finished;
    terminals.terminals[2].state = TerminalState::Finished;
    let tab = |panes: &[&str]| Entry::Tab {
      index: 0,
      terminals: panes.iter().map(|pane| pane.to_string()).collect(),
    };
    assert_eq!(
      row_indicator(&tab(&["t1", "t2"]), &terminals),
      Indicator::Quiet
    );
    terminals.terminals[0].status = Some(Status {
      state: StatusState::Working,
      app: String::new(),
      title: String::new(),
      msg: String::new(),
      progress: None,
    });
    assert_eq!(
      row_indicator(&tab(&["t1", "t2"]), &terminals),
      Indicator::Working
    );
    assert_eq!(
      row_indicator(&Entry::Loose("t3".into()), &terminals),
      Indicator::Finished
    );
  }
}
