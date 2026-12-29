//! A formatted text to read, such as a Markdown file: its headings, paragraphs, lists, tables and
//! the rest, drawn from plain data that the caller has already read.

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
  AnyElement, App, FontStyle, FontWeight, HighlightStyle, InteractiveText, ObjectFit, SharedString,
  StrikethroughStyle, Styled, StyledText, UnderlineStyle, Window, div, img, prelude::*, px,
  relative,
};

use crate::colors::Colors;
use crate::icons::{ICON_CHECK, IconSize, small_icon};
use crate::tokens::{DOCUMENT_WIDTH, RADIUS_MD, RADIUS_SM, TEXT_BASE, TEXT_LG, TEXT_SM, TEXT_XL};

/// The height of a line, in times its text's size.
const LINE_HEIGHT: f32 = 1.6;
/// The room above and below a block, and between the items of a list.
const BLOCK_GAP: f32 = 8.0;
const ITEM_GAP: f32 = 4.0;
/// How much of an image that is a link shows with the pointer over it.
const LINK_HOVER_OPACITY: f32 = 0.85;
/// The box of a task, done or not.
const CHECKBOX_SIZE: f32 = 14.0;
/// Room for a list's marks, so that the text of its items lines up.
const MARKER_WIDTH: f32 = 24.0;
/// The room each letter of a mark takes, for those that need more than that.
const MARKER_LETTER: f32 = 10.0;
/// How many letters of a column count toward its width, at least and at most.
const COLUMN_LETTERS: (usize, usize) = (6, 48);
/// About how wide a letter is, to compare an image with a text.
const LETTER_WIDTH: usize = 8;
/// The padding of a cell, in letters.
const CELL_PADDING: usize = 4;

/// How a piece of text differs from the text around it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextMark {
  pub bold: bool,
  pub italic: bool,
  pub struck: bool,
  pub code: bool,
  /// Where a click on it goes.
  pub link: Option<SharedString>,
}

/// Which side the lines of a text are on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
  #[default]
  Left,
  Center,
  Right,
}

/// A picture inside a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
  pub path: PathBuf,
  /// The size it shows at, so that its place is right before it loads.
  pub width: u32,
  pub height: u32,
  /// Where a click on it goes.
  pub link: Option<SharedString>,
}

/// Text with marks on some of its parts, in order and never over each other, and images between
/// its letters, also in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RichText {
  pub text: SharedString,
  pub marks: Vec<(Range<usize>, TextMark)>,
  pub images: Vec<(usize, Image)>,
  pub align: Align,
}

impl RichText {
  /// The part of the text at `range`, with its marks and without its images.
  fn part(&self, range: Range<usize>) -> Self {
    // Only the marks it touches: it is called for each word, and a long text has many.
    let first = self
      .marks
      .partition_point(|(marked, _)| marked.end <= range.start);
    let marks = self.marks[first..]
      .iter()
      .map_while(|(marked, mark)| Some((overlap(marked, &range)?, mark.clone())));
    Self {
      marks: marks.collect(),
      images: Vec::new(),
      text: self.text[range].to_string().into(),
      align: self.align,
    }
  }
}

/// What `range` has of `whole`, counted from the start of `whole`.
fn overlap(range: &Range<usize>, whole: &Range<usize>) -> Option<Range<usize>> {
  let (start, end) = (range.start.max(whole.start), range.end.min(whole.end));
  (start < end).then(|| start - whole.start..end - whole.start)
}

/// What an item of a list starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Marker {
  Bullet,
  Number(u64),
  Task {
    done: bool,
  },
  /// The name of a footnote.
  Note(SharedString),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
  pub marker: Marker,
  pub blocks: Vec<Block>,
}

/// A list, or one of the pieces of a long one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
  items: Vec<ListItem>,
  /// The most letters of its marks: the same in all its pieces, so that their texts line up.
  marker_letters: usize,
  /// Whether this piece has its first and its last item, which have more room around them.
  starts: bool,
  ends: bool,
}

