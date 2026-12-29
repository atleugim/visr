//! What each kind of Markdown is read as.

use super::*;

fn read(text: &str) -> Vec<Block> {
  parse(text, Path::new("/nowhere"))
}

fn plain(text: &str) -> RichText {
  RichText {
    text: text.to_string().into(),
    ..RichText::default()
  }
}

fn paragraph(text: &str) -> Block {
  Block::Paragraph(plain(text))
}

/// The blocks of a list as `parse` leaves it: one for each item.
fn list(items: Vec<ListItem>) -> Vec<Block> {
  List::new(items)
    .split()
    .into_iter()
    .map(Block::List)
    .collect()
}

fn on(align: Align, text: &str) -> RichText {
  RichText {
    align,
    ..plain(text)
  }
}

/// The text of the only paragraph in `text`, and what each marked part of it says.
fn marked(text: &str) -> (String, Vec<(String, TextMark)>) {
  let blocks = read(text);
  let [Block::Paragraph(rich)] = blocks.as_slice() else {
    panic!("one paragraph, not {blocks:?}");
  };
  let marks = rich
    .marks
    .iter()
    .map(|(range, mark)| (rich.text[range.clone()].to_string(), mark.clone()))
    .collect();
  (rich.text.to_string(), marks)
}

#[test]
fn headings_paragraphs_rules_and_code_are_told_apart() {
  assert_eq!(
    read("# Title\n\none\ntwo\n\n---\n\n```sh\n# comment\n\n\techo\n```\n\n### Third"),
    [
      Block::Heading {
        level: 1,
        text: plain("Title")
      },
      paragraph("one two"),
      Block::Rule,
      Block::Code("# comment\n\n    echo".into()),
      Block::Heading {
        level: 3,
        text: plain("Third")
      },
    ]
  );
}

#[test]
fn marks_add_up_and_never_overlap() {
  let (text, marks) = marked("a **b *c* `d`** ~~e~~ [f `g`](https://visr.dev)");
  assert_eq!(text, "a b c d e f g");
  let mark = |change: fn(&mut TextMark)| {
    let mut mark = TextMark::default();
    change(&mut mark);
    mark
  };
  let link = Some(SharedString::from("https://visr.dev"));
  assert_eq!(
    marks,
    [
      ("b ".to_string(), mark(|mark| mark.bold = true)),
      (
        "c".to_string(),
        mark(|mark| (mark.bold, mark.italic) = (true, true))
      ),
      (" ".to_string(), mark(|mark| mark.bold = true)),
      (
        "d".to_string(),
        mark(|mark| (mark.bold, mark.code) = (true, true))
      ),
      ("e".to_string(), mark(|mark| mark.struck = true)),
      (
        "f ".to_string(),
        TextMark {
          link: link.clone(),
          ..TextMark::default()
        }
      ),
      (
        "g".to_string(),
        TextMark {
          code: true,
          link,
          ..TextMark::default()
        }
      ),
    ]
  );
}

#[test]
fn lists_keep_their_numbers_boxes_and_what_is_inside_them() {
  let item = |marker, blocks| ListItem { marker, blocks };
  assert_eq!(
    read("3. three\n4. four\n   - inner\n\n     more\n"),
    list(vec![
      item(Marker::Number(3), vec![paragraph("three")]),
      item(
        Marker::Number(4),
        vec![
          paragraph("four"),
          Block::List(List::new(vec![item(
            Marker::Bullet,
            vec![paragraph("inner"), paragraph("more")]
          )])),
        ]
      ),
    ])
  );
  assert_eq!(
    read("- [x] done\n  - plain\n- [ ] to do\n"),
    list(vec![
      item(
        Marker::Task { done: true },
        vec![
          paragraph("done"),
          Block::List(List::new(vec![item(
            Marker::Bullet,
            vec![paragraph("plain")]
          )])),
        ]
      ),
      item(Marker::Task { done: false }, vec![paragraph("to do")]),
    ])
  );
}

#[test]
fn a_table_has_its_alignment_and_a_cell_for_every_column() {
  assert_eq!(
    read("| a | b | c |\n| --- | :-: | --: |\n| 1 | 2 |\n"),
    Table::new(
      &[Align::Left, Align::Center, Align::Right],
      vec![
        vec![
          on(Align::Left, "a"),
          on(Align::Center, "b"),
          on(Align::Right, "c")
        ],
        vec![
          on(Align::Left, "1"),
          on(Align::Center, "2"),
          on(Align::Right, "")
        ],
      ]
    )
    .split()
    .into_iter()
    .map(Block::Table)
    .collect::<Vec<_>>()
  );
}

#[test]
fn quotes_alerts_and_footnotes_hold_blocks() {
  assert_eq!(
    read("> one\n>\n> two"),
    [Block::Quote(vec![paragraph("one"), paragraph("two")])]
  );
  let alert = read("> [!NOTE]\n> text");
  let [Block::Quote(alert)] = alert.as_slice() else {
    panic!("one quote, not {alert:?}");
  };
  assert!(matches!(&alert[0], Block::Paragraph(title) if title.text == "Note"));
  assert_eq!(alert[1], paragraph("text"));
  assert_eq!(
    read("See[^a].\n\n[^a]: More."),
    [
      paragraph("See[a]."),
      Block::List(List::new(vec![ListItem {
        marker: Marker::Note("a".into()),
        blocks: vec![paragraph("More.")],
      }])),
    ]
  );
}

