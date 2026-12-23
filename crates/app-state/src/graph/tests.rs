//! Tests for the folder graph.

use super::*;
use crate::layout::Axis;
use crate::layout::testing::{core, folder, id, layout_with, top};
use crate::sidebar::Subagents;
use hc_proto::types::{Status, StatusState, TerminalState};

fn sidebar_items(layout: &Layout, terminals: &Terminals, subagents: Subagents) -> Vec<SidebarItem> {
  crate::sidebar::sidebar_items(layout, terminals, subagents, |_| true)
}

fn terminal<'a>(terminals: &'a mut Terminals, address: &str) -> &'a mut hc_proto::types::Terminal {
  terminals
    .terminals
    .iter_mut()
    .find(|terminal| terminal.address == address)
    .expect("the fixture has this terminal")
}

fn started(terminals: &mut Terminals, child: &str, parent: &str) {
  let child = terminal(terminals, child);
  child.parent = Some(parent.to_string());
  child.status = status("", "");
}

/// `t1` and `t2` in folder 1 and `t3` outside, each running an agent.
fn base() -> (Vec<SidebarItem>, Terminals) {
  let mut terminals = core(&["t1", "t2", "t3", "t4", "t5"]);
  for agent in ["t1", "t2", "t3"] {
    terminal(&mut terminals, agent).status = status("", "");
  }
  let layout = layout_with(&[], vec![folder(1, false, &["t1", "t2"]), top("t3")]);
  (
    sidebar_items(&layout, &terminals, Subagents::InGraph),
    terminals,
  )
}

fn graph_of(items: &[SidebarItem], terminals: &Terminals) -> Graph {
  graph(items, &Scope::Folder(id(1)), terminals, has_status).expect("folder 1 exists")
}

fn has_status(terminal: &Terminal) -> bool {
  terminal.status.is_some()
}

fn names(row: &[&str]) -> Vec<String> {
  row.iter().map(|address| address.to_string()).collect()
}

fn line(from: &str, to: &str) -> Line {
  Line {
    from: from.into(),
    to: to.into(),
  }
}

