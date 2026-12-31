//! What changed in one file, as git sees it, laid out side by side: the file before on the left
//! and after on the right.

use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;

use super::{Change, Status, command};

/// The most that is read of a diff or of a new file: far more than anyone reads in one go.
const MAX_BYTES: u64 = 1024 * 1024;
/// So much context that git gives the whole file, and a folded run can be unfolded.
const WHOLE_FILE: &str = "--unified=100000000";
/// What is asked for when the whole file is too large: the changes and the lines around them.
const AROUND_CHANGES: &str = "--unified=3";
/// The unchanged lines kept in sight on each side of a change, as many as `AROUND_CHANGES` gives.
const CONTEXT: usize = 3;
/// What a tab is drawn as.
const TAB: &str = "    ";
/// How much of a new file is looked at to tell whether it is text, as git does.
const BINARY_PROBE: usize = 8000;

/// One line of one side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
  /// Counted from 1.
  pub(crate) number: usize,
  pub(crate) text: Arc<str>,
  /// The bytes of `text` that differ from the line across from it, when the rest is the same.
  pub(crate) changed: Option<Range<usize>>,
}

/// A row of the two sides. An unchanged line is on both; a changed row has the line taken out on
/// the left, the line put in on the right, or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
  pub(crate) before: Option<Line>,
  pub(crate) after: Option<Line>,
  pub(crate) changed: bool,
}

/// What `read` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Diff {
  Rows {
    rows: Vec<Row>,
    /// The longest line of each side, in columns: how far that side scrolls.
    widest: [usize; 2],
    /// How many lines the file had before, when git gave only the lines around each change.
    total: Option<usize>,
  },
  Binary,
  TooLarge,
  /// The file changed with no line changing: a new empty file, or only its mode.
  NoLines,
  /// git sees no change in the file anymore: it was committed, or undone.
  Gone,
  /// Both sides of a merge changed it.
  Conflict,
  /// git could not run or failed, or the file could not be read.
  Failed,
}

/// What the list of a diff shows, in order: rows, and runs of unchanged ones folded away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Item {
  Row(usize),
  /// `len` rows from `start`, hidden until the person opens them.
  Fold {
    start: usize,
    len: usize,
  },
  /// Unchanged lines git left out because the whole file was too large to read.
  Skipped(usize),
}

/// Reads the change: blocking work, for the background executor. `root` is the repository's top
/// folder, which the change's paths are relative to.
pub(crate) fn read(root: &Path, change: &Change) -> Diff {
  // It may have moved since it was listed: staged, committed or resolved.
  let paths: Vec<&str> = change
    .from
    .iter()
    .chain([&change.path])
    .map(String::as_str)
    .collect();
  let Ok(now) = super::changes_in(root, &paths) else {
    return Diff::Failed;
  };
  let same = |now: &&Change| now.path == change.path && now.staged == change.staged;
  let Some(change) = now.iter().find(same) else {
    return Diff::Gone;
  };
  match change.status {
    Status::Conflicted => Diff::Conflict,
    Status::Untracked => read_new(&root.join(&change.path)),
    _ => match run(root, change, WHOLE_FILE) {
      Diff::TooLarge => match run(root, change, AROUND_CHANGES) {
        Diff::Rows { rows, widest, .. } => Diff::Rows {
          rows,
          widest,
          total: lines_before(root, change),
        },
        diff => diff,
      },
      diff => diff,
    },
  }
}

/// A staged change is the index against the last commit, any other the folder against the index.
/// `context` is git's option for how many unchanged lines come with each change.
fn run(root: &Path, change: &Change, context: &str) -> Diff {
  let mut git = command(root);
  git.args(["--literal-pathspecs", "diff", "--no-color", "--no-ext-diff"]);
  git.args(["--no-textconv", context]);
  if change.staged {
    git.args(["--cached", "--find-renames"]);
  }
  git.arg("--").args(change.from.as_deref()).arg(&change.path);
  let child = git
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .spawn();
  let Ok(mut child) = child else {
    return Diff::Failed;
  };
  let mut bytes = Vec::new();
  let read = child
    .stdout
    .take()
    .map(|output| output.take(MAX_BYTES + 1).read_to_end(&mut bytes).is_ok());
  if bytes.len() as u64 > MAX_BYTES {
    // The rest would only be thrown away.
    let _ = child.kill();
    let _ = child.wait();
    return Diff::TooLarge;
  }
  let succeeded = child.wait().is_ok_and(|status| status.success());
  if read != Some(true) || !succeeded {
    return Diff::Failed;
  }
  parse(&String::from_utf8_lossy(&bytes))
}

