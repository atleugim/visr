//! The sidebar as the person arranged it: rows at the top level and in folders.

use std::collections::HashSet;

use crate::layout::{FolderId, Layout, Place};
use crate::{Entry, Terminals};

mod drag;

pub use drag::{DropSpot, Hover, drop_spot, dropped};

/// A folder as the sidebar shows it, with its rows in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarFolder {
  pub id: FolderId,
  pub name: String,
  pub collapsed: bool,
  pub pinned: bool,
  pub rows: Vec<Entry>,
}

/// One line at the sidebar's top level: a row, or a folder with its rows. The pinned lines come
/// first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarItem {
  Row { entry: Entry, pinned: bool },
  Folder(SidebarFolder),
}

impl SidebarItem {
  /// Whether the line is kept at the top of the sidebar.
  pub fn pinned(&self) -> bool {
    match self {
      SidebarItem::Row { pinned, .. } => *pinned,
      SidebarItem::Folder(folder) => folder.pinned,
    }
  }
}

/// A line of the sidebar: a row, known by its first terminal, or a folder, by its id. Rows
/// move and tabs renumber, so neither is known by its place.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SidebarKey {
  Row(String),
  Folder(FolderId),
}

/// Where the terminals that another live terminal started are found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subagents {
  /// Only in the graph of the session they work for.
  InGraph,
  /// In the sidebar, like any other terminal.
  Listed,
}

/// The sidebar as shown: every tab, then every loose terminal that isn't leaving, each placed by
/// its best ranked terminal in the layout's order. Terminals the order doesn't list go last, in the
/// core's order, at the top level. A row that holds only running subagents is left out when they
/// are `InGraph`; `is_agent` identifies the terminals the graph can show.
pub fn sidebar_items(
  layout: &Layout,
  terminals: &Terminals,
  subagents: Subagents,
  is_agent: impl Fn(&hc_proto::types::Terminal) -> bool,
) -> Vec<SidebarItem> {
  build_sidebar(layout, terminals, subagents, is_agent, None, |_| {})
}

/// The row a numbered shortcut opens, counting from 0: the rows of `items` from the top, with a
/// folder's rows in its place even while it is closed, so a number never changes on its own, and
/// the folders' own lines not counted.
pub fn numbered_row(items: &[SidebarItem], number: usize) -> Option<&Entry> {
  let mut rows = items.iter().flat_map(|item| match item {
    SidebarItem::Row { entry, .. } => std::slice::from_ref(entry),
    SidebarItem::Folder(folder) => folder.rows.as_slice(),
  });
  rows.nth(number)
}

/// Edits the requested sidebar projection without losing saved placements for omitted subagents.
pub fn edit_sidebar(
  layout: &mut Layout,
  terminals: &Terminals,
  subagents: Subagents,
  is_agent: impl Fn(&hc_proto::types::Terminal) -> bool,
  edit: impl FnOnce(&[SidebarItem]) -> Option<Vec<SidebarItem>>,
) -> bool {
  edit_sidebar_including(layout, terminals, subagents, is_agent, None, edit)
}

/// Edits a visible row, or the real saved row of the focused pane when its tab is graph-hidden.
pub fn edit_sidebar_row(
  layout: &mut Layout,
  terminals: &Terminals,
  subagents: Subagents,
  is_agent: impl Fn(&hc_proto::types::Terminal) -> bool,
  row: &str,
  edit: impl FnOnce(&[SidebarItem]) -> Option<Vec<SidebarItem>>,
) -> bool {
  let included_tab = (layout.focused() == Some(row)).then_some(layout.active_tab);
  edit_sidebar_including(layout, terminals, subagents, is_agent, included_tab, edit)
}

/// Includes a targeted tab without exposing or rearranging any other hidden rows.
fn edit_sidebar_including(
  layout: &mut Layout,
  terminals: &Terminals,
  subagents: Subagents,
  is_agent: impl Fn(&hc_proto::types::Terminal) -> bool,
  included_tab: Option<usize>,
  edit: impl FnOnce(&[SidebarItem]) -> Option<Vec<SidebarItem>>,
) -> bool {
  let mut hidden = HashSet::new();
  let items = build_sidebar(
    layout,
    terminals,
    subagents,
    is_agent,
    included_tab,
    |addresses| {
      hidden.extend(addresses.iter().map(|address| address.to_string()));
    },
  );
  let Some(items) = edit(&items) else {
    return false;
  };
  layout.arrange(&items, &hidden);
  true
}

