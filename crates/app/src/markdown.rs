//! Markdown as the parts `ui::document` draws. It follows CommonMark, with GitHub's tables, task
//! lists, footnotes, alerts and bare links. Of HTML, it keeps the text with its headings, lists,
//! links, images and marks; the rest of its tags are left out.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};

use gpui::SharedString;
use pulldown_cmark::{
  Alignment, BlockQuoteKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd, TextMergeStream,
};
use ui::document::{
  Align, Block, Image, List, ListItem, Marker, RichText, Table, TextMark, headings,
};

use crate::html::{self, Piece};

/// The most pixels of an image that is shown. A small file can claim to be a huge image, and
/// reading it would take all the memory.
const MAX_IMAGE_PIXELS: u64 = 64_000_000;

/// The most that is read of an SVG to find its size, which is at its start.
const SVG_HEAD_BYTES: u64 = 64 * 1024;
/// How many lists and quotes can be inside each other. What is deeper shows as plain text: a file
/// made to nest forever would use up the stack.
const MAX_DEPTH: usize = 24;
/// How many HTML tags that hold others are kept track of. The rest change nothing.
const MAX_CONTAINERS: usize = 256;

/// Whether a file is Markdown, by its name.
pub(crate) fn is_markdown(path: &Path) -> bool {
  path
    .extension()
    .is_some_and(|kind| kind.eq_ignore_ascii_case("md") || kind.eq_ignore_ascii_case("markdown"))
}

/// Reads `text`, whose images are looked for from `folder`. Looks at files, so it is for the
/// background executor.
pub(crate) fn parse(text: &str, folder: &Path) -> Vec<Block> {
  let options = Options::ENABLE_TABLES
    | Options::ENABLE_STRIKETHROUGH
    | Options::ENABLE_TASKLISTS
    | Options::ENABLE_FOOTNOTES
    | Options::ENABLE_GFM
    | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
  let text = text.trim_start_matches('\u{feff}');
  let mut reader = Reader {
    events: TextMergeStream::new(Parser::new_ext(text, options)),
    folder,
    task: None,
    depth: 0,
    align: Align::Left,
    containers: Vec::new(),
    sizes: HashMap::new(),
  };
  // Only what is in sight is drawn, block by block, so a long list or table is one for each of its
  // items or rows.
  reader
    .blocks()
    .into_iter()
    .flat_map(|block| match block {
      Block::List(list) => list.split().into_iter().map(Block::List).collect(),
      Block::Table(table) => table.split().into_iter().map(Block::Table).collect(),
      block => vec![block],
    })
    .collect()
}

/// The file a link or an image in a document points to, or `None` when it isn't one on this
/// machine's own disks. A `//server/share` address would make Windows sign in to that server.
pub(crate) fn local_path(address: &str, folder: &Path) -> Option<PathBuf> {
  let address = percent_decode(address.split(['#', '?']).next().unwrap_or_default());
  let remote = address.contains(':') || address.contains('\\') || address.starts_with("//");
  (!address.is_empty() && !remote).then(|| folder.join(address))
}

/// Puts back the characters an address writes as `%20`.
fn percent_decode(address: &str) -> String {
  let mut bytes = Vec::with_capacity(address.len());
  let mut rest = address.as_bytes();
  while let Some((&byte, after)) = rest.split_first() {
    let code = (byte == b'%')
      .then(|| after.get(..2))
      .flatten()
      .filter(|digits| digits.iter().all(u8::is_ascii_hexdigit))
      .and_then(|digits| std::str::from_utf8(digits).ok())
      .and_then(|digits| u8::from_str_radix(digits, 16).ok());
    bytes.push(code.unwrap_or(byte));
    rest = if code.is_some() { &after[2..] } else { after };
  }
  String::from_utf8_lossy(&bytes).into_owned()
}

