//! Sessions as a graph: a folder's or a single one, the subagents they started, and where each
//! sits.

use std::collections::HashSet;

use hc_proto::types::{Terminal, TerminalState};

use crate::layout::{FolderId, Layout};
use crate::sidebar::{SidebarItem, find_row};
use crate::{Entry, Terminals, display_name, entry_label};

/// A line from a session to a subagent it started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
  pub from: String,
  pub to: String,
}

/// The node a folder's sessions hang from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderNode {
  pub id: FolderId,
  /// What the graph calls the node, where a session's has its address.
  pub key: String,
}

/// Whose sessions a graph shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
  Folder(FolderId),
  /// The sidebar row that holds this terminal.
  Row(String),
}

/// Agents laid out in rows, top down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graph {
  /// The folder's own node, alone in the first row. `None` for a single row's graph and for a
  /// folder with no agents.
  pub folder: Option<FolderNode>,
  /// A session sits one row below the one that started it, or below the folder.
  pub rows: Vec<Vec<String>>,
  pub lines: Vec<Line>,
}

/// Where a node sits: its row from the top, and its offset from the middle of that row, in node
/// widths.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
  pub row: usize,
  pub offset: f32,
}

/// A keyboard step between nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toward {
  Up,
  Down,
  Left,
  Right,
}

/// The live agents in `scope`, by `is_agent`, and their live subagents, laid out as a graph.
/// A shell is left out, but agents it started are still shown. `None` when the folder or the row
/// isn't in `items`.
pub fn graph(
  items: &[SidebarItem],
  scope: &Scope,
  terminals: &Terminals,
  is_agent: impl Fn(&Terminal) -> bool,
) -> Option<Graph> {
  let rows = match scope {
    Scope::Folder(id) => items.iter().find_map(|item| match item {
      SidebarItem::Folder(held) if held.id == *id => Some(held.rows.as_slice()),
      _ => None,
    })?,
    Scope::Row(address) => std::slice::from_ref(find_row(items, address)?),
  };
  let order = agents_in(rows, terminals, is_agent);
  let shown: HashSet<&str> = order.iter().copied().collect();

  let folder = match scope {
    Scope::Folder(id) if !order.is_empty() => Some(FolderNode {
      id: *id,
      key: format!("folder-{id}"),
    }),
    _ => None,
  };
  let folder_key = folder.as_ref().map(|folder| folder.key.as_str());
  let parent_of = |address: &str| line_parent(address, &shown, terminals);
  let lines = order
    .iter()
    .filter_map(|&to| {
      Some(Line {
        from: parent_of(to).or(folder_key)?.to_string(),
        to: to.to_string(),
      })
    })
    .collect();

  let mut rows: Vec<Vec<String>> = folder_key.iter().map(|key| vec![key.to_string()]).collect();
  let first_row = rows.len();
  for &address in &order {
    let row = first_row + depth_of(address, order.len(), parent_of);
    if rows.len() <= row {
      rows.resize_with(row + 1, Vec::new);
    }
    rows[row].push(address.to_string());
  }
  Some(Graph {
    folder,
    rows,
    lines,
  })
}

/// Whether the graph of a folder with these rows has an agent to show.
pub fn has_agents(
  rows: &[Entry],
  terminals: &Terminals,
  is_agent: impl Fn(&Terminal) -> bool,
) -> bool {
  !agents_in(rows, terminals, is_agent).is_empty()
}

/// The live agents in `rows` and the ones they started, each session before its subagents.
fn agents_in<'a>(
  rows: &'a [Entry],
  terminals: &'a Terminals,
  is_agent: impl Fn(&Terminal) -> bool,
) -> Vec<&'a str> {
  let mut order: Vec<&str> = Vec::new();
  let mut seen: HashSet<&str> = HashSet::new();
  let members = rows.iter().flat_map(|entry| entry.terminals());
  for member in members.filter_map(|address| terminals.get(address)) {
    walk(member, terminals, &mut seen, &mut order);
  }
  order.retain(|address| {
    terminals
      .get(address)
      .is_some_and(|terminal| terminal.state == TerminalState::Live && is_agent(terminal))
  });
  order
}