/// How many lines the file had before the change: in the last commit for a staged change, in the
/// index for any other. git keeps them as it compares them, whatever encoding the folder uses.
fn lines_before(root: &Path, change: &Change) -> Option<usize> {
  let object = match change.staged {
    true => format!("HEAD:{}", change.from.as_ref().unwrap_or(&change.path)),
    false => format!(":{}", change.path),
  };
  let mut git = command(root);
  git.args(["cat-file", "blob"]).arg(object);
  let mut child = git
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .spawn()
    .ok()?;
  let count = child.stdout.take().and_then(count_lines);
  let succeeded = child.wait().is_ok_and(|status| status.success());
  count.filter(|_| succeeded)
}

/// Counts lines without keeping them: the last one may have no line break.
fn count_lines(mut reader: impl Read) -> Option<usize> {
  let mut buffer = [0; 64 * 1024];
  let (mut breaks, mut last) = (0, b'\n');
  loop {
    let read = reader.read(&mut buffer).ok()?;
    let Some(&end) = buffer[..read].last() else {
      break;
    };
    breaks += buffer[..read].iter().filter(|&&byte| byte == b'\n').count();
    last = end;
  }
  Some(breaks + usize::from(last != b'\n'))
}

/// A file git does not track yet: all of it is new.
fn read_new(path: &Path) -> Diff {
  let Ok(metadata) = path.symlink_metadata() else {
    return Diff::Failed;
  };
  // git keeps a link as the path it points to, not as what is there.
  if metadata.is_symlink() {
    let Ok(target) = std::fs::read_link(path) else {
      return Diff::Failed;
    };
    return with_widest(vec![added(1, &target.to_string_lossy())]);
  }
  // Anything else, such as a pipe, could keep the read waiting forever.
  if !metadata.is_file() {
    return Diff::Failed;
  }
  let mut bytes = Vec::new();
  let result = File::open(path).and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes));
  if result.is_err() {
    return Diff::Failed;
  }
  if bytes.len() as u64 > MAX_BYTES {
    return Diff::TooLarge;
  }
  if bytes[..bytes.len().min(BINARY_PROBE)].contains(&0) {
    return Diff::Binary;
  }
  let text = String::from_utf8_lossy(&bytes);
  let rows = text
    .lines()
    .enumerate()
    .map(|(index, text)| added(index + 1, text));
  with_widest(rows.collect())
}

fn added(number: usize, text: &str) -> Row {
  Row {
    before: None,
    after: Some(Line {
      number,
      text: expand(text),
      changed: None,
    }),
    changed: true,
  }
}

/// `git diff` of one file. All before the first hunk is its header.
fn parse(output: &str) -> Diff {
  if output.is_empty() {
    return Diff::Gone;
  }
  let mut rows = Vec::new();
  let (mut removed, mut added) = (Vec::new(), Vec::new());
  // The number of the next line on each side, once in a hunk.
  let mut next: Option<(usize, usize)> = None;
  for line in output.lines() {
    // A path can have two sections, such as a file that became a link: what follows is a header
    // again, up to the next hunk.
    if line.starts_with("diff --git ") {
      pair(&mut rows, &mut removed, &mut added);
      next = None;
      continue;
    }
    if let Some(header) = line.strip_prefix("@@ ") {
      pair(&mut rows, &mut removed, &mut added);
      let Some(start) = hunk_start(header) else {
        return Diff::Failed;
      };
      next = Some(start);
      continue;
    }
    let Some((before, after)) = &mut next else {
      if line.starts_with("Binary files ") || line == "GIT binary patch" {
        return Diff::Binary;
      }
      continue;
    };
    let mut chars = line.chars();
    let mark = chars.next();
    let text = chars.as_str();
    let numbered = |number: &mut usize, text: Arc<str>| {
      *number += 1;
      Line {
        number: *number - 1,
        text,
        changed: None,
      }
    };
    match mark {
      Some('-') => removed.push(numbered(before, expand(text))),
      Some('+') => added.push(numbered(after, expand(text))),
      // Says that the line above has no line break at its end.
      Some('\\') => {}
      // An empty line is an unchanged blank one when `diff.suppressBlankEmpty` is set.
      Some(' ') | None => {
        pair(&mut rows, &mut removed, &mut added);
        let text = expand(text);
        rows.push(Row {
          before: Some(numbered(before, Arc::clone(&text))),
          after: Some(numbered(after, text)),
          changed: false,
        });
      }
      Some(_) => {}
    }
  }
  pair(&mut rows, &mut removed, &mut added);
  with_widest(rows)
}