/// Reports omissions from the graph projection separately from removed terminals.
fn build_sidebar(
  layout: &Layout,
  terminals: &Terminals,
  subagents: Subagents,
  is_agent: impl Fn(&hc_proto::types::Terminal) -> bool,
  included_tab: Option<usize>,
  mut on_hidden: impl FnMut(&[&str]),
) -> Vec<SidebarItem> {
  let tabs = layout
    .tabs
    .iter()
    .enumerate()
    .map(|(index, tab)| Entry::Tab {
      index,
      terminals: tab.root.leaves().into_iter().map(str::to_string).collect(),
    });
  let shown = layout.shown();
  let loose = terminals
    .list()
    .iter()
    // One about to be removed would flash in the list until it is.
    .filter(|terminal| {
      !shown.contains(&terminal.address.as_str()) && !terminals.is_leaving(terminal)
    })
    .map(|terminal| Entry::Loose(terminal.address.clone()));
  let places = layout.places();
  let arranged = places.len();
  let rank = |address: &str| {
    let listed = places
      .iter()
      .enumerate()
      .find_map(|(index, place)| match place {
        Place::Terminal {
          address: known,
          folder,
        } if *known == address => Some((index, *folder)),
        _ => None,
      });
    listed.unwrap_or_else(|| {
      let core = terminals
        .list()
        .iter()
        .position(|terminal| terminal.address == address);
      (arranged + core.unwrap_or(usize::MAX - arranged), None)
    })
  };
  let mut rows: Vec<(usize, Option<FolderId>, Entry)> = tabs
    .chain(loose)
    .filter_map(|entry| {
      let addresses = entry.terminals();
      if subagents == Subagents::InGraph
        && !matches!(&entry, Entry::Tab { index, .. } if Some(*index) == included_tab)
        && only_subagents(&addresses, terminals, &is_agent)
      {
        on_hidden(&addresses);
        return None;
      }
      let (rank, folder) = addresses
        .into_iter()
        .map(rank)
        .min_by_key(|(rank, _)| *rank)?;
      Some((rank, folder, entry))
    })
    .collect();
  rows.sort_by_key(|(rank, ..)| *rank);

  let mut items: Vec<(usize, SidebarItem)> = Vec::new();
  for (index, place) in places.iter().enumerate() {
    if let Place::Folder(folder) = place {
      let rows = rows
        .iter()
        .filter(|(_, held, _)| *held == Some(folder.id))
        .map(|(.., entry)| entry.clone())
        .collect();
      items.push((
        index,
        SidebarItem::Folder(SidebarFolder {
          id: folder.id,
          name: folder.name.clone(),
          collapsed: folder.collapsed,
          pinned: folder.pinned,
          rows,
        }),
      ));
    }
  }
  items.extend(
    rows
      .into_iter()
      .filter(|(_, folder, _)| folder.is_none())
      .map(|(rank, _, entry)| {
        let pinned = entry
          .terminals()
          .iter()
          .any(|address| layout.pinned.iter().any(|known| known == address));
        (rank, SidebarItem::Row { entry, pinned })
      }),
  );
  items.sort_by_key(|(rank, _)| *rank);
  items.into_iter().map(|(_, item)| item).collect()
}

fn only_subagents(
  addresses: &[&str],
  terminals: &Terminals,
  is_agent: &impl Fn(&hc_proto::types::Terminal) -> bool,
) -> bool {
  addresses.iter().all(|address| {
    terminals.owner(address).is_some() && terminals.get(address).is_some_and(is_agent)
  })
}

/// The session the active tab's subagent works for, when the tab shows nothing but agents accepted
/// by `is_agent` and so has no row of its own.
pub fn active_owner<'a>(
  layout: &Layout,
  terminals: &'a Terminals,
  is_agent: impl Fn(&hc_proto::types::Terminal) -> bool,
) -> Option<&'a str> {
  let shown = layout.active()?.root.leaves();
  if !only_subagents(&shown, terminals, &is_agent) {
    return None;
  }
  terminals.owner(shown.first()?)
}

/// The row holding this terminal, at the top level or in a folder.
pub fn find_row<'a>(items: &'a [SidebarItem], terminal: &str) -> Option<&'a Entry> {
  let holds = |entry: &&Entry| entry.terminals().contains(&terminal);
  items.iter().find_map(|item| match item {
    SidebarItem::Row { entry, .. } => Some(entry).filter(holds),
    SidebarItem::Folder(folder) => folder.rows.iter().find(holds),
  })
}

/// The folder holding this terminal's row; `None` at the top level or with no such row.
pub fn folder_of(items: &[SidebarItem], terminal: &str) -> Option<FolderId> {
  items.iter().find_map(|item| match item {
    SidebarItem::Folder(folder)
      if folder
        .rows
        .iter()
        .any(|entry| entry.terminals().contains(&terminal)) =>
    {
      Some(folder.id)
    }
    _ => None,
  })
}

/// Which way a row or a folder moves in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
  Up,
  Down,
}

/// Moves a row one step. It swaps with its neighbor, but crosses a folder's edge when it meets
/// one: it enters an open folder, leaves a folder at its first or last row, and jumps over a
/// collapsed one. A row moved within a collapsed folder opens it. It stays among the pinned lines
/// or among the others. `None` when it can't move.
pub fn moved_row(
  items: &[SidebarItem],
  row: &str,
  direction: Direction,
) -> Option<Vec<SidebarItem>> {
  let mut items = items.to_vec();
  let spot = locate(&items, row)?;
  let up = direction == Direction::Up;
  match spot.inner {
    Some(at) => {
      let rows = &mut folder_at(&mut items, spot.top).rows;
      let next = if up { at.checked_sub(1) } else { Some(at + 1) };
      match next.filter(|next| *next < rows.len()) {
        Some(next) => {
          rows.swap(at, next);
          folder_at(&mut items, spot.top).collapsed = false;
        }
        None => {
          let entry = rows.remove(at);
          let pinned = items[spot.top].pinned();
          items.insert(
            spot.top + usize::from(!up),
            SidebarItem::Row { entry, pinned },
          );
        }
      }
    }
    None => {
      let next = if up {
        spot.top.checked_sub(1)
      } else {
        Some(spot.top + 1)
      };
      let next = next
        .filter(|next| *next < items.len())
        .filter(|next| items[*next].pinned() == items[spot.top].pinned())?;
      match &mut items[next] {
        SidebarItem::Folder(folder) if !folder.collapsed => {
          let SidebarItem::Row { entry, .. } = items.remove(spot.top) else {
            return None;
          };
          let folder = folder_at(&mut items, next - usize::from(!up));
          if up {
            folder.rows.push(entry);
          } else {
            folder.rows.insert(0, entry);
          }
        }
        _ => items.swap(spot.top, next),
      }
    }
  }
  Some(items)
}

