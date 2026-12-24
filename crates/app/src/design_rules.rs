//! Keeps the screens on the design system: fails when a file of this crate styles something with a
//! value of its own instead of a component or a token from `ui`.

use std::path::Path;

/// What the screens may not write, and what to use instead.
const FORBIDDEN: &[(&str, &str)] = &[
  (".rounded_sm()", "a component, or RADIUS_* from ui::tokens"),
  (".rounded_md()", "a component, or RADIUS_* from ui::tokens"),
  (".rounded_lg()", "a component, or RADIUS_* from ui::tokens"),
  (".rounded_xl()", "a component, or RADIUS_* from ui::tokens"),
  (".shadow", "a component: only ui draws shadows"),
  (".text_xs()", "ui::text, or TEXT_* from ui::tokens"),
  (".text_sm()", "ui::text, or TEXT_* from ui::tokens"),
  (".text_base()", "ui::text, or TEXT_* from ui::tokens"),
  (".text_lg()", "ui::text, or TEXT_* from ui::tokens"),
  (".text_xl()", "ui::text, or TEXT_* from ui::tokens"),
  ("gpui::white()", "a color role of ui::colors::Colors"),
  ("gpui::black()", "a color role of ui::colors::Colors"),
  ("(rgb(", "a color role of ui::colors::Colors"),
  (".hover(", "a component: ui draws every hover"),
  (".active(|", "a component: ui draws every pressed state"),
  ("gpui::img(", "ui::file_icons::file_icon or ui::icons"),
  ("gpui::svg(", "ui::icons::icon"),
];

/// Calls that take a token, never a number.
const TOKEN_ONLY: &[&str] = &["text_size(px(", "rounded(px(", "gap(px("];

/// What is wrong with a line of a screen, if anything.
fn broken_rule(line: &str) -> Option<String> {
  let forbidden = FORBIDDEN
    .iter()
    .find(|(text, _)| line.contains(text))
    .map(|(text, instead)| format!("`{text}`: use {instead}"));
  forbidden.or_else(|| {
    TOKEN_ONLY
      .iter()
      .find(|call| {
        line
          .split(*call)
          .skip(1)
          .any(|argument| argument.starts_with(|first: char| first.is_ascii_digit()))
      })
      .map(|call| format!("`{call}` with a number: use a token from ui::tokens"))
  })
}

fn check(folder: &Path, broken: &mut Vec<String>) {
  for entry in std::fs::read_dir(folder).expect("the sources are readable") {
    let path = entry.expect("the sources are readable").path();
    if path.is_dir() {
      check(&path, broken);
    } else if !path.ends_with("design_rules.rs") {
      let text = std::fs::read_to_string(&path).expect("a source is text");
      broken.extend(text.lines().enumerate().filter_map(|(index, line)| {
        let rule = broken_rule(line)?;
        Some(format!("{}:{}: {rule}", path.display(), index + 1))
      }));
    }
  }
}

#[test]
fn screens_are_built_from_the_design_system() {
  let mut broken = Vec::new();
  check(
    &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
    &mut broken,
  );
  assert!(broken.is_empty(), "\n{}", broken.join("\n"));
}

#[test]
fn a_loose_value_is_caught_and_a_token_is_not() {
  assert!(broken_rule("  .rounded_md()").is_some());
  assert!(broken_rule("  .text_size(px(13.0))").is_some());
  assert!(broken_rule("  .text_size(px(TEXT_SM))").is_none());
  assert!(broken_rule("  .hover(|row| row.bg(colors.surface_hover))").is_some());
  assert!(broken_rule("  .group_hover(\"row\", |button| button.opacity(1.0))").is_none());
  assert!(broken_rule("  .text_color(rgb(editor.color))").is_some());
}