impl List {
  pub fn new(items: Vec<ListItem>) -> Self {
    let letters = items.iter().map(|item| match &item.marker {
      Marker::Bullet | Marker::Task { .. } => 0,
      Marker::Number(number) => number.to_string().len() + 1,
      Marker::Note(name) => name.chars().count() + 2,
    });
    Self {
      marker_letters: letters.max().unwrap_or(0),
      items,
      starts: true,
      ends: true,
    }
  }

  /// The same list in pieces of one item, for a caller that draws only those in sight.
  pub fn split(self) -> Vec<List> {
    let last = self.items.len().saturating_sub(1);
    let pieces = self.items.into_iter().enumerate();
    pieces
      .map(|(index, item)| List {
        items: vec![item],
        marker_letters: self.marker_letters,
        starts: index == 0,
        ends: index == last,
      })
      .collect()
  }
}

/// A table, or one of the pieces of a long one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
  columns: Vec<Column>,
  rows: Vec<Vec<RichText>>,
  /// Whether this piece has the header, which is its first row, and the last row.
  starts: bool,
  ends: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Column {
  align: Align,
  /// The most letters in it: the same in all the pieces, so that their columns line up.
  letters: usize,
}

impl Table {
  /// The first of the `rows` is the header. Every row has as many cells as there are columns.
  pub fn new(columns: &[Align], rows: Vec<Vec<RichText>>) -> Self {
    let columns = columns.iter().enumerate().map(|(column, align)| {
      let cells = rows.iter().filter_map(|cells| cells.get(column));
      Column {
        align: *align,
        letters: cells.map(letters).max().unwrap_or(0),
      }
    });
    Self {
      columns: columns.collect(),
      rows,
      starts: true,
      ends: true,
    }
  }

  /// The same table in pieces of one row, for a caller that draws only those in sight.
  pub fn split(self) -> Vec<Table> {
    let last = self.rows.len().saturating_sub(1);
    let pieces = self.rows.into_iter().enumerate();
    pieces
      .map(|(index, row)| Table {
        columns: self.columns.clone(),
        rows: vec![row],
        starts: index == 0,
        ends: index == last,
      })
      .collect()
  }

  /// How much of the table each column takes: they add up to 1.
  fn widths(&self) -> impl Iterator<Item = f32> {
    let share = |column: &Column| {
      let letters = column.letters.clamp(COLUMN_LETTERS.0, COLUMN_LETTERS.1);
      (letters + CELL_PADDING) as f32
    };
    let total: f32 = self.columns.iter().map(share).sum();
    self.columns.iter().map(move |column| share(column) / total)
  }
}

/// How wide a cell is, in letters.
fn letters(cell: &RichText) -> usize {
  let images = cell.images.iter();
  let images: usize = images
    .map(|(_, image)| image.width as usize / LETTER_WIDTH)
    .sum();
  cell.text.chars().count() + images
}

/// One part of a document, from top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
  Heading {
    /// 1 for the biggest, up to 6.
    level: u8,
    text: RichText,
  },
  Paragraph(RichText),
  Code(SharedString),
  Quote(Vec<Block>),
  List(List),
  Table(Table),
  Rule,
}

/// What a click on a link calls, with where the link goes.
pub type LinkHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// What every part of a document is drawn with.
#[derive(Clone)]
pub struct DocumentStyle {
  pub colors: Colors,
  /// The font of code, inside a text and on its own.
  pub code_font: SharedString,
  pub on_link: LinkHandler,
}

/// Where the links of a block go, in reading order. `document_block` takes the place of one of
/// them to show that it has the keyboard.
pub fn links(block: &Block) -> Vec<SharedString> {
  let mut found = Vec::new();
  collect_links(block, &mut found);
  found
}