/// Swaps a folder with the top-level item next to it, a row or another folder, among the pinned
/// lines or among the others.
pub fn moved_folder(
  items: &[SidebarItem],
  id: FolderId,
  direction: Direction,
) -> Option<Vec<SidebarItem>> {
  let at = items
    .iter()
    .position(|item| matches!(item, SidebarItem::Folder(folder) if folder.id == id))?;
  let next = match direction {
    Direction::Up => at.checked_sub(1)?,
    Direction::Down => at + 1,
  };
  let same_section = |next: &SidebarItem| next.pinned() == items[at].pinned();
  items.get(next).filter(|next| same_section(next)).map(|_| {
    let mut items = items.to_vec();
    items.swap(at, next);
    items
  })
}

/// An empty open folder at the end of the top level.
pub fn with_new_folder(items: &[SidebarItem], id: FolderId, name: &str) -> Vec<SidebarItem> {
  let mut items = items.to_vec();
  items.push(new_folder(id, name, Vec::new(), false));
  items
}

/// Moves a row into a new open folder: in the row's place, or right after its old folder, and
/// pinned if that place is.
pub fn moved_to_new_folder(
  items: &[SidebarItem],
  row: &str,
  id: FolderId,
  name: &str,
) -> Option<Vec<SidebarItem>> {
  let spot = locate(items, row)?;
  let pinned = items[spot.top].pinned();
  let (mut items, entry) = taken(items, row)?;
  let at = spot.top + usize::from(spot.inner.is_some());
  items.insert(at, new_folder(id, name, vec![entry], pinned));
  Some(items)
}

/// Moves a row to the end of a folder and opens it. `None` if it is already in that folder.
pub fn moved_to_folder(items: &[SidebarItem], row: &str, id: FolderId) -> Option<Vec<SidebarItem>> {
  if folder_of(items, row) == Some(id) {
    return None;
  }
  let (mut items, entry) = taken(items, row)?;
  let folder = items.iter_mut().find_map(|item| match item {
    SidebarItem::Folder(folder) if folder.id == id => Some(folder),
    _ => None,
  })?;
  folder.rows.push(entry);
  folder.collapsed = false;
  Some(items)
}

/// Moves a row out of its folder to the top level, right below it, pinned if the folder is.
pub fn removed_from_folder(items: &[SidebarItem], row: &str) -> Option<Vec<SidebarItem>> {
  let spot = locate(items, row).filter(|spot| spot.inner.is_some())?;
  let pinned = items[spot.top].pinned();
  let (mut items, entry) = taken(items, row)?;
  items.insert(spot.top + 1, SidebarItem::Row { entry, pinned });
  Some(items)
}

/// Where a row sits: its top-level index, and its index in that folder if it is in one.
struct Spot {
  top: usize,
  inner: Option<usize>,
}

fn locate(items: &[SidebarItem], row: &str) -> Option<Spot> {
  let holds = |entry: &Entry| entry.terminals().contains(&row);
  items.iter().enumerate().find_map(|(top, item)| match item {
    SidebarItem::Row { entry, .. } => holds(entry).then_some(Spot { top, inner: None }),
    SidebarItem::Folder(folder) => folder.rows.iter().position(holds).map(|at| Spot {
      top,
      inner: Some(at),
    }),
  })
}

/// A copy of `items` without the row, and the row itself.
fn taken(items: &[SidebarItem], row: &str) -> Option<(Vec<SidebarItem>, Entry)> {
  let spot = locate(items, row)?;
  let mut items = items.to_vec();
  let entry = match spot.inner {
    Some(at) => folder_at(&mut items, spot.top).rows.remove(at),
    None => match items.remove(spot.top) {
      SidebarItem::Row { entry, .. } => entry,
      SidebarItem::Folder(_) => return None,
    },
  };
  Some((items, entry))
}

/// The folder at a top-level index that `locate` or a folder check already vouched for.
fn folder_at(items: &mut [SidebarItem], top: usize) -> &mut SidebarFolder {
  match &mut items[top] {
    SidebarItem::Folder(folder) => folder,
    SidebarItem::Row { .. } => unreachable!("the index names a folder"),
  }
}