/// The place of the block with the heading that `#anchor` points to, named as GitHub does: the
/// second one called "Added" is `added-1`, or the next number that no other heading has.
pub(crate) fn heading_at(blocks: &[Block], anchor: &str) -> Option<usize> {
  let anchor = percent_decode(anchor).to_lowercase();
  // The names given so far, with the last number tried after each one.
  let mut given: HashMap<String, usize> = HashMap::new();
  let headings = blocks
    .iter()
    .enumerate()
    .flat_map(|(index, block)| headings(block).into_iter().map(move |text| (index, text)));
  for (index, text) in headings {
    let plain = slug(&text.text);
    let mut name = plain.clone();
    if let Some(mut number) = given.get(&plain).copied() {
      while given.contains_key(&name) {
        number += 1;
        name = format!("{plain}-{number}");
      }
      given.insert(plain, number);
    }
    if name == anchor {
      return Some(index);
    }
    given.insert(name, 0);
  }
  None
}

fn slug(heading: &str) -> String {
  heading
    .to_lowercase()
    .chars()
    .filter(|letter| letter.is_alphanumeric() || matches!(letter, ' ' | '-' | '_'))
    .map(|letter| if letter == ' ' { '-' } else { letter })
    .collect()
}

/// Text on its way to being a [`RichText`], with the marks open at its end.
#[derive(Default)]
struct Line {
  text: String,
  marks: Vec<(Range<usize>, TextMark)>,
  open: Vec<TextMark>,
  /// The HTML tags among the marks that are open.
  tags: Vec<String>,
  /// Images, each with its place in the text.
  images: Vec<(usize, Image)>,
  /// A space of HTML that shows only if more text comes.
  space: bool,
}

impl Line {
  fn current(&self) -> TextMark {
    self.open.last().cloned().unwrap_or_default()
  }

  /// Opens a mark over the ones already open.
  fn open(&mut self, change: impl FnOnce(&mut TextMark)) {
    let mut mark = self.current();
    change(&mut mark);
    self.open.push(mark);
  }

  fn push(&mut self, text: &str, mark: TextMark) {
    if text.is_empty() {
      return;
    }
    self.push_space();
    let start = self.text.len();
    self.text.push_str(text);
    if mark != TextMark::default() {
      self.marks.push((start..self.text.len(), mark));
    }
  }

  /// Adds the space that was waiting for something to come after it, unless it would start a line.
  fn push_space(&mut self) {
    let starts = self.text.is_empty() && self.images.is_empty() || self.text.ends_with('\n');
    if std::mem::take(&mut self.space) && !starts {
      self.text.push(' ');
    }
  }

  /// Adds plain text. An address in it is a link, as it is on GitHub.
  fn push_text(&mut self, text: &str) {
    let mark = self.current();
    if mark.link.is_some() {
      self.push(text, mark);
      return;
    }
    let mut rest = text;
    while let Some(range) = find_address(rest) {
      let address = &rest[range.clone()];
      self.push(&rest[..range.start], mark.clone());
      let link = Some(SharedString::from(address.to_string()));
      self.push(
        address,
        TextMark {
          link,
          ..mark.clone()
        },
      );
      rest = &rest[range.end..];
    }
    self.push(rest, mark);
  }

  /// Adds text of HTML, where any run of spaces and new lines is one space.
  fn push_html(&mut self, text: &str) {
    let text = html::unescape(text);
    self.space |= text.starts_with(|letter: char| letter.is_ascii_whitespace());
    let words: Vec<&str> = text.split_ascii_whitespace().collect();
    if !words.is_empty() {
      self.push_text(&words.join(" "));
      self.space = text.ends_with(|letter: char| letter.is_ascii_whitespace());
    }
  }

  /// Leaves the text gathered so far in `blocks`.
  fn finish(self, align: Align, blocks: &mut Vec<Block>) {
    if !self.is_blank() {
      blocks.push(Block::Paragraph(self.into_text(align)));
    }
  }

  fn finish_heading(self, level: u8, align: Align, blocks: &mut Vec<Block>) {
    if !self.is_blank() {
      let text = self.into_text(align);
      blocks.push(Block::Heading { level, text });
    }
  }

  fn is_blank(&self) -> bool {
    self.text.trim().is_empty() && self.images.is_empty()
  }

  fn into_text(self, align: Align) -> RichText {
    RichText {
      text: self.text.into(),
      marks: self.marks,
      images: self.images,
      align,
    }
  }
}