/// Goes through the texts in the same order as `Painter` draws them.
fn collect_links(block: &Block, found: &mut Vec<SharedString>) {
  let mut add =
    |text: &RichText| found.extend(text_links(text).into_iter().map(|link| link.target));
  match block {
    Block::Heading { text, .. } | Block::Paragraph(text) => add(text),
    Block::Table(table) => table.rows.iter().flatten().for_each(add),
    Block::Quote(blocks) => blocks.iter().for_each(|block| collect_links(block, found)),
    Block::List(list) => {
      let blocks = list.items.iter().flat_map(|item| &item.blocks);
      blocks.for_each(|block| collect_links(block, found));
    }
    Block::Code(_) | Block::Rule => {}
  }
}

/// The headings of a block, in reading order: itself, or those in a quote or a list.
pub fn headings(block: &Block) -> Vec<&RichText> {
  let mut found = Vec::new();
  collect_headings(block, &mut found);
  found
}

fn collect_headings<'a>(block: &'a Block, found: &mut Vec<&'a RichText>) {
  match block {
    Block::Heading { text, .. } => found.push(text),
    Block::Quote(blocks) => blocks
      .iter()
      .for_each(|block| collect_headings(block, found)),
    Block::List(list) => {
      let blocks = list.items.iter().flat_map(|item| &item.blocks);
      blocks.for_each(|block| collect_headings(block, found));
    }
    Block::Paragraph(_) | Block::Code(_) | Block::Table(_) | Block::Rule => {}
  }
}

/// A link of a text.
#[derive(Debug)]
struct Link {
  target: SharedString,
  /// The part of the text it takes: none for an image on its own.
  range: Range<usize>,
  /// From its first image to its last one, by their place among those of the text.
  images: Range<usize>,
}

/// The links of a text and its images. One with marks of its own inside, such as code, or with
/// both text and images, is still one.
fn text_links(rich: &RichText) -> Vec<Link> {
  let marks = rich.marks.iter().filter_map(|(range, mark)| {
    Some(Link {
      target: mark.link.clone()?,
      range: range.clone(),
      images: 0..0,
    })
  });
  let images = rich.images.iter().enumerate();
  let images = images.filter_map(|(index, (at, image))| {
    Some(Link {
      target: image.link.clone()?,
      range: *at..*at,
      images: index..index + 1,
    })
  });
  let mut found: Vec<Link> = marks.chain(images).collect();
  found.sort_by_key(|link| (link.range.start, link.range.end));
  let mut links: Vec<Link> = Vec::with_capacity(found.len());
  for link in found {
    match links.last_mut() {
      Some(last) if last.range.end == link.range.start && last.target == link.target => {
        last.range.end = link.range.end;
        if last.images.is_empty() {
          last.images = link.images;
        } else if !link.images.is_empty() {
          last.images.end = link.images.end;
        }
      }
      _ => links.push(link),
    }
  }
  links
}

/// The part of a document at `index`, in a column no wider than is good to read. The caller puts
/// them in a list, which can leave out those out of sight. `focused` is the link that has the
/// keyboard, by its place in `links`.
pub fn document_block(
  index: usize,
  block: &Block,
  focused: Option<usize>,
  style: &DocumentStyle,
) -> AnyElement {
  let mut painter = Painter {
    style,
    focused,
    text_size: TEXT_BASE,
    texts: 0,
    links: 0,
  };
  // The pieces of one list or table are closer than two blocks.
  let (above, below) = match block {
    Block::List(list) if !list.starts => (ITEM_GAP, list.ends),
    Block::List(list) => (BLOCK_GAP, list.ends),
    Block::Table(table) if !table.starts => (0.0, table.ends),
    Block::Table(table) => (BLOCK_GAP, table.ends),
    _ => (BLOCK_GAP, true),
  };
  div()
    .id(("document-block", index))
    .w_full()
    .flex()
    .justify_center()
    .text_size(px(TEXT_BASE))
    .line_height(relative(LINE_HEIGHT))
    .text_color(style.colors.text)
    .child(
      div()
        .w_full()
        .max_w(px(DOCUMENT_WIDTH))
        .px_6()
        .pt(px(above))
        .when(below, |column| column.pb(px(BLOCK_GAP)))
        .child(painter.block(block)),
    )
    .into_any_element()
}