fn new_folder(id: FolderId, name: &str, rows: Vec<Entry>, pinned: bool) -> SidebarItem {
  SidebarItem::Folder(SidebarFolder {
    id,
    name: name.to_string(),
    collapsed: false,
    pinned,
    rows,
  })
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::layout::testing::{core, folder, id, layout_with, top};
  use crate::layout::{Axis, Node};

  fn sidebar_items(
    layout: &Layout,
    terminals: &Terminals,
    subagents: Subagents,
  ) -> Vec<SidebarItem> {
    super::sidebar_items(layout, terminals, subagents, |_| true)
  }

  fn loose(address: &str) -> Entry {
    Entry::Loose(address.into())
  }

  pub(super) fn row(address: &str) -> SidebarItem {
    SidebarItem::Row {
      entry: loose(address),
      pinned: false,
    }
  }

  pub(super) fn in_folder(number: u32, collapsed: bool, rows: &[&str]) -> SidebarItem {
    SidebarItem::Folder(SidebarFolder {
      id: id(number),
      name: format!("f{number}"),
      collapsed,
      pinned: false,
      rows: rows.iter().map(|address| loose(address)).collect(),
    })
  }

  #[test]
  fn folders_keep_their_place_and_unlisted_rows_go_last() {
    let core = core(&["t1", "t2", "t3", "t4", "t5"]);
    let layout = layout_with(
      &[],
      vec![top("t4"), folder(1, false, &["t3", "t1"]), top("t2")],
    );
    assert_eq!(
      sidebar_items(&layout, &core, Subagents::InGraph),
      vec![
        row("t4"),
        in_folder(1, false, &["t3", "t1"]),
        row("t2"),
        row("t5")
      ]
    );
  }

  #[test]
  fn a_tab_sits_in_the_folder_of_its_best_ranked_terminal() {
    let core = core(&["t1", "t2", "t3"]);
    let mut layout = layout_with(
      &["t3"],
      vec![folder(1, false, &["t2"]), top("t3"), top("t1")],
    );
    layout.tabs[0].root = Node::split(Axis::Horizontal, Node::leaf("t3"), Node::leaf("t2"));
    let tab = Entry::Tab {
      index: 0,
      terminals: vec!["t3".into(), "t2".into()],
    };
    let f1 = SidebarFolder {
      id: id(1),
      name: "f1".into(),
      collapsed: false,
      pinned: false,
      rows: vec![tab],
    };
    assert_eq!(
      sidebar_items(&layout, &core, Subagents::InGraph),
      vec![SidebarItem::Folder(f1), row("t1")]
    );
  }

  #[test]
  fn collapsed_and_empty_folders_still_show_with_their_rows() {
    let core = core(&["t1"]);
    let layout = layout_with(&[], vec![folder(1, true, &["t1"]), folder(2, false, &[])]);
    assert_eq!(
      sidebar_items(&layout, &core, Subagents::InGraph),
      vec![in_folder(1, true, &["t1"]), in_folder(2, false, &[])]
    );
  }

  #[test]
  fn an_address_listed_twice_keeps_its_first_place() {
    let core = core(&["t1", "t2"]);
    let layout = layout_with(&[], vec![top("t1"), folder(1, false, &["t1", "t2"])]);
    assert_eq!(
      sidebar_items(&layout, &core, Subagents::InGraph),
      vec![row("t1"), in_folder(1, false, &["t2"])]
    );
  }

  #[test]
  fn a_folder_of_gone_terminals_shows_empty() {
    let core = core(&["t1"]);
    let layout = layout_with(&[], vec![folder(1, false, &["t9"]), top("t1")]);
    assert_eq!(
      sidebar_items(&layout, &core, Subagents::InGraph),
      vec![in_folder(1, false, &[]), row("t1")]
    );
  }

  #[test]
  fn arranging_the_sidebar_as_shown_keeps_its_order() {
    let core = core(&["t1", "t2", "t3"]);
    let mut layout = layout_with(&[], vec![top("t2"), folder(1, true, &["t3"]), top("t1")]);
    let before = layout.slots();
    super::edit_sidebar(
      &mut layout,
      &core,
      Subagents::InGraph,
      |_| true,
      |items| Some(items.to_vec()),
    );
    assert_eq!(layout.slots(), before);
  }

  #[test]
  fn arranging_lists_unlisted_rows_and_drops_gone_terminals() {
    let core = core(&["t1", "t2"]);
    let mut layout = layout_with(&[], vec![folder(1, false, &["t9", "t2"])]);
    super::edit_sidebar(
      &mut layout,
      &core,
      Subagents::InGraph,
      |_| true,
      |items| Some(items.to_vec()),
    );
    assert_eq!(layout.slots(), vec![folder(1, false, &["t2"]), top("t1")]);
  }

  #[test]
  fn rows_are_found_inside_folders_too() {
    let items = vec![row("t1"), in_folder(1, false, &["t2"])];
    assert_eq!(find_row(&items, "t2"), Some(&loose("t2")));
    assert_eq!(find_row(&items, "t9"), None);
    assert_eq!(folder_of(&items, "t2"), Some(id(1)));
    assert_eq!(folder_of(&items, "t1"), None);
  }

  #[test]
  fn moving_up_follows_the_folder_rules() {
    let up = |items: Vec<SidebarItem>, moving: &str| moved_row(&items, moving, Direction::Up);
    // In a folder, not first: swaps with the row above.
    assert_eq!(
      up(vec![in_folder(1, false, &["t1", "t2"])], "t2"),
      Some(vec![in_folder(1, false, &["t2", "t1"])])
    );
    // In a folder, first: leaves it and sits right above it.
    assert_eq!(
      up(vec![row("t0"), in_folder(1, false, &["t1", "t2"])], "t1"),
      Some(vec![row("t0"), row("t1"), in_folder(1, false, &["t2"])])
    );
    // Below an open folder, empty or not: goes in last.
    assert_eq!(
      up(vec![in_folder(1, false, &["t1"]), row("t2")], "t2"),
      Some(vec![in_folder(1, false, &["t1", "t2"])])
    );
    assert_eq!(
      up(vec![in_folder(1, false, &[]), row("t2")], "t2"),
      Some(vec![in_folder(1, false, &["t2"])])
    );
    // Below a collapsed folder: jumps above it and stays at the top level.
    assert_eq!(
      up(vec![in_folder(1, true, &["t1"]), row("t2")], "t2"),
      Some(vec![row("t2"), in_folder(1, true, &["t1"])])
    );
    // Below a row: swaps, as today. First at the top level: can't move.
    assert_eq!(
      up(vec![row("t1"), row("t2")], "t2"),
      Some(vec![row("t2"), row("t1")])
    );
    assert_eq!(up(vec![row("t1"), row("t2")], "t1"), None);
  }

  #[test]
  fn moving_down_mirrors_moving_up() {
    let down = |items: Vec<SidebarItem>, moving: &str| moved_row(&items, moving, Direction::Down);
    assert_eq!(
      down(vec![in_folder(1, false, &["t1", "t2"])], "t1"),
      Some(vec![in_folder(1, false, &["t2", "t1"])])
    );
    assert_eq!(
      down(vec![in_folder(1, false, &["t1", "t2"]), row("t3")], "t2"),
      Some(vec![in_folder(1, false, &["t1"]), row("t2"), row("t3")])
    );
    assert_eq!(
      down(vec![row("t1"), in_folder(1, false, &["t2"])], "t1"),
      Some(vec![in_folder(1, false, &["t1", "t2"])])
    );
    assert_eq!(
      down(vec![row("t1"), in_folder(1, false, &[])], "t1"),
      Some(vec![in_folder(1, false, &["t1"])])
    );
    assert_eq!(
      down(vec![row("t1"), in_folder(1, true, &["t2"])], "t1"),
      Some(vec![in_folder(1, true, &["t2"]), row("t1")])
    );
    assert_eq!(
      down(vec![row("t1"), row("t2")], "t1"),
      Some(vec![row("t2"), row("t1")])
    );
    assert_eq!(down(vec![row("t1"), row("t2")], "t2"), None);
  }

  #[test]
  fn moving_within_a_collapsed_folder_opens_it() {
    assert_eq!(
      moved_row(&[in_folder(1, true, &["t1", "t2"])], "t2", Direction::Up),
      Some(vec![in_folder(1, false, &["t2", "t1"])])
    );
  }

  #[test]
  fn a_folder_swaps_with_the_line_next_to_it() {
    let items = vec![
      row("t1"),
      in_folder(1, false, &["t2"]),
      in_folder(2, true, &[]),
    ];
    assert_eq!(
      moved_folder(&items, id(1), Direction::Up),
      Some(vec![
        in_folder(1, false, &["t2"]),
        row("t1"),
        in_folder(2, true, &[])
      ])
    );
    assert_eq!(
      moved_folder(&items, id(1), Direction::Down),
      Some(vec![
        row("t1"),
        in_folder(2, true, &[]),
        in_folder(1, false, &["t2"])
      ])
    );
    assert_eq!(moved_folder(&items, id(2), Direction::Down), None);
    assert_eq!(moved_folder(&items[1..], id(1), Direction::Up), None);
  }

  #[test]
  fn a_new_folder_takes_the_rows_place_or_follows_its_old_folder() {
    assert_eq!(
      moved_to_new_folder(&[row("t1"), row("t2")], "t2", id(3), "f3"),
      Some(vec![row("t1"), in_folder(3, false, &["t2"])])
    );
    assert_eq!(
      moved_to_new_folder(
        &[in_folder(1, false, &["t1", "t2"]), row("t3")],
        "t1",
        id(2),
        "f2"
      ),
      Some(vec![
        in_folder(1, false, &["t2"]),
        in_folder(2, false, &["t1"]),
        row("t3")
      ])
    );
  }

  #[test]
  fn moving_to_a_folder_puts_the_row_last_and_opens_it() {
    let items = vec![row("t1"), in_folder(1, true, &["t2"])];
    assert_eq!(
      moved_to_folder(&items, "t1", id(1)),
      Some(vec![in_folder(1, false, &["t2", "t1"])])
    );
    assert_eq!(moved_to_folder(&items, "t2", id(1)), None);
  }

  #[test]
  fn removing_from_a_folder_puts_the_row_right_below_it() {
    let items = vec![in_folder(1, false, &["t1", "t2"]), row("t3")];
    assert_eq!(
      removed_from_folder(&items, "t1"),
      Some(vec![in_folder(1, false, &["t2"]), row("t1"), row("t3")])
    );
    assert_eq!(removed_from_folder(&items, "t3"), None);
  }

  #[test]
  fn a_new_empty_folder_goes_last_and_open() {
    assert_eq!(
      with_new_folder(&[in_folder(1, true, &[]), row("t1")], id(2), "f2"),
      vec![in_folder(1, true, &[]), row("t1"), in_folder(2, false, &[])]
    );
  }

  #[test]
  fn a_tab_moves_by_any_of_its_terminals() {
    let tab = SidebarItem::Row {
      entry: Entry::Tab {
        index: 0,
        terminals: vec!["t1".into(), "t2".into()],
      },
      pinned: false,
    };
    assert_eq!(
      moved_row(&[tab.clone(), row("t3")], "t2", Direction::Down),
      Some(vec![row("t3"), tab])
    );
  }

  #[test]
  fn moving_into_a_missing_folder_does_nothing() {
    assert_eq!(moved_to_folder(&[row("t1")], "t1", id(9)), None);
  }

  #[test]
  fn leaving_a_collapsed_folder_keeps_it_collapsed() {
    assert_eq!(
      moved_row(&[in_folder(1, true, &["t1", "t2"])], "t2", Direction::Down),
      Some(vec![in_folder(1, true, &["t1"]), row("t2")])
    );
  }
}