/// Where the first web address in `text` is, without the punctuation that ends its sentence.
fn find_address(text: &str) -> Option<Range<usize>> {
  text.match_indices("http").find_map(|(start, _)| {
    let scheme = ["https://", "http://"]
      .into_iter()
      .find(|scheme| text[start..].starts_with(scheme))?;
    let before = text[..start].chars().next_back();
    if before.is_some_and(char::is_alphanumeric) {
      return None;
    }
    let length = text[start..]
      .find(|letter: char| letter.is_whitespace() || matches!(letter, '<' | '>' | '"' | '`'))
      .unwrap_or(text.len() - start);
    let address = without_sentence_end(&text[start..start + length]);
    (address.len() > scheme.len()).then(|| start..start + address.len())
  })
}

fn without_sentence_end(mut address: &str) -> &str {
  let opened = address.matches('(').count();
  let mut closed = address.matches(')').count();
  loop {
    let mut shorter = address.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_']);
    // A bracket that closes one before the address isn't the address's own.
    if closed > opened
      && let Some(inner) = shorter.strip_suffix(')')
    {
      shorter = inner;
      closed -= 1;
    }
    if shorter.len() == address.len() {
      return address;
    }
    address = shorter;
  }
}

struct Reader<'a, I: Iterator<Item = Event<'a>>> {
  events: I,
  folder: &'a Path,
  /// The box at the start of the list item being read.
  task: Option<bool>,
  /// How many blocks the one being read is inside of.
  depth: usize,
  /// Which side the text goes on, as the HTML around it says.
  align: Align,
  /// The HTML blocks that are open, each with the side that comes back when it ends. One can have
  /// Markdown inside, so it outlives the piece of HTML it starts in.
  containers: Vec<(String, Align)>,
  /// The size of each image seen, as many documents show the same one again and again.
  sizes: HashMap<PathBuf, Option<(u32, u32)>>,
}