/// The first line of each side in a hunk's header: `-12,7 +12,9 @@`.
fn hunk_start(header: &str) -> Option<(usize, usize)> {
  let mut sides = header.split(' ');
  let mut start = |mark: char| -> Option<usize> {
    let side = sides.next()?.strip_prefix(mark)?;
    let first = side.split(',').next()?.parse::<usize>().ok()?;
    // A side with no lines names the line before where they would be, which can be 0.
    Some(first.max(1))
  };
  Some((start('-')?, start('+')?))
}

/// Puts lines taken out next to the lines put in for them, and marks what changed in each pair.
fn pair(rows: &mut Vec<Row>, removed: &mut Vec<Line>, added: &mut Vec<Line>) {
  let count = removed.len().max(added.len());
  let (mut removed, mut added) = (removed.drain(..), added.drain(..));
  for _ in 0..count {
    let (mut before, mut after) = (removed.next(), added.next());
    if let (Some(before), Some(after)) = (&mut before, &mut after)
      && let Some((left, right)) = changed_parts(&before.text, &after.text)
    {
      before.changed = Some(left);
      after.changed = Some(right);
    }
    rows.push(Row {
      before,
      after,
      changed: true,
    });
  }
}

/// The part of each line between what they start and end with in common. `None` when they have
/// nothing in common, as then all of the line is the change.
fn changed_parts(before: &str, after: &str) -> Option<(Range<usize>, Range<usize>)> {
  let prefix: usize = before
    .chars()
    .zip(after.chars())
    .take_while(|(a, b)| a == b)
    .map(|(a, _)| a.len_utf8())
    .sum();
  let (before_rest, after_rest) = (&before[prefix..], &after[prefix..]);
  let suffix: usize = before_rest
    .chars()
    .rev()
    .zip(after_rest.chars().rev())
    .take_while(|(a, b)| a == b)
    .map(|(a, _)| a.len_utf8())
    .sum();
  if prefix + suffix == 0 {
    return None;
  }
  Some((prefix..before.len() - suffix, prefix..after.len() - suffix))
}

fn expand(text: &str) -> Arc<str> {
  if text.contains('\t') {
    text.replace('\t', TAB).into()
  } else {
    text.into()
  }
}

fn with_widest(rows: Vec<Row>) -> Diff {
  if rows.is_empty() {
    return Diff::NoLines;
  }
  let widest = |side: fn(&Row) -> Option<&Line>| {
    let lengths = rows.iter().filter_map(side).map(|line| columns(&line.text));
    lengths.max().unwrap_or(0)
  };
  let widest = [
    widest(|row| row.before.as_ref()),
    widest(|row| row.after.as_ref()),
  ];
  Diff::Rows {
    rows,
    widest,
    total: None,
  }
}

/// How many columns `text` takes in a monospace font, where most East Asian characters take two.
fn columns(text: &str) -> usize {
  let wide = |c: char| {
    matches!(
      c,
      '\u{1100}'..='\u{115f}'
        | '\u{2e80}'..='\u{a4cf}'
        | '\u{ac00}'..='\u{d7a3}'
        | '\u{f900}'..='\u{faff}'
        | '\u{fe30}'..='\u{fe4f}'
        | '\u{ff00}'..='\u{ff60}'
        | '\u{ffe0}'..='\u{ffe6}'
        | '\u{1f300}'..='\u{1f64f}'
        | '\u{1f900}'..='\u{1f9ff}'
        | '\u{20000}'..='\u{3fffd}'
    )
  };
  text.chars().map(|c| if wide(c) { 2 } else { 1 }).sum()
}