#[cfg(test)]
mod subagent_tests {
  use super::*;
  use crate::layout::Axis;
  use crate::layout::testing::{core, folder, id, layout_with, top};
  use crate::{has_blocked_subagent, has_subagents};
  use hc_proto::types::{Status, StatusState};

  /// `t2` started by `t1`, `t3` by `t2`, and `t4` on its own.
  fn team() -> Terminals {
    let mut terminals = core(&["t1", "t2", "t3", "t4"]);
    terminals.terminals[1].parent = Some("t1".into());
    terminals.terminals[2].parent = Some("t2".into());
    terminals
  }

  fn rows(layout: &Layout, terminals: &Terminals, subagents: Subagents) -> Vec<String> {
    super::sidebar_items(layout, terminals, subagents, |_| true)
      .iter()
      .filter_map(|item| match item {
        SidebarItem::Row { entry, .. } => Some(entry.terminals().join("+")),
        SidebarItem::Folder(_) => None,
      })
      .collect()
  }

  #[test]
  fn subagents_are_listed_only_when_asked() {
    let (layout, terminals) = (layout_with(&[], vec![top("t1")]), team());
    assert_eq!(rows(&layout, &terminals, Subagents::InGraph), ["t1", "t4"]);
    assert_eq!(rows(&layout, &terminals, Subagents::Listed).len(), 4);
  }