impl<'a, I: Iterator<Item = Event<'a>>> Reader<'a, I> {
  /// Reads up to the end of what is open. Text can come without a paragraph around it, as in a
  /// list whose items are one line each.
  fn blocks(&mut self) -> Vec<Block> {
    self.depth += 1;
    let mut blocks = Vec::new();
    let mut loose = Line::default();
    while let Some(event) = self.events.next() {
      let tag = match event {
        Event::Start(tag) if !is_inline(&tag.to_end()) => tag,
        Event::End(end) if !is_inline(&end) => break,
        Event::Rule => {
          std::mem::take(&mut loose).finish(self.align, &mut blocks);
          blocks.push(Block::Rule);
          continue;
        }
        event => {
          self.inline(event, &mut loose);
          continue;
        }
      };
      std::mem::take(&mut loose).finish(self.align, &mut blocks);
      match tag {
        Tag::Paragraph => self.line().finish(self.align, &mut blocks),
        Tag::Heading { level, .. } => {
          self
            .line()
            .finish_heading(level as u8, self.align, &mut blocks);
        }
        Tag::BlockQuote(_) | Tag::List(_) | Tag::FootnoteDefinition(_)
          if self.depth > MAX_DEPTH =>
        {
          self.flat_line().finish(self.align, &mut blocks);
        }
        Tag::BlockQuote(kind) => {
          let mut quoted = self.blocks();
          if let Some(kind) = kind {
            quoted.insert(0, alert_title(kind));
          }
          blocks.push(Block::Quote(quoted));
        }
        Tag::CodeBlock(_) | Tag::MetadataBlock(_) => {
          let code = self.raw_text();
          blocks.push(code_block(&code));
        }
        Tag::HtmlBlock => {
          let html = self.raw_text();
          blocks.extend(self.html_block(&html));
        }
        Tag::List(first) => blocks.push(Block::List(List::new(self.items(first)))),
        Tag::Table(columns) => blocks.push(Block::Table(self.table(&columns))),
        Tag::FootnoteDefinition(name) => {
          let note = ListItem {
            marker: Marker::Note(shared(&name)),
            blocks: self.blocks(),
          };
          blocks.push(Block::List(List::new(vec![note])));
        }
        // Nothing else opens a block with the options above.
        _ => blocks.extend(self.blocks()),
      }
    }
    loose.finish(self.align, &mut blocks);
    self.depth -= 1;
    blocks
  }

  /// Reads the text up to the end of the block it is in.
  fn line(&mut self) -> Line {
    let mut line = Line::default();
    while let Some(event) = self.events.next() {
      match event {
        Event::End(end) if !is_inline(&end) => break,
        event => self.inline(event, &mut line),
      }
    }
    line
  }

  fn inline(&mut self, event: Event<'a>, line: &mut Line) {
    match event {
      Event::Text(text) => line.push_text(&text),
      Event::Code(code) => {
        let mark = TextMark {
          code: true,
          ..line.current()
        };
        line.push(&code, mark);
      }
      // After a `<br>` it is the end of the same line.
      Event::SoftBreak if line.text.ends_with('\n') => {}
      Event::SoftBreak => line.push(" ", line.current()),
      Event::HardBreak => line.push("\n", line.current()),
      Event::InlineHtml(html) => {
        for piece in html::pieces(&html) {
          if let Piece::Tag(tag) = piece {
            self.html_tag(&tag, line);
          }
        }
      }
      Event::FootnoteReference(name) => line.push(&format!("[{name}]"), line.current()),
      Event::TaskListMarker(done) => self.task = Some(done),
      Event::Start(Tag::Emphasis) => line.open(|mark| mark.italic = true),
      Event::Start(Tag::Strong) => line.open(|mark| mark.bold = true),
      Event::Start(Tag::Strikethrough) => line.open(|mark| mark.struck = true),
      Event::Start(Tag::Link {
        link_type,
        dest_url,
        ..
      }) => {
        let link = match link_type {
          LinkType::Email => format!("mailto:{dest_url}").into(),
          _ => shared(&dest_url),
        };
        line.open(|mark| mark.link = Some(link));
      }
      Event::Start(Tag::Image { dest_url, .. }) => {
        let description = self.flat_line().text;
        self.image(&dest_url, &description, AskedSize::default(), line);
      }
      Event::End(_) => {
        line.open.pop();
      }
      // Math and the other marks are not among the options above, and nothing else
      // is part of a text.
      _ => {}
    }
  }

  /// Reads up to the end of what was just opened as plain text, however deep it goes.
  fn flat_line(&mut self) -> Line {
    let mut line = Line::default();
    let mut open = 1;
    for event in self.events.by_ref() {
      match event {
        Event::Start(_) => open += 1,
        Event::End(end) => {
          open -= 1;
          if open == 0 {
            break;
          }
          line.space |= !is_inline(&end);
        }
        Event::Text(text) | Event::Code(text) => line.push(&text, TextMark::default()),
        Event::SoftBreak | Event::HardBreak => line.space = true,
        _ => {}
      }
    }
    line
  }

  fn image_size(&mut self, path: &Path) -> Option<(u32, u32)> {
    if let Some(size) = self.sizes.get(path) {
      return *size;
    }
    let size = own_size(path);
    self.sizes.insert(path.to_path_buf(), size);
    size
  }

  /// An image when it is a file on this machine, else its description. One from the network is
  /// never loaded, so that opening a file connects to nothing.
  fn image(&mut self, address: &str, description: &str, size: AskedSize, line: &mut Line) {
    if let Some(path) = local_path(address, self.folder)
      && let Some((width, height)) = self.image_size(&path).and_then(|own| size.applied(own))
    {
      line.push_space();
      let image = Image {
        path,
        width,
        height,
        link: line.current().link,
      };
      line.images.push((line.text.len(), image));
      return;
    }
    let text = if description.is_empty() {
      "Image"
    } else {
      description
    };
    let mark = line.current();
    let link = mark
      .link
      .clone()
      .or_else(|| Some(address.to_string().into()));
    line.push(text, TextMark { link, ..mark });
  }

  /// Reads a piece of HTML that stands on its own.
  fn html_block(&mut self, html: &str) -> Vec<Block> {
    let mut found = HtmlBlocks::default();
    let mut line = Line::default();
    let mut heading = None;
    // What a `<pre>` has so far, as it is written.
    let mut code: Option<String> = None;
    for piece in html::pieces(html) {
      if let Some(text) = &mut code {
        match piece {
          Piece::Text(more) => text.push_str(&html::unescape(more)),
          Piece::Tag(tag) if tag.name == "pre" && tag.closing => {
            found.push(vec![code_block(text.trim_start_matches('\n'))]);
            code = None;
          }
          Piece::Tag(tag) if tag.name == "br" => text.push('\n'),
          Piece::Tag(_) => {}
        }
        continue;
      }
      match piece {
        Piece::Text(text) => line.push_html(text),
        Piece::Tag(tag) if tag.is_block() => {
          found.push(self.html_line(std::mem::take(&mut line), heading.take()));
          if tag.name == "pre" {
            code = (!tag.closing).then(String::new);
            continue;
          }
          self.enter_or_leave(&tag);
          if !tag.closing {
            heading = tag.heading_level();
          }
          found.enter_or_leave(&tag);
        }
        Piece::Tag(tag) => self.html_tag(&tag, &mut line),
      }
    }
    found.push(match code {
      Some(code) => vec![code_block(code.trim_start_matches('\n'))],
      None => self.html_line(line, heading),
    });
    // A paragraph or a heading left open ends with its piece of HTML.
    let open = self
      .containers
      .iter()
      .position(|(name, _)| matches!(name.as_str(), "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"));
    if let Some(open) = open {
      self.leave(open);
    }
    found.finish()
  }

  /// The text between two tags, as a heading of the level given or as a paragraph.
  fn html_line(&self, line: Line, heading: Option<u8>) -> Vec<Block> {
    let mut blocks = Vec::new();
    match heading {
      Some(level) => line.finish_heading(level, self.align, &mut blocks),
      None => line.finish(self.align, &mut blocks),
    }
    blocks
  }

  /// Keeps track of the side the text goes on.
  fn enter_or_leave(&mut self, tag: &html::Tag<'_>) {
    if tag.closing {
      let open = self
        .containers
        .iter()
        .rposition(|(name, _)| *name == tag.name);
      if let Some(open) = open {
        self.leave(open);
      }
      return;
    }
    // A rule has no end.
    if tag.name == "hr" || self.containers.len() >= MAX_CONTAINERS {
      return;
    }
    self.containers.push((tag.name.clone(), self.align));
    let side = tag.attribute("align").map(|side| side.to_lowercase());
    self.align = match side.as_deref() {
      Some("center" | "middle") => Align::Center,
      Some("right") => Align::Right,
      Some(_) => Align::Left,
      None if tag.name == "center" => Align::Center,
      None => self.align,
    };
  }

  /// Ends the open container at `index` and those inside it.
  fn leave(&mut self, index: usize) {
    if let Some((_, before)) = self.containers.drain(index..).next() {
      self.align = before;
    }
  }

  /// A tag inside a text. Those that aren't here change nothing.
  fn html_tag(&mut self, tag: &html::Tag<'_>, line: &mut Line) {
    if tag.closing {
      if line.tags.last() == Some(&tag.name) {
        line.tags.pop();
        line.open.pop();
      }
      return;
    }
    match tag.name.as_str() {
      "br" => return line.push("\n", line.current()),
      "img" => {
        let address = tag.attribute("src").unwrap_or_default();
        let description = tag.attribute("alt").unwrap_or_default();
        let side = |name| {
          let side = tag.attribute(name)?;
          let side = side.trim().trim_end_matches("px").parse().ok();
          side.filter(|side| *side > 0)
        };
        let size = AskedSize {
          width: side("width"),
          height: side("height"),
        };
        return self.image(&address, &description, size, line);
      }
      "a" => {
        let link = tag.attribute("href").map(SharedString::from);
        line.open(|mark| mark.link = link);
      }
      "b" | "strong" => line.open(|mark| mark.bold = true),
      "i" | "em" => line.open(|mark| mark.italic = true),
      "s" | "del" | "strike" => line.open(|mark| mark.struck = true),
      "code" | "kbd" | "samp" | "tt" => line.open(|mark| mark.code = true),
      _ => return,
    }
    line.tags.push(tag.name.clone());
  }

  /// The text up to the end of the block it is in, as it is written.
  fn raw_text(&mut self) -> String {
    let mut raw = String::new();
    for event in self.events.by_ref() {
      match event {
        Event::Text(text) | Event::Html(text) => raw.push_str(&text),
        Event::End(_) => break,
        _ => {}
      }
    }
    raw
  }

  fn items(&mut self, first: Option<u64>) -> Vec<ListItem> {
    let mut items = Vec::new();
    let mut number = first;
    while let Some(Event::Start(_)) = self.events.next() {
      // An item inside this one has its own box.
      let outer = self.task.take();
      let blocks = self.blocks();
      let marker = match (self.task.take(), number) {
        (Some(done), _) => Marker::Task { done },
        (None, Some(number)) => Marker::Number(number),
        (None, None) => Marker::Bullet,
      };
      self.task = outer;
      number = number.map(|number| number + 1);
      items.push(ListItem { marker, blocks });
    }
    items
  }

  fn table(&mut self, columns: &[Alignment]) -> Table {
    let columns: Vec<Align> = columns
      .iter()
      .map(|align| match align {
        Alignment::None | Alignment::Left => Align::Left,
        Alignment::Center => Align::Center,
        Alignment::Right => Align::Right,
      })
      .collect();
    let mut rows = Vec::new();
    // A head or a row, until the end of the table.
    while let Some(Event::Start(_)) = self.events.next() {
      let mut cells = Vec::with_capacity(columns.len());
      while let Some(Event::Start(_)) = self.events.next() {
        let align = columns.get(cells.len()).copied().unwrap_or_default();
        cells.push(self.line().into_text(align));
      }
      rows.push(cells);
    }
    Table::new(&columns, rows)
  }
}