/// Draws the parts of one block, counting its texts and links to tell them apart.
struct Painter<'a> {
  style: &'a DocumentStyle,
  focused: Option<usize>,
  /// The size of the text being drawn.
  text_size: f32,
  texts: usize,
  links: usize,
}

impl Painter<'_> {
  fn block(&mut self, block: &Block) -> AnyElement {
    let colors = self.style.colors;
    match block {
      Block::Heading { level, text } => {
        let size = match level {
          1 => TEXT_XL,
          2 => TEXT_LG,
          _ => TEXT_BASE,
        };
        self.text_size = size;
        let text = self.text(text);
        self.text_size = TEXT_BASE;
        div()
          .pt_2()
          .text_size(px(size))
          .font_weight(FontWeight::SEMIBOLD)
          .when(*level > 3, |heading| {
            heading.text_color(colors.text_secondary)
          })
          .child(text)
          .into_any_element()
      }
      Block::Paragraph(text) => self.text(text),
      Block::Code(text) => div()
        .w_full()
        .p_3()
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(colors.border)
        .bg(colors.surface_sunken)
        .font_family(self.style.code_font.clone())
        .text_size(px(TEXT_SM))
        .child(text.clone())
        .into_any_element(),
      Block::Quote(blocks) => self
        .blocks(blocks)
        .pl_3()
        .border_l_2()
        .border_color(colors.border_input)
        .text_color(colors.text_secondary)
        .into_any_element(),
      Block::List(list) => div()
        .flex()
        .flex_col()
        .gap_1()
        .children(
          list
            .items
            .iter()
            .map(|item| self.item(item, marker_width(list.marker_letters))),
        )
        .into_any_element(),
      Block::Table(table) => self.table(table),
      Block::Rule => div()
        .my_2()
        .h(px(1.0))
        .w_full()
        .bg(colors.border)
        .into_any_element(),
    }
  }

  fn blocks(&mut self, blocks: &[Block]) -> gpui::Div {
    div()
      .min_w_0()
      .flex()
      .flex_col()
      .gap_2()
      .children(blocks.iter().map(|block| self.block(block)))
  }

  fn item(&mut self, item: &ListItem, marker_width: f32) -> AnyElement {
    let colors = self.style.colors;
    let line = px(TEXT_BASE * LINE_HEIGHT);
    let marker = div()
      .flex_none()
      .w(px(marker_width))
      .pr_2()
      .h(line)
      .flex()
      .items_center()
      .text_color(colors.text_muted);
    let marker = match &item.marker {
      Marker::Bullet => marker.child("•"),
      Marker::Number(number) => marker.child(format!("{number}.")),
      Marker::Note(name) => marker.child(format!("[{name}]")),
      Marker::Task { done } => marker.child(
        div()
          .size(px(CHECKBOX_SIZE))
          .flex()
          .items_center()
          .justify_center()
          .rounded(px(RADIUS_SM))
          .border_1()
          .border_color(colors.border_input)
          .when(*done, |mark| {
            mark.child(small_icon(ICON_CHECK, colors.text, IconSize::Tiny))
          }),
      ),
    };
    div()
      .flex()
      .items_start()
      .child(marker)
      .child(self.blocks(&item.blocks).flex_1())
      .into_any_element()
  }

  fn table(&mut self, table: &Table) -> AnyElement {
    let colors = self.style.colors;
    let widths: Vec<f32> = table.widths().collect();
    let rows = table.rows.iter().enumerate().map(|(index, cells)| {
      let is_header = table.starts && index == 0;
      let cells = cells.iter().zip(&table.columns).zip(&widths);
      div()
        .w_full()
        .flex()
        .when(is_header, |row| row.font_weight(FontWeight::SEMIBOLD))
        .when(!is_header, |row| {
          row.border_t_1().border_color(colors.border)
        })
        .children(cells.map(|((cell, column), width)| {
          div()
            .w(relative(*width))
            .min_w_0()
            .px_3()
            .py_2()
            .child(self.aligned_text(cell, column.align))
        }))
    });
    div()
      .w_full()
      .flex()
      .flex_col()
      .border_l_1()
      .border_r_1()
      .when(table.starts, |table| {
        table.border_t_1().rounded_t(px(RADIUS_MD))
      })
      .when(table.ends, |table| {
        table.border_b_1().rounded_b(px(RADIUS_MD))
      })
      .border_color(colors.border)
      .children(rows)
      .into_any_element()
  }

  fn text(&mut self, rich: &RichText) -> AnyElement {
    self.aligned_text(rich, rich.align)
  }

  fn aligned_text(&mut self, rich: &RichText, align: Align) -> AnyElement {
    let links = text_links(rich);
    let focused = self
      .focused
      .and_then(|focused| links.get(focused.checked_sub(self.links)?));
    self.links += links.len();
    if align == Align::Left && rich.images.is_empty() {
      return self.run(rich, focused.map(|link| link.range.clone()));
    }
    // Word by word, in lines that wrap: GPUI has no images inside a text, and in one that it
    // centers, clicks on the links and the background of code land in the wrong place.
    let lines = words(rich).into_iter().map(|words| {
      let words = words.into_iter().map(|word| match word {
        Word::Text(range) => {
          let focused = focused.and_then(|link| overlap(&link.range, &range));
          self.run(&rich.part(range), focused)
        }
        Word::Image(index) => {
          let (_, image) = &rich.images[index];
          let is_in = |link: &Link| image.link.is_some() && link.images.contains(&index);
          let has_keyboard = focused.is_some_and(is_in);
          self.image(image, has_keyboard)
        }
      });
      div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_end()
        .map(|line| aligned(line, align))
        .children(words)
    });
    div().w_full().children(lines).into_any_element()
  }

  /// An image, at least as tall as a line, so that a small one is in the middle of its text.
  fn image(&mut self, image: &Image, has_keyboard: bool) -> AnyElement {
    let colors = self.style.colors;
    let (width, height) = (image.width as f32, image.height as f32);
    self.texts += 1;
    let picture = div()
      .id(("document-image", self.texts))
      .relative()
      .w(px(width))
      .max_w_full()
      .aspect_ratio(width / height)
      .child(
        img(image.path.clone())
          .absolute()
          .top_0()
          .left_0()
          .size_full()
          .object_fit(ObjectFit::Contain),
      )
      .when(has_keyboard, |picture| {
        picture.child(
          div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(px(RADIUS_SM))
            .border_2()
            .border_color(colors.text_link),
        )
      })
      .when_some(image.link.clone(), |picture, link| {
        let on_link = Rc::clone(&self.style.on_link);
        picture
          .cursor_pointer()
          .hover(|picture| picture.opacity(LINK_HOVER_OPACITY))
          .on_click(move |_, window, cx| on_link(&link, window, cx))
      });
    div()
      .max_w_full()
      .min_h(px(self.text_size * LINE_HEIGHT))
      .flex()
      .items_center()
      .child(picture)
      .into_any_element()
  }

  /// Text drawn as one, with the link at `focused` showing that it has the keyboard.
  fn run(&mut self, rich: &RichText, focused: Option<Range<usize>>) -> AnyElement {
    let colors = self.style.colors;
    let links = text_links(rich);
    let background = |range: &Range<usize>, mark: &TextMark| match &focused {
      Some(focused) if focused.start <= range.start && range.end <= focused.end => {
        Some(colors.selection)
      }
      _ => mark.code.then_some(colors.surface_active),
    };
    let highlights = rich.marks.iter().map(|(range, mark)| {
      let highlight = HighlightStyle {
        color: mark.link.is_some().then_some(colors.text_link),
        font_weight: mark.bold.then_some(FontWeight::SEMIBOLD),
        font_style: mark.italic.then_some(FontStyle::Italic),
        background_color: background(range, mark),
        underline: mark.link.is_some().then(|| UnderlineStyle {
          thickness: px(1.0),
          color: Some(colors.text_link),
          wavy: false,
        }),
        strikethrough: mark.struck.then(|| StrikethroughStyle {
          thickness: px(1.0),
          color: None,
        }),
        fade_out: None,
      };
      (range.clone(), highlight)
    });
    let code = rich
      .marks
      .iter()
      .filter(|(_, mark)| mark.code)
      .map(|(range, _)| (range.clone(), self.style.code_font.clone()));
    let text = StyledText::new(rich.text.clone())
      .with_highlights(highlights)
      .with_font_family_overrides(code);
    let (places, links): (Vec<_>, Vec<_>) = links
      .into_iter()
      .map(|link| (link.range, link.target))
      .unzip();
    let text = if links.is_empty() {
      text.into_any_element()
    } else {
      let on_link = Rc::clone(&self.style.on_link);
      self.texts += 1;
      InteractiveText::new(("document-text", self.texts), text)
        .on_click(places, move |index, window, cx| {
          on_link(&links[index], window, cx);
        })
        .into_any_element()
    };
    div().min_w_0().child(text).into_any_element()
  }
}