  #[test]
  fn numbers_go_to_the_rows_in_the_order_the_sidebar_shows() {
    let terminals = core(&["a", "b", "c", "d"]);
    // Tabs opened as a, b, c; d is in no tab. Moved since: c, then a in a closed folder, b, d.
    let order = vec![top("c"), folder(1, true, &["a"]), top("b"), top("d")];
    let layout = layout_with(&["a", "b", "c"], order);
    let items = sidebar_items(&layout, &terminals, Subagents::InGraph, |_| true);
    let tab = |index| Entry::Tab {
      index,
      terminals: vec![["a", "b", "c"][index].to_string()],
    };
    assert_eq!(numbered_row(&items, 0), Some(&tab(2)));
    assert_eq!(numbered_row(&items, 1), Some(&tab(0)));
    assert_eq!(numbered_row(&items, 2), Some(&tab(1)));
    assert_eq!(numbered_row(&items, 3), Some(&Entry::Loose("d".into())));
    assert_eq!(numbered_row(&items, 4), None);
  }

  #[test]
  fn numbers_skip_the_rows_only_the_graph_shows() {
    let terminals = team();
    let mut layout = layout_with(&["t2", "t1", "t4"], vec![top("t4"), top("t1")]);
    layout.split(Axis::Vertical, "t3");
    let first = |number, subagents| {
      let items = sidebar_items(&layout, &terminals, subagents, |_| true);
      numbered_row(&items, number).map(|entry| entry.terminals()[0].to_string())
    };
    assert_eq!(first(0, Subagents::InGraph).as_deref(), Some("t4"));
    assert_eq!(first(1, Subagents::InGraph).as_deref(), Some("t1"));
    assert_eq!(first(2, Subagents::InGraph), None);
    assert_eq!(first(2, Subagents::Listed).as_deref(), Some("t2"));
  }

  #[test]
  fn a_subagent_that_returns_to_a_shell_gets_its_row_back() {
    let mut terminals = team();
    terminals.terminals[2].status = Some(Status {
      state: StatusState::Working,
      app: "pi".into(),
      title: String::new(),
      msg: String::new(),
      progress: None,
    });
    let layout = layout_with(&[], Vec::new());
    let is_agent = |terminal: &hc_proto::types::Terminal| terminal.status.is_some();
    let items = sidebar_items(&layout, &terminals, Subagents::InGraph, is_agent);
    assert!(
      items
        .iter()
        .any(|item| matches!(item, SidebarItem::Row { entry, .. } if entry.terminals() == ["t2"]))
    );
    let mut layout = layout_with(&["t1", "t2"], Vec::new());
    assert_eq!(active_owner(&layout, &terminals, is_agent), None);
    layout.show("t1");
    let items = sidebar_items(&layout, &terminals, Subagents::InGraph, is_agent);
    assert!(find_row(&items, "t2").is_some());
  }

  #[test]
  fn a_subagent_whose_session_ended_gets_its_row_back() {
    let mut terminals = team();
    terminals.terminals[0].state = hc_proto::types::TerminalState::Finished;
    terminals.terminals[0].exit_code = Some(0);
    let layout = layout_with(&[], Vec::new());
    assert_eq!(rows(&layout, &terminals, Subagents::InGraph), ["t2", "t4"]);
  }

  #[test]
  fn terminals_that_started_each_other_stay_listed() {
    let mut terminals = team();
    terminals.terminals[0].parent = Some("t3".into());
    let layout = layout_with(&[], Vec::new());
    assert_eq!(rows(&layout, &terminals, Subagents::InGraph).len(), 4);
  }

  #[test]
  fn a_tab_with_a_subagent_beside_its_session_keeps_its_row() {
    let terminals = team();
    let mut layout = layout_with(&["t1"], Vec::new());
    layout.split(crate::layout::Axis::Horizontal, "t2");
    assert_eq!(
      rows(&layout, &terminals, Subagents::InGraph),
      ["t1+t2", "t4"]
    );
    assert_eq!(active_owner(&layout, &terminals, |_| true), None);
  }