/// What tells the fold that starts at `row` from the others, even after lines changed below it:
/// the number its first line had before.
pub(crate) fn fold_key(row: &Row) -> Option<usize> {
  row.before.as_ref().map(|line| line.number)
}

/// The rows to show: each change with a few unchanged lines around it, and the rest of each
/// unchanged run folded, unless the fold's key is in `unfolded`. Where git left lines out, it
/// says how many, up to `total`, the lines the file had before.
pub(crate) fn fold(rows: &[Row], total: Option<usize>, unfolded: &HashSet<usize>) -> Vec<Item> {
  let mut items = Vec::with_capacity(rows.len());
  let mut index = 0;
  while index < rows.len() {
    if rows[index].changed {
      items.push(Item::Row(index));
      index += 1;
      continue;
    }
    let end = rows[index..]
      .iter()
      .position(|row| row.changed)
      .map_or(rows.len(), |run| index + run);
    let above = if index == 0 { 0 } else { CONTEXT };
    let below = if end == rows.len() { 0 } else { CONTEXT };
    let start = index + above;
    let len = (end - index).saturating_sub(above + below);
    let opened = rows
      .get(start)
      .and_then(fold_key)
      .is_some_and(|key| unfolded.contains(&key));
    // A fold of one line would take as much room as the line.
    if len < 2 || opened {
      items.extend((index..end).map(Item::Row));
    } else {
      items.extend((index..start).map(Item::Row));
      items.push(Item::Fold { start, len });
      items.extend((start + len..end).map(Item::Row));
    }
    index = end;
  }
  with_skipped(rows, total, items)
}