impl Graph {
  /// Every node in reading order: rows top down and left to right.
  pub fn nodes(&self) -> impl Iterator<Item = &str> + '_ {
    self.rows.iter().flatten().map(String::as_str)
  }

  /// The folder whose node is `node`; `None` for a session's.
  pub fn folder_at(&self, node: &str) -> Option<FolderId> {
    let folder = self.folder.as_ref()?;
    (folder.key == node).then_some(folder.id)
  }

  /// Where `address` sits, if it is a node.
  pub fn spot(&self, address: &str) -> Option<Spot> {
    self.rows.iter().enumerate().find_map(|(row, nodes)| {
      let column = nodes.iter().position(|node| node == address)?;
      Some(Spot {
        row,
        offset: offset(column, nodes.len()),
      })
    })
  }

  /// The node one step `toward` a direction from `from`. Up and down go to the nearest row with
  /// nodes, and take the node closest to `from`, the left one on a tie. Left and right take the
  /// neighbor in the same row.
  pub fn step(&self, from: &str, toward: Toward) -> Option<&str> {
    let spot = self.spot(from)?;
    let nodes = &self.rows[spot.row];
    let column = nodes.iter().position(|node| node == from)?;
    let target = match toward {
      Toward::Left => return nodes.get(column.checked_sub(1)?).map(String::as_str),
      Toward::Right => return nodes.get(column + 1).map(String::as_str),
      Toward::Up => (0..spot.row)
        .rev()
        .find(|&row| !self.rows[row].is_empty())?,
      Toward::Down => (spot.row + 1..self.rows.len()).find(|&row| !self.rows[row].is_empty())?,
    };
    let nodes = &self.rows[target];
    let distance = |column: usize| (offset(column, nodes.len()) - spot.offset).abs();
    (0..nodes.len())
      .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
      .map(|column| nodes[column].as_str())
  }

  /// The node to select: the first of `wanted` that is a node, else the first session. Callers
  /// pass the current selection, then the active session.
  pub fn pick<'a>(&self, wanted: impl IntoIterator<Item = &'a str>) -> Option<String> {
    wanted
      .into_iter()
      .find(|address| self.nodes().any(|node| node == *address))
      .or_else(|| self.nodes().find(|node| self.folder_at(node).is_none()))
      .map(str::to_string)
  }
}

/// What a node is called: what its sidebar row reads when the row holds only this terminal, else
/// the terminal's own name, and the address when the core doesn't know it.
pub fn node_label(
  layout: &Layout,
  terminals: &Terminals,
  items: &[SidebarItem],
  address: &str,
) -> String {
  match find_row(items, address) {
    Some(entry) if entry.terminals().len() == 1 => entry_label(layout, terminals, entry),
    _ => terminals
      .get(address)
      .map_or_else(|| address.to_string(), display_name),
  }
}

/// What a session says it is doing: the title of its status, else its message.
pub fn activity(terminal: &Terminal) -> Option<&str> {
  let status = terminal.status.as_ref()?;
  [status.title.as_str(), status.msg.as_str()]
    .into_iter()
    .find(|text| !text.is_empty())
}

/// Visits a live terminal, then the subagents it started, by address, each once.
fn walk<'a>(
  terminal: &'a Terminal,
  terminals: &'a Terminals,
  seen: &mut HashSet<&'a str>,
  order: &mut Vec<&'a str>,
) {
  let address = terminal.address.as_str();
  if terminal.state != TerminalState::Live
    || terminals.is_leaving(terminal)
    || !seen.insert(address)
  {
    return;
  }
  order.push(address);
  let mut children: Vec<&Terminal> = terminals
    .list()
    .iter()
    .filter(|child| child.parent.as_deref() == Some(address))
    .collect();
  children.sort_unstable_by_key(|child| child.address.as_str());
  for child in children {
    walk(child, terminals, seen, order);
  }
}

/// The node that started `address`, when it is still live and the line can be drawn.
fn line_parent<'a>(
  address: &str,
  nodes: &HashSet<&str>,
  terminals: &'a Terminals,
) -> Option<&'a str> {
  let child = terminals.get(address)?;
  let parent = terminals.get(child.parent.as_deref()?)?;
  let live = parent.state == TerminalState::Live;
  (live && nodes.contains(parent.address.as_str())).then_some(parent.address.as_str())
}

/// How many lines lead up from `address` to a node with none above it. `limit` stops a loop of
/// sessions that each name the next as their parent.
fn depth_of<'a>(
  address: &'a str,
  limit: usize,
  parent_of: impl Fn(&str) -> Option<&'a str>,
) -> usize {
  let mut depth = 0;
  let mut current = address;
  while let Some(parent) = parent_of(current) {
    depth += 1;
    if depth >= limit {
      break;
    }
    current = parent;
  }
  depth
}

/// Where column `column` of a row of `len` nodes sits from the row's middle, in node widths.
fn offset(column: usize, len: usize) -> f32 {
  column as f32 - (len - 1) as f32 / 2.0
}

#[cfg(test)]
mod tests;