  #[test]
  fn leaving_and_reopening_a_hidden_subagent_keeps_its_saved_split() {
    let terminals = team();
    let mut layout = layout_with(&["t3", "t1", "t4"], Vec::new());
    layout.show("t3");
    layout.split(Axis::Vertical, "t2");
    layout.set_ratio(&[], 0.7);
    assert_eq!(active_owner(&layout, &terminals, |_| true), Some("t1"));
    let split = layout.tabs[0].clone();
    layout.set_slots(vec![top("t3"), top("t1"), folder(1, false, &["t2"])]);
    layout.show("t4");
    assert_eq!(rows(&layout, &terminals, Subagents::InGraph), ["t1", "t4"]);
    assert!(edit_sidebar(
      &mut layout,
      &terminals,
      Subagents::InGraph,
      |_| true,
      |items| Some(with_new_folder(items, id(2), "f2")),
    ));
    assert_eq!(
      layout.slots(),
      vec![
        top("t3"),
        top("t1"),
        folder(1, false, &["t2"]),
        top("t4"),
        folder(2, false, &[])
      ]
    );
    let saved = serde_json::to_string(&layout).expect("the layout can be saved");
    let mut layout: Layout = serde_json::from_str(&saved).expect("the saved layout can be loaded");
    layout.show("t2");
    assert_eq!(layout.active_tab, 0);
    assert_eq!(layout.focused(), Some("t2"));
    assert_eq!(layout.active(), Some(&split));
  }

  #[test]
  fn moving_a_visible_row_skips_hidden_neighbors_and_keeps_their_placements() {
    let terminals = team();
    let mut layout = layout_with(
      &["t1"],
      vec![folder(1, false, &["t1", "t2", "t4", "gone"]), top("t3")],
    );
    assert!(edit_sidebar_row(
      &mut layout,
      &terminals,
      Subagents::InGraph,
      |_| true,
      "t1",
      |items| { moved_row(items, "t1", Direction::Down) }
    ));
    assert_eq!(
      layout.slots(),
      vec![folder(1, false, &["t4", "t2", "t1"]), top("t3")]
    );
  }

  #[test]
  fn dropping_a_visible_row_does_not_move_hidden_rows_with_it() {
    let terminals = team();
    let mut layout = layout_with(
      &[],
      vec![top("t1"), top("t2"), top("t4"), folder(1, false, &["t3"])],
    );
    assert!(edit_sidebar(
      &mut layout,
      &terminals,
      Subagents::InGraph,
      |_| true,
      |items| { dropped(items, &SidebarKey::Row("t4".into()), &DropSpot::Into(id(1))) }
    ));
    assert_eq!(
      layout.slots(),
      vec![top("t1"), top("t2"), folder(1, false, &["t3", "t4"])]
    );
  }

  #[test]
  fn editing_a_hidden_active_tab_moves_its_own_row_not_its_owners() {
    let terminals = team();
    let mut layout = layout_with(&["t2"], vec![top("t1"), top("t2"), top("t4")]);
    layout.split(Axis::Horizontal, "t3");
    let row = layout
      .focused()
      .expect("there is an active tab")
      .to_string();
    assert_eq!(active_owner(&layout, &terminals, |_| true), Some("t1"));
    assert!(edit_sidebar_row(
      &mut layout,
      &terminals,
      Subagents::InGraph,
      |_| true,
      &row,
      |items| { moved_to_new_folder(items, &row, id(1), "f1") }
    ));
    assert_eq!(
      layout.slots(),
      vec![top("t1"), folder(1, false, &["t2", "t3"]), top("t4")]
    );
  }

  #[test]
  fn editing_a_hidden_active_tab_keeps_other_hidden_split_placements() {
    let mut terminals = team();
    let mut extra = core(&["t5"]);
    extra.terminals[0].parent = Some("t1".into());
    terminals.terminals.extend(extra.terminals);
    let mut layout = layout_with(&["t2", "t5"], Vec::new());
    layout.show("t2");
    layout.split(Axis::Horizontal, "t3");
    layout.show("t5");
    layout.set_slots(vec![
      top("t1"),
      folder(1, false, &["t2"]),
      folder(2, false, &["t3"]),
      top("t5"),
      top("t4"),
    ]);

    assert!(edit_sidebar_row(
      &mut layout,
      &terminals,
      Subagents::InGraph,
      |_| true,
      "t5",
      |items| moved_to_new_folder(items, "t5", id(3), "f3"),
    ));
    assert_eq!(
      layout.slots(),
      vec![
        top("t1"),
        folder(1, false, &["t2"]),
        folder(2, false, &["t3"]),
        folder(3, false, &["t5"]),
        top("t4"),
      ]
    );
  }

  #[test]
  fn a_session_speaks_for_its_blocked_subagents() {
    let mut terminals = team();
    let entry = |address: &str| Entry::Loose(address.into());
    assert!(!has_blocked_subagent(&entry("t1"), &terminals));
    terminals.terminals[2].status = Some(Status {
      state: StatusState::Blocked,
      app: String::new(),
      title: String::new(),
      msg: String::new(),
      progress: None,
    });
    assert!(has_blocked_subagent(&entry("t1"), &terminals));
    assert!(!has_blocked_subagent(&entry("t4"), &terminals));
    assert!(has_subagents(&entry("t1"), &terminals));
    assert!(!has_subagents(&entry("t4"), &terminals));
  }
}