/// What a line of a text is made of.
#[derive(Debug, PartialEq, Eq)]
enum Word {
  /// A word, with the space after it.
  Text(Range<usize>),
  /// An image, by its place among those of the text.
  Image(usize),
}

/// The words and images of each line of a text. Code and links are not split, as the background they
/// can have would show a seam.
fn words(rich: &RichText) -> Vec<Vec<Word>> {
  let is_whole = |at: usize| {
    let next = rich.marks.partition_point(|(range, _)| range.end <= at);
    let mark = rich.marks.get(next).filter(|(range, _)| range.start <= at);
    mark.is_some_and(|(_, mark)| mark.code || mark.link.is_some())
  };
  let mut images = rich.images.iter().map(|(at, _)| *at).enumerate().peekable();
  let mut lines = Vec::new();
  let mut line = Vec::new();
  let mut start = 0;
  let ends = std::iter::once((rich.text.len(), '\n'));
  for (at, letter) in rich.text.char_indices().chain(ends) {
    while let Some((image, _)) = images.next_if(|(_, place)| *place <= at) {
      if start < at {
        line.push(Word::Text(start..at));
        start = at;
      }
      line.push(Word::Image(image));
    }
    if letter == '\n' {
      // An empty line is as tall as the others.
      if start < at || line.is_empty() {
        line.push(Word::Text(start..at));
      }
      lines.push(std::mem::take(&mut line));
      start = at + 1;
    } else if letter == ' ' && !is_whole(at) {
      line.push(Word::Text(start..at + 1));
      start = at + 1;
    }
  }
  lines
}