/// The blocks of a piece of HTML, those of its open lists apart.
#[derive(Default)]
struct HtmlBlocks {
  done: Vec<Block>,
  lists: Vec<HtmlList>,
}

struct HtmlList {
  /// The number of its first item, in a list with numbers.
  first: Option<u64>,
  items: Vec<Vec<Block>>,
  /// Whether the last item is still open.
  in_item: bool,
}

impl HtmlBlocks {
  /// Adds blocks where the text goes now.
  fn push(&mut self, blocks: Vec<Block>) {
    if blocks.is_empty() {
      return;
    }
    let Some(list) = self.lists.last_mut() else {
      self.done.extend(blocks);
      return;
    };
    match list.items.last_mut().filter(|_| list.in_item) {
      Some(item) => item.extend(blocks),
      None => {
        list.items.push(blocks);
        list.in_item = true;
      }
    }
  }

  fn enter_or_leave(&mut self, tag: &html::Tag<'_>) {
    match (tag.name.as_str(), tag.closing) {
      ("hr", _) => self.push(vec![Block::Rule]),
      ("ul", false) => self.open_list(None),
      ("ol", false) => {
        let first = tag.attribute("start").and_then(|start| start.parse().ok());
        self.open_list(Some(first.unwrap_or(1)));
      }
      ("ul" | "ol", true) => self.close_list(),
      ("li", false) => {
        if self.lists.is_empty() {
          self.open_list(None);
        }
        if let Some(list) = self.lists.last_mut() {
          list.items.push(Vec::new());
          list.in_item = true;
        }
      }
      ("li", true) => {
        if let Some(list) = self.lists.last_mut() {
          list.in_item = false;
        }
      }
      _ => {}
    }
  }