/// Puts a mark where the numbers before jump, as git gave only the lines around each change.
fn with_skipped(rows: &[Row], total: Option<usize>, items: Vec<Item>) -> Vec<Item> {
  let before = |row: usize| rows.get(row).and_then(fold_key);
  let mut marked = Vec::with_capacity(items.len());
  let mut next = 1;
  for item in items {
    let (first, last) = match item {
      Item::Row(row) => (row, row),
      Item::Fold { start, len } => (start, start + len - 1),
      Item::Skipped(_) => continue,
    };
    if let Some(number) = before(first)
      && number > next
    {
      marked.push(Item::Skipped(number - next));
    }
    marked.push(item);
    next = before(last).map_or(next, |number| number + 1);
  }
  if let Some(total) = total
    && total >= next
  {
    marked.push(Item::Skipped(total + 1 - next));
  }
  marked
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Each row as its two sides' numbers and texts, with the changed part in brackets.
  fn shown(diff: &Diff) -> Vec<(String, String)> {
    let Diff::Rows { rows, .. } = diff else {
      panic!("no rows in {diff:?}");
    };
    let side = |line: &Option<Line>| match line {
      None => String::new(),
      Some(line) => match &line.changed {
        None => format!("{} {}", line.number, line.text),
        Some(part) => format!(
          "{} {}[{}]{}",
          line.number,
          &line.text[..part.start],
          &line.text[part.clone()],
          &line.text[part.end..]
        ),
      },
    };
    rows
      .iter()
      .map(|row| (side(&row.before), side(&row.after)))
      .collect()
  }

  fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows
      .iter()
      .map(|(a, b)| (a.to_string(), b.to_string()))
      .collect()
  }

  #[test]
  fn a_changed_line_sits_across_from_the_line_it_replaced() {
    let output = "diff --git a/f b/f\nindex 1..2 100644\n--- a/f\n+++ b/f\n@@ -1,4 +1,4 @@\n \
                  keep\n-let x = 1;\n-gone\n+let x = 2;\n same\n\\ No newline at end of file\n";
    assert_eq!(
      shown(&parse(output)),
      pairs(&[
        ("1 keep", "1 keep"),
        ("2 let x = [1];", "2 let x = [2];"),
        ("3 gone", ""),
        ("4 same", "3 same"),
      ])
    );
  }

  #[test]
  fn a_second_section_of_the_same_path_starts_with_a_header() {
    let output = "diff --git a/f b/f\ndeleted file mode 100644\n--- a/f\n+++ /dev/null\n\
                  @@ -1 +0,0 @@\n-hi\ndiff --git a/f b/f\nnew file mode 120000\n\
                  --- /dev/null\n+++ b/f\n@@ -0,0 +1 @@\n+target\n\\ No newline at end of file\n";
    assert_eq!(
      shown(&parse(output)),
      pairs(&[("1 hi", ""), ("", "1 target")])
    );
  }

  #[test]
  fn lines_with_nothing_in_common_are_changed_as_a_whole() {
    let output = "@@ -1 +1 @@\n-abc\n+xyz\n";
    assert_eq!(shown(&parse(output)), pairs(&[("1 abc", "1 xyz")]));
  }

  #[test]
  fn the_changed_part_of_a_line_ends_on_a_character() {
    assert_eq!(changed_parts("añb", "aéb"), Some((1..3, 1..3)));
  }

  #[test]
  fn a_new_file_starts_at_line_one_and_blank_lines_stay() {
    let output = "new file mode 100644\n@@ -0,0 +1,2 @@\n+one\n+\n";
    assert_eq!(shown(&parse(output)), pairs(&[("", "1 one"), ("", "2 ")]));
    let blank = "@@ -1,2 +1,2 @@\n\n-a\n+b\n";
    assert_eq!(shown(&parse(blank)), pairs(&[("1 ", "1 "), ("2 a", "2 b")]));
  }

  #[test]
  fn tabs_are_drawn_as_spaces() {
    let output = "@@ -1 +1 @@\n-\tx\n+\ty\n";
    assert_eq!(shown(&parse(output)), pairs(&[("1     [x]", "1     [y]")]));
  }

  #[test]
  fn what_git_says_besides_lines_is_told_apart() {
    assert_eq!(parse(""), Diff::Gone);
    assert_eq!(
      parse("diff --git a/i b/i\nBinary files a/i and b/i differ\n"),
      Diff::Binary
    );
    assert_eq!(parse("old mode 100644\nnew mode 100755\n"), Diff::NoLines);
  }

  #[test]
  fn each_side_knows_its_longest_line() {
    let Diff::Rows { widest, .. } = parse("@@ -1 +1,2 @@\n-ab\n+abcd\n+é\n") else {
      panic!("no rows");
    };
    assert_eq!(widest, [2, 4]);
  }

  #[test]
  fn east_asian_characters_take_two_columns() {
    assert_eq!(columns("ab漢字"), 6);
  }

  #[test]
  fn unchanged_runs_fold_to_a_few_lines_around_each_change() {
    let line = |number| Line {
      number,
      text: "".into(),
      changed: None,
    };
    // 10 unchanged, 1 changed, 10 unchanged, 1 changed, 4 unchanged: each line numbered as before.
    let rows: Vec<Row> = (0..26)
      .map(|index| Row {
        before: Some(line(index + 1)),
        after: None,
        changed: index == 10 || index == 21,
      })
      .collect();
    let items = fold(&rows, None, &HashSet::new());
    let folds: Vec<_> = items
      .iter()
      .filter(|item| matches!(item, Item::Fold { .. }))
      .collect();
    assert_eq!(
      folds,
      [
        &Item::Fold { start: 0, len: 7 },
        &Item::Fold { start: 14, len: 4 }
      ]
    );
    // The last run keeps 3 lines and would fold 1, so it shows whole.
    assert_eq!(items.last(), Some(&Item::Row(25)));
    // Folds are opened by the number of their first line, rows 0 and 14 here.
    let unfolded = fold(&rows, None, &HashSet::from([1, 15]));
    assert_eq!(unfolded.len(), rows.len());
  }

  #[test]
  fn lines_git_left_out_are_counted() {
    let output = "@@ -1,2 +1,2 @@\n a\n-b\n+c\n@@ -40,2 +40,2 @@\n d\n-e\n+f\n";
    let Diff::Rows { rows, .. } = parse(output) else {
      panic!("no rows");
    };
    let items = fold(&rows, Some(100), &HashSet::new());
    assert_eq!(
      items,
      [
        Item::Row(0),
        Item::Row(1),
        Item::Skipped(37),
        Item::Row(2),
        Item::Row(3),
        Item::Skipped(59)
      ]
    );
  }

  #[test]
  fn lines_are_counted_with_or_without_a_last_break() {
    assert_eq!(count_lines(&b"a\nb\n"[..]), Some(2));
    assert_eq!(count_lines(&b"a\nb"[..]), Some(2));
    assert_eq!(count_lines(&b""[..]), Some(0));
  }
}