#[test]
fn a_bare_address_is_a_link_without_the_end_of_its_sentence() {
  let links = |text| {
    let (_, marks) = marked(text);
    marks
      .into_iter()
      .filter(|(_, mark)| mark.link.is_some())
      .map(|(text, _)| text)
      .collect::<Vec<_>>()
  };
  assert_eq!(
    links("Go to https://a.dev/x_y, or (http://b.dev/c_(d)). xhttps://no https://"),
    ["https://a.dev/x_y", "http://b.dev/c_(d)"]
  );
  assert!(links("`https://a.dev`").is_empty());
  let (_, marks) = marked("<me@a.dev>");
  assert_eq!(marks[0].1.link.as_deref(), Some("mailto:me@a.dev"));
}

#[test]
fn html_keeps_its_text_headings_and_links() {
  assert_eq!(
    read(
      "<h1 align=\"center\">Visr</h1>\n\n<div>\n  one &amp;\n  two\n</div>\n\n<!-- a > b -->\n\n\
       one<br>\ntwo"
    ),
    [
      Block::Heading {
        level: 1,
        text: on(Align::Center, "Visr")
      },
      paragraph("one & two"),
      paragraph("one\ntwo"),
    ]
  );
  for html in [
    "<p>\n <a href=\"a.md\">Go</a> ·\n <b>now</b>\n</p>",
    "<a href=\"a.md\">Go</a> · <b>now</b>",
  ] {
    let (text, marks) = marked(html);
    assert_eq!(text, "Go · now");
    assert_eq!(marks[0].1.link.as_deref(), Some("a.md"));
    assert!(marks[1].0 == "now" && marks[1].1.bold);
  }
}

#[test]
fn html_keeps_its_lists_and_what_is_already_laid_out() {
  let item = |marker, blocks| ListItem { marker, blocks };
  let inner = List::new(vec![item(Marker::Number(4), vec![paragraph("in")])]);
  assert_eq!(
    read("<ul>\n<li>one\n<li>two &rarr;<ol start=4><li>in</li></ol></li>\n</ul>"),
    list(vec![
      item(Marker::Bullet, vec![paragraph("one")]),
      item(Marker::Bullet, vec![paragraph("two →"), Block::List(inner)]),
    ])
  );
  assert_eq!(
    read("<pre>\n<b>a</b>\n  b &lt;\n\nc\n</pre>"),
    [Block::Code("a\n  b <\n\nc".into())]
  );
}

#[test]
fn html_says_which_side_the_text_goes_on_until_it_ends() {
  let sides = |text| {
    read(text)
      .iter()
      .map(|block| match block {
        Block::Paragraph(text) | Block::Heading { text, .. } => text.align,
        _ => panic!("only text, not {block:?}"),
      })
      .collect::<Vec<_>>()
  };
  use Align::{Center, Left, Right};
  assert_eq!(
    sides("<div align=\"center\">\n\n# In\n\n<p align='RIGHT'>a</p>\n\nin\n\n</div>\n\nout"),
    [Center, Right, Center, Left]
  );
  assert_eq!(
    sides("<center>\n<p>a\n</center>\n\n<p align=center>b\n\nout\n\n</div>\n\nout"),
    [Center, Center, Left, Left]
  );
}

#[test]
fn this_projects_readme_shows_its_images_and_badges() {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
  let text = std::fs::read_to_string(root.join("README.md")).expect("the readme is there");
  let blocks = parse(&text, &root);
  let centered: Vec<u32> = blocks
    .iter()
    .filter_map(|block| match block {
      Block::Paragraph(text) if text.align == Align::Center => Some(&text.images),
      _ => None,
    })
    .flatten()
    .map(|(_, image)| image.width)
    .collect();
  assert_eq!(centered, [128, 900]);
  assert!(blocks.iter().any(|block| matches!(
    block,
    Block::Paragraph(line) if line.text.starts_with("Latest release License")
  )));
}