/// `t4` and `t5` started by `t1`.
fn fan() -> Graph {
  let (items, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  started(&mut terminals, "t5", "t1");
  graph_of(&items, &terminals)
}

#[test]
fn a_folders_agents_hang_from_it_in_sidebar_order() {
  let (items, terminals) = base();
  let graph = graph_of(&items, &terminals);
  assert_eq!(graph.rows, vec![names(&["folder-1"]), names(&["t1", "t2"])]);
  assert_eq!(
    graph.lines,
    vec![line("folder-1", "t1"), line("folder-1", "t2")]
  );
  assert_eq!(graph.folder_at("folder-1"), Some(id(1)));
  assert_eq!(graph.folder_at("t2"), None);
}

#[test]
fn a_missing_folder_has_no_graph() {
  let (items, terminals) = base();
  assert_eq!(
    graph(&items, &Scope::Folder(id(9)), &terminals, has_status),
    None
  );
}

#[test]
fn subagents_hang_under_the_session_that_started_them() {
  let (items, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  let graph = graph_of(&items, &terminals);
  assert_eq!(
    graph.rows,
    vec![names(&["folder-1"]), names(&["t1", "t2"]), names(&["t4"])]
  );
  assert!(graph.lines.contains(&line("t1", "t4")));
}

#[test]
fn deeper_subagents_go_a_row_further_down() {
  let (items, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  started(&mut terminals, "t5", "t4");
  let graph = graph_of(&items, &terminals);
  assert_eq!(
    graph.rows,
    vec![
      names(&["folder-1"]),
      names(&["t1", "t2"]),
      names(&["t4"]),
      names(&["t5"])
    ]
  );
}

#[test]
fn children_of_one_session_sit_side_by_side_by_address() {
  let (items, mut terminals) = base();
  started(&mut terminals, "t5", "t1");
  started(&mut terminals, "t4", "t1");
  let graph = graph_of(&items, &terminals);
  assert_eq!(
    graph.rows,
    vec![
      names(&["folder-1"]),
      names(&["t1", "t2"]),
      names(&["t4", "t5"])
    ]
  );
}

#[test]
fn a_subagent_goes_with_its_session_wherever_it_was_filed() {
  let (_, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  let layout = layout_with(
    &[],
    vec![folder(1, false, &["t1", "t2"]), folder(2, false, &["t4"])],
  );
  let items = sidebar_items(&layout, &terminals, Subagents::InGraph);
  let graph = graph_of(&items, &terminals);
  assert!(graph.lines.contains(&line("t1", "t4")));
}

#[test]
fn an_agent_that_closes_leaves_the_graph() {
  let (items, mut terminals) = base();
  terminal(&mut terminals, "t2").status = None;
  let graph = graph_of(&items, &terminals);
  assert_eq!(graph.rows, vec![names(&["folder-1"]), names(&["t1"])]);

  terminal(&mut terminals, "t1").state = TerminalState::Finished;
  let graph = graph_of(&items, &terminals);
  assert_eq!(graph.nodes().next(), None);
  assert_eq!(graph.folder, None);
}

#[test]
fn a_failed_terminal_does_not_bring_its_children_into_a_graph() {
  let (items, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  started(&mut terminals, "t5", "t4");
  let failed = terminal(&mut terminals, "t4");
  failed.state = TerminalState::Finished;
  failed.exit_code = Some(1);
  assert!(graph_of(&items, &terminals).spot("t5").is_none());

  // Failed terminals can still have a sidebar row of their own.
  let failed = terminal(&mut terminals, "t1");
  failed.state = TerminalState::Finished;
  failed.exit_code = Some(1);
  started(&mut terminals, "t5", "t1");
  assert!(graph_of(&items, &terminals).spot("t5").is_none());
}

#[test]
fn a_subagent_that_returns_to_a_shell_leaves_the_graph() {
  let (items, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  assert!(graph_of(&items, &terminals).spot("t4").is_some());

  terminal(&mut terminals, "t4").status = None;
  assert!(graph_of(&items, &terminals).spot("t4").is_none());
}

#[test]
fn what_a_closed_agent_started_hangs_from_the_folder() {
  let (items, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  terminal(&mut terminals, "t1").status = None;
  let graph = graph_of(&items, &terminals);
  assert_eq!(graph.rows, vec![names(&["folder-1"]), names(&["t4", "t2"])]);
  assert!(graph.lines.contains(&line("folder-1", "t4")));
}

#[test]
fn spots_center_each_row() {
  let graph = fan();
  let spot = |address| graph.spot(address).map(|spot| (spot.row, spot.offset));
  assert_eq!(spot("folder-1"), Some((0, 0.0)));
  assert_eq!(spot("t1"), Some((1, -0.5)));
  assert_eq!(spot("t2"), Some((1, 0.5)));
  assert_eq!(spot("t4"), Some((2, -0.5)));
  assert_eq!(spot("t5"), Some((2, 0.5)));
  assert_eq!(spot("t9"), None);
}

#[test]
fn steps_move_to_the_nearest_node() {
  let graph = fan();
  assert_eq!(graph.step("folder-1", Toward::Down), Some("t1"));
  assert_eq!(graph.step("t1", Toward::Down), Some("t4"));
  assert_eq!(graph.step("t4", Toward::Right), Some("t5"));
  assert_eq!(graph.step("t5", Toward::Up), Some("t2"));
  assert_eq!(graph.step("t2", Toward::Up), Some("folder-1"));
  assert_eq!(graph.step("folder-1", Toward::Up), None);
  assert_eq!(graph.step("t4", Toward::Down), None);
  assert_eq!(graph.step("t5", Toward::Right), None);
  assert_eq!(graph.step("t1", Toward::Left), None);
}

#[test]
fn status_changes_do_not_move_nodes() {
  let (items, mut terminals) = base();
  let status = |state| {
    Some(Status {
      state,
      app: String::new(),
      title: String::new(),
      msg: String::new(),
      progress: None,
    })
  };
  terminal(&mut terminals, "t1").status = status(StatusState::Done);
  terminal(&mut terminals, "t2").status = status(StatusState::Done);
  let before = graph_of(&items, &terminals);
  terminal(&mut terminals, "t1").status = status(StatusState::Working);
  terminal(&mut terminals, "t2").status = status(StatusState::Blocked);
  assert_eq!(graph_of(&items, &terminals), before);
}

#[test]
fn a_folder_has_agents_when_one_of_its_sessions_or_their_subagents_is_one() {
  let mut terminals = core(&["t1", "t2", "t3"]);
  let layout = layout_with(&[], vec![folder(1, false, &["t1"]), top("t2")]);
  let folder_has_agents = |terminals: &Terminals| {
    let items = sidebar_items(&layout, terminals, Subagents::InGraph);
    let Some(SidebarItem::Folder(folder)) = items.first() else {
      panic!("the folder is first");
    };
    has_agents(&folder.rows, terminals, has_status)
  };
  assert!(!folder_has_agents(&terminals), "only a shell");
  terminal(&mut terminals, "t2").status = status("", "");
  assert!(!folder_has_agents(&terminals), "the agent is outside");
  started(&mut terminals, "t3", "t1");
  assert!(folder_has_agents(&terminals), "the shell started an agent");
  terminal(&mut terminals, "t3").state = TerminalState::Finished;
  assert!(!folder_has_agents(&terminals), "the agent ended");
}

#[test]
fn selection_stays_or_falls_back() {
  let (_, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  let layout = layout_with(
    &[],
    vec![
      folder(1, false, &["t1", "t2"]),
      top("t3"),
      folder(2, false, &[]),
    ],
  );
  let items = sidebar_items(&layout, &terminals, Subagents::InGraph);
  let graph = graph_of(&items, &terminals);
  assert_eq!(graph.pick(["t4"]), Some("t4".to_string()));
  assert_eq!(graph.pick(["t9", "t2"]), Some("t2".to_string()));
  assert_eq!(graph.pick(["t9", "t3"]), Some("t1".to_string()));
  let empty =
    super::graph(&items, &Scope::Folder(id(2)), &terminals, has_status).expect("folder 2 exists");
  assert_eq!(empty.nodes().next(), None);
  assert_eq!(empty.pick(["t1"]), None);
}

fn status(title: &str, msg: &str) -> Option<Status> {
  Some(Status {
    state: StatusState::Working,
    app: String::new(),
    title: title.into(),
    msg: msg.into(),
    progress: None,
  })
}

#[test]
fn a_node_reads_like_its_own_row() {
  let mut terminals = core(&["t1", "t2", "t3"]);
  terminal(&mut terminals, "t2").title = "claude".into();
  let mut layout = layout_with(&[], vec![top("t1")]);
  layout.names.insert("t1".into(), "api".into());
  layout.new_tab("t2");
  layout.split(Axis::Horizontal, "t3");
  layout.tabs[0].name = Some("pair".into());
  let items = sidebar_items(&layout, &terminals, Subagents::InGraph);
  let label = |address| node_label(&layout, &terminals, &items, address);
  assert_eq!(label("t1"), "api");
  assert_eq!(label("t2"), "claude");
  assert_eq!(label("t9"), "t9");
}

#[test]
fn activity_prefers_the_title_then_the_message() {
  let mut terminals = core(&["t1", "t2", "t3", "t4"]);
  terminal(&mut terminals, "t1").status = status("Editing x.rs", "m");
  terminal(&mut terminals, "t2").status = status("", "Waiting");
  terminal(&mut terminals, "t3").status = status("", "");
  let activity_of = |address| activity(terminals.get(address).expect("the fixture has it"));
  assert_eq!(activity_of("t1"), Some("Editing x.rs"));
  assert_eq!(activity_of("t2"), Some("Waiting"));
  assert_eq!(activity_of("t3"), None);
  assert_eq!(activity_of("t4"), None);
}

#[test]
fn sessions_that_name_each_other_as_parent_still_make_a_graph() {
  let (_, mut terminals) = base();
  terminal(&mut terminals, "t4").status = status("", "");
  let layout = layout_with(&[], vec![folder(1, false, &["t1", "t2", "t4"])]);
  let items = sidebar_items(&layout, &terminals, Subagents::InGraph);
  started(&mut terminals, "t1", "t4");
  started(&mut terminals, "t4", "t1");
  let graph = graph_of(&items, &terminals);
  let mut nodes: Vec<&str> = graph.nodes().collect();
  nodes.sort_unstable();
  assert_eq!(nodes, ["folder-1", "t1", "t2", "t4"]);
}

#[test]
fn a_session_outside_folders_has_a_graph_of_its_own() {
  let (items, mut terminals) = base();
  started(&mut terminals, "t4", "t3");
  let graph =
    graph(&items, &Scope::Row("t3".into()), &terminals, has_status).expect("t3 has a row");
  assert_eq!(graph.folder, None);
  assert_eq!(graph.rows, vec![names(&["t3"]), names(&["t4"])]);
}

#[test]
fn a_subagent_that_finishes_leaves_the_graph() {
  let (items, mut terminals) = base();
  started(&mut terminals, "t4", "t1");
  let child = terminal(&mut terminals, "t4");
  child.state = TerminalState::Finished;
  child.exit_code = Some(1);
  let to_child = line("t1", "t4");
  assert!(!graph_of(&items, &terminals).lines.contains(&to_child));
  terminal(&mut terminals, "t4").exit_code = Some(0);
  assert!(!graph_of(&items, &terminals).lines.contains(&to_child));
}