  fn open_list(&mut self, first: Option<u64>) {
    if self.lists.len() < MAX_DEPTH {
      self.lists.push(HtmlList {
        first,
        items: Vec::new(),
        in_item: false,
      });
    }
  }

  fn close_list(&mut self) {
    let Some(list) = self.lists.pop().filter(|list| !list.items.is_empty()) else {
      return;
    };
    let markers = (0..).map(|index| match list.first {
      Some(first) => Marker::Number(first.saturating_add(index)),
      None => Marker::Bullet,
    });
    let items = markers.zip(list.items);
    let items = items.map(|(marker, blocks)| ListItem { marker, blocks });
    self.push(vec![Block::List(List::new(items.collect()))]);
  }

  /// All the blocks, with the lists that were left open.
  fn finish(mut self) -> Vec<Block> {
    while !self.lists.is_empty() {
      self.close_list();
    }
    self.done
  }
}

fn code_block(code: &str) -> Block {
  let code = code.trim_end_matches('\n').replace('\t', "    ");
  Block::Code(code.into())
}

fn shared(text: &CowStr<'_>) -> SharedString {
  text.to_string().into()
}

/// Whether a tag is part of a text, and not a block of its own.
fn is_inline(end: &TagEnd) -> bool {
  matches!(
    end,
    TagEnd::Emphasis
      | TagEnd::Strong
      | TagEnd::Strikethrough
      | TagEnd::Superscript
      | TagEnd::Subscript
      | TagEnd::Link
      | TagEnd::Image
  )
}