#[test]
fn an_image_keeps_its_place_its_link_and_the_size_it_is_asked_for() {
  let folder = std::env::temp_dir().join(format!("visr-markdown-{}", std::process::id()));
  std::fs::create_dir_all(&folder).expect("create the folder");
  let svg = "<?xml version='1.0'?><svg viewBox='0 0 30 20.5'></svg>";
  std::fs::write(folder.join("a é.svg"), svg).expect("write the image");
  let image = |width, height, link: Option<&str>| Image {
    path: folder.join("a é.svg"),
    width,
    height,
    link: link.map(|link| link.to_string().into()),
  };
  let blocks = parse(
    "# ![x](a%20%C3%A9.svg)\n\n| a |\n| - |\n| ![x](a%20é.svg) |\n\n\
     Press ![x](<a é.svg>) to [go ![x](<a é.svg>)](b.md)\n\n\
     <p><a href='c'><img src='a é.svg' height=42></a>\n<img src='a é.svg' width=60px></p>",
    &folder,
  );
  std::fs::remove_dir_all(&folder).expect("remove the folder");
  let Block::Heading { text, .. } = &blocks[0] else {
    panic!("a heading, not {:?}", blocks[0]);
  };
  assert_eq!(text.images, [(0, image(30, 21, None))]);
  assert!(format!("{:?}", blocks[2]).contains("a é.svg"));
  let Block::Paragraph(text) = &blocks[3] else {
    panic!("a paragraph, not {:?}", blocks[3]);
  };
  assert_eq!(text.text, "Press  to go ");
  let linked = image(30, 21, Some("b.md"));
  assert_eq!(text.images, [(6, image(30, 21, None)), (13, linked)]);
  assert_eq!(ui::document::links(&blocks[3]), ["b.md"]);
  let Block::Paragraph(text) = &blocks[4] else {
    panic!("a paragraph, not {:?}", blocks[4]);
  };
  assert_eq!(text.text, " ");
  assert_eq!(
    text.images,
    [(0, image(60, 42, Some("c"))), (1, image(60, 42, None))]
  );
}

#[test]
fn a_file_made_to_be_slow_is_read_in_time() {
  let start = std::time::Instant::now();
  let many = 200_000;
  read(&format!("http://a{}", ")".repeat(many)));
  read(&"xhttp://".repeat(many / 8));
  read(&"http://a ".repeat(many / 8));
  read(&format!("<div>\n{}", "<script>".repeat(many / 8)));
  read(&format!(
    "{}{}",
    "<div>".repeat(many / 8),
    "</p>".repeat(many / 8)
  ));
  assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[test]
fn endless_nesting_ends_as_text() {
  // As small as the stack of a background thread can be.
  let reading = std::thread::Builder::new().stack_size(512 * 1024);
  let reading = reading.spawn(|| {
    let quotes = read(&format!("{} deep", ">".repeat(50_000)));
    assert_eq!(quotes.len(), 1);
    assert!(format!("{quotes:?}").contains("deep"));
    read(&format!("{}x{}", "![".repeat(5_000), "](a)".repeat(5_000)));
    read(&"- ".repeat(5_000));
  });
  let reading = reading.expect("start the thread");
  reading.join().expect("read it whole");
}

#[test]
fn an_image_is_shown_only_from_this_machine() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
  let blocks = parse("Look: ![the app](screenshot.png)", &folder);
  assert!(matches!(&blocks[0], Block::Paragraph(text) if text.images.len() == 1));
  for address in ["https://a.dev/b.png", "missing.png", "//server/share/a.png"] {
    let (text, marks) = marked(&format!("![the app]({address})"));
    assert_eq!(text, "the app");
    assert_eq!(marks[0].1.link.as_deref(), Some(address));
  }
}

#[test]
fn only_paths_on_this_machine_are_files() {
  let folder = Path::new("docs");
  assert_eq!(
    local_path("a%20b.md#part", folder),
    Some(folder.join("a b.md"))
  );
  assert_eq!(
    local_path("gu%C3%ADa%281%29%.md", folder),
    Some(folder.join("guía(1)%.md"))
  );
  for address in [
    "https://a.dev",
    "file:///etc/hosts",
    "//server/share",
    "%2F%2Fserver/share",
    "\\\\server\\share",
    "#part",
    "",
  ] {
    assert_eq!(local_path(address, folder), None, "{address}");
  }
}

#[test]
fn an_anchor_finds_its_heading() {
  let blocks = read("# Visr\n\ntext\n\n## Before you say it's done\n");
  assert_eq!(heading_at(&blocks, "before-you-say-its-done"), Some(2));
  assert_eq!(heading_at(&blocks, "missing"), None);
  let blocks = read("### Added\n\n### Fixed\n\n### Added\n");
  assert_eq!(heading_at(&blocks, "added"), Some(0));
  assert_eq!(heading_at(&blocks, "added-1"), Some(2));
  // A name that a number already made is taken.
  let blocks = read("# Foo\n\n# Foo\n\n# Foo-1\n\n# Foo");
  let places = ["foo", "foo-1", "foo-1-1", "foo-2"].map(|name| heading_at(&blocks, name));
  assert_eq!(places, [Some(0), Some(1), Some(2), Some(3)]);
  let blocks = read("text\n\n> # In a quote\n\n- one\n- ## In a list\n");
  assert_eq!(heading_at(&blocks, "in-a-quote"), Some(1));
  assert_eq!(heading_at(&blocks, "in-a-list"), Some(3));
}

#[test]
fn this_projects_own_files_are_read_whole() {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
  for name in ["AGENTS.md", "README.md", "CHANGELOG.md", "docs/themes.md"] {
    let text = std::fs::read_to_string(root.join(name)).expect("the file is in the repository");
    let blocks = parse(&text, &root);
    let headings = blocks
      .iter()
      .filter(|block| matches!(block, Block::Heading { .. }))
      .count();
    assert!(headings > 5, "{name}: {headings}");
  }
}