/// Puts what is in `line`, a row, on its side.
fn aligned(line: gpui::Div, align: Align) -> gpui::Div {
  match align {
    Align::Left => line,
    Align::Center => line.justify_center(),
    Align::Right => line.justify_end(),
  }
}

/// The room the marks of a list take, for the longest of them.
fn marker_width(letters: usize) -> f32 {
  MARKER_WIDTH.max(letters as f32 * MARKER_LETTER)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn plain(text: &str) -> RichText {
    RichText {
      text: text.to_string().into(),
      ..RichText::default()
    }
  }

  fn image(link: Option<&str>) -> Image {
    Image {
      path: "a.png".into(),
      width: 16,
      height: 16,
      link: link.map(|link| link.to_string().into()),
    }
  }

  #[test]
  fn a_long_column_gets_more_room_and_keeps_it_in_every_piece() {
    let row = |cells: [&str; 3]| cells.map(plain).to_vec();
    let long = "x".repeat(500);
    let rows = vec![
      row(["a", "name", "notes"]),
      row(["b", "twelve chars", &long]),
    ];
    let table = Table::new(&[Align::Left; 3], rows);
    let widths: Vec<f32> = table.widths().collect();
    assert!((widths.iter().sum::<f32>() - 1.0).abs() < 0.001);
    assert!(widths[0] < widths[1] && widths[1] < widths[2]);
    assert!(widths[0] > 0.05);
    let pieces = table.split();
    assert_eq!(pieces.len(), 2);
    for piece in &pieces {
      assert_eq!(piece.widths().collect::<Vec<_>>(), widths);
    }
    assert!(pieces[0].starts && !pieces[0].ends && !pieces[1].starts && pieces[1].ends);
  }

  #[test]
  fn links_to_the_same_place_keep_their_own_images() {
    let link = TextMark {
      link: Some("a".into()),
      ..TextMark::default()
    };
    let text = RichText {
      marks: vec![(0..4, link)],
      images: vec![(4, image(Some("b"))), (4, image(Some("a")))],
      ..plain("text")
    };
    let images: Vec<_> = text_links(&text)
      .into_iter()
      .map(|link| link.images)
      .collect();
    assert_eq!(images, [0..0, 0..1, 1..2]);
  }

  #[test]
  fn a_part_has_only_the_marks_it_touches() {
    let bold = TextMark {
      bold: true,
      ..TextMark::default()
    };
    let text = RichText {
      marks: vec![
        (0..2, bold.clone()),
        (3..6, bold.clone()),
        (7..9, bold.clone()),
      ],
      ..plain("ab cde fg")
    };
    assert_eq!(text.part(4..7).marks, [(0..2, bold)]);
    assert_eq!(text.part(2..3).marks, []);
  }

  #[test]
  fn an_image_keeps_its_place_and_its_link() {
    let text = RichText {
      images: vec![
        (3, image(None)),
        (6, image(Some("a"))),
        (6, image(Some("b"))),
      ],
      ..plain("go  to")
    };
    use Word::{Image, Text};
    assert_eq!(
      words(&text),
      [[
        Text(0..3),
        Image(0),
        Text(3..4),
        Text(4..6),
        Image(1),
        Image(2)
      ]]
    );
    let links = text_links(&text);
    let targets: Vec<_> = links.iter().map(|link| link.target.as_ref()).collect();
    assert_eq!(targets, ["a", "b"]);
    assert_eq!(
      (links[0].images.clone(), links[1].images.clone()),
      (1..2, 2..3)
    );
    let alone = RichText {
      images: vec![(0, image(None))],
      ..plain("")
    };
    assert_eq!(words(&alone), [[Image(0)]]);
  }

  #[test]
  fn links_are_counted_in_reading_order_and_whole() {
    let link = |range, code, to: &str| {
      let mark = TextMark {
        code,
        link: Some(to.to_string().into()),
        ..TextMark::default()
      };
      (range, mark)
    };
    let text = RichText {
      text: "one two three".into(),
      marks: vec![
        link(0..1, false, "a"),
        link(1..3, true, "a"),
        link(4..7, false, "a"),
        link(7..8, false, "b"),
      ],
      ..RichText::default()
    };
    let item = ListItem {
      marker: Marker::Bullet,
      blocks: vec![Block::Paragraph(text.clone())],
    };
    assert_eq!(text_links(&text).len(), 3);
    let part = text.part(2..5);
    assert_eq!(part.text, "e t");
    assert_eq!(part.marks, [link(0..1, true, "a"), link(2..3, false, "a")]);
    let list = Block::List(List::new(vec![item.clone(), item]));
    assert_eq!(links(&list), ["a", "a", "b", "a", "a", "b"]);
  }

  #[test]
  fn a_line_is_split_in_words_but_not_inside_code() {
    let code = TextMark {
      code: true,
      ..TextMark::default()
    };
    let text = RichText {
      marks: vec![(2..5, code)],
      ..plain("a b c d\n\né")
    };
    use Word::Text;
    assert_eq!(
      words(&text),
      [
        vec![Text(0..2), Text(2..6), Text(6..7)],
        vec![Text(8..8)],
        vec![Text(9..11)],
      ]
    );
  }
}