/// The size an image is asked to show at. With one side only, the other follows.
#[derive(Debug, Clone, Copy, Default)]
struct AskedSize {
  width: Option<u32>,
  height: Option<u32>,
}

impl AskedSize {
  /// The width and height an image of the size `(width, height)` shows at.
  fn applied(self, (width, height): (u32, u32)) -> Option<(u32, u32)> {
    let scaled = |side: u32, asked: u32, from: u32| {
      let side = u64::from(side) * u64::from(asked) / u64::from(from);
      u32::try_from(side.max(1)).ok()
    };
    match (self.width, self.height) {
      (Some(width), Some(height)) => Some((width, height)),
      (Some(wanted), None) => Some((wanted, scaled(height, wanted, width)?)),
      (None, Some(wanted)) => Some((scaled(width, wanted, height)?, wanted)),
      (None, None) => Some((width, height)),
    }
  }
}

/// The width and height of the image at `path`, or `None` when it can't be shown.
fn own_size(path: &Path) -> Option<(u32, u32)> {
  // Anything else, such as a pipe, could keep the read waiting forever.
  if !path.is_file() {
    return None;
  }
  let is_svg = path
    .extension()
    .is_some_and(|kind| kind.eq_ignore_ascii_case("svg"));
  let (width, height) = if is_svg {
    svg_size(path)?
  } else {
    image::image_dimensions(path).ok()?
  };
  let pixels = u64::from(width) * u64::from(height);
  (1..=MAX_IMAGE_PIXELS)
    .contains(&pixels)
    .then_some((width, height))
}

/// The size an SVG gives itself, or the one of its drawing area.
fn svg_size(path: &Path) -> Option<(u32, u32)> {
  let mut head = Vec::new();
  let file = File::open(path).ok()?;
  file.take(SVG_HEAD_BYTES).read_to_end(&mut head).ok()?;
  let head = String::from_utf8_lossy(&head);
  let svg = html::pieces(&head)
    .into_iter()
    .find_map(|piece| match piece {
      Piece::Tag(tag) if tag.name == "svg" => Some(tag),
      _ => None,
    })?;
  let side = |name| -> Option<f32> {
    svg
      .attribute(name)?
      .trim_end_matches("px")
      .trim()
      .parse()
      .ok()
  };
  let (width, height) = side("width").zip(side("height")).or_else(|| {
    let area = svg.attribute("viewBox")?;
    let mut sides = area
      .split([' ', ','])
      .filter(|side| !side.is_empty())
      .skip(2)
      .map_while(|side| side.parse().ok());
    Some((sides.next()?, sides.next()?))
  })?;
  Some((width.ceil() as u32, height.ceil() as u32))
}

fn alert_title(kind: BlockQuoteKind) -> Block {
  let title = match kind {
    BlockQuoteKind::Note => "Note",
    BlockQuoteKind::Tip => "Tip",
    BlockQuoteKind::Important => "Important",
    BlockQuoteKind::Warning => "Warning",
    BlockQuoteKind::Caution => "Caution",
  };
  Block::Paragraph(RichText {
    text: title.into(),
    marks: vec![(
      0..title.len(),
      TextMark {
        bold: true,
        ..TextMark::default()
      },
    )],
    ..RichText::default()
  })
}

#[cfg(test)]
mod tests;