#[cfg(test)]
mod pin_tests {
  use super::*;
  use crate::layout::testing::{core, folder, id, layout_with, top};

  /// The top-level lines, a pinned one marked with `*`.
  fn lines(layout: &Layout) -> Vec<String> {
    let terminals = core(&["a", "b", "c", "d"]);
    sidebar_items(layout, &terminals, Subagents::Listed, |_| true)
      .iter()
      .map(|item| {
        let name = match item {
          SidebarItem::Row { entry, .. } => entry.terminals().join("+"),
          SidebarItem::Folder(folder) => folder.name.clone(),
        };
        match item.pinned() {
          true => format!("*{name}"),
          false => name,
        }
      })
      .collect()
  }

  fn line<'a>(items: &'a [SidebarItem], name: &str) -> &'a SidebarItem {
    items
      .iter()
      .find(|item| match item {
        SidebarItem::Row { entry, .. } => entry.terminals().contains(&name),
        SidebarItem::Folder(folder) => folder.name == name,
      })
      .expect("the line is shown")
  }

  fn pin(layout: &mut Layout, name: &str, pinned: bool) {
    let terminals = core(&["a", "b", "c", "d"]);
    let items = sidebar_items(layout, &terminals, Subagents::Listed, |_| true);
    layout.set_pinned(line(&items, name), pinned);
  }

  #[test]
  fn a_pinned_line_goes_last_among_the_pinned_and_back_first_among_the_rest() {
    let order = vec![top("a"), folder(1, false, &["b"]), top("c"), top("d")];
    let mut layout = layout_with(&[], order);
    pin(&mut layout, "c", true);
    pin(&mut layout, "f1", true);
    assert_eq!(lines(&layout), ["*c", "*f1", "a", "d"]);
    // A build that doesn't know pins reads the same order.
    assert_eq!(layout.order, ["c", "b", "a", "d"]);
    pin(&mut layout, "c", false);
    assert_eq!(lines(&layout), ["*f1", "c", "a", "d"]);
  }

  #[test]
  fn a_row_the_order_does_not_list_yet_can_be_pinned() {
    let mut layout = layout_with(&["a", "b"], Vec::new());
    pin(&mut layout, "b", true);
    assert_eq!(lines(&layout)[0], "*b");
  }

  #[test]
  fn pins_are_saved_only_when_there_are_some() {
    let mut layout = layout_with(&[], vec![top("a"), folder(1, false, &["b"])]);
    let saved = serde_json::to_value(&layout).expect("a layout saves");
    assert!(saved.get("pinned").is_none());
    assert!(saved["folders"][0].get("pinned").is_none());
    pin(&mut layout, "a", true);
    pin(&mut layout, "f1", true);
    let saved = serde_json::to_string(&layout).expect("a layout saves");
    let read: Layout = serde_json::from_str(&saved).expect("it reads back");
    assert_eq!(lines(&read), ["*a", "*f1", "c", "d"]);
  }

  #[test]
  fn a_line_dropped_next_to_another_takes_its_section() {
    let mut layout = layout_with(&[], vec![top("a"), top("b"), top("c")]);
    pin(&mut layout, "a", true);
    let terminals = core(&["a", "b", "c", "d"]);
    let items = sidebar_items(&layout, &terminals, Subagents::Listed, |_| true);
    let row = |address: &str| SidebarKey::Row(address.into());
    let pinned = dropped(&items, &row("c"), &DropSpot::After(row("a"))).expect("it moves");
    layout.arrange(&pinned, &HashSet::new());
    assert_eq!(lines(&layout), ["*a", "*c", "b", "d"]);

    let items = sidebar_items(&layout, &terminals, Subagents::Listed, |_| true);
    let unpinned = dropped(&items, &row("c"), &DropSpot::Before(row("b"))).expect("it moves");
    layout.arrange(&unpinned, &HashSet::new());
    assert_eq!(lines(&layout), ["*a", "c", "b", "d"]);
  }

  #[test]
  fn moving_up_and_down_stays_in_its_section() {
    let mut layout = layout_with(&[], vec![top("a"), top("b"), folder(1, false, &[])]);
    pin(&mut layout, "a", true);
    pin(&mut layout, "f1", true);
    let terminals = core(&["a", "b", "c", "d"]);
    let items = sidebar_items(&layout, &terminals, Subagents::Listed, |_| true);
    assert!(moved_folder(&items, id(1), Direction::Down).is_none());
    assert!(moved_row(&items, "b", Direction::Up).is_none());
    assert!(moved_folder(&items, id(1), Direction::Up).is_some());
  }

  #[test]
  fn a_row_put_in_a_folder_loses_its_pin_and_a_deleted_folders_rows_go_to_the_rest() {
    let mut layout = layout_with(&[], vec![top("a"), folder(1, false, &["b"]), top("c")]);
    pin(&mut layout, "a", true);
    pin(&mut layout, "f1", true);
    let terminals = core(&["a", "b", "c", "d"]);
    let items = sidebar_items(&layout, &terminals, Subagents::Listed, |_| true);
    let moved = moved_to_folder(&items, "a", id(1)).expect("it moves");
    layout.arrange(&moved, &HashSet::new());
    assert_eq!(lines(&layout), ["*f1", "c", "d"]);
    assert!(layout.pinned.is_empty());
    layout.delete_folder(id(1));
    assert_eq!(lines(&layout), ["b", "a", "c", "d"]);
  }
}
