//! The little HTML that people write inside Markdown, split into its tags and the text between
//! them. It checks nothing: what is wrong or unknown is for the caller to skip.

use pulldown_cmark::{Event, Parser};

/// The most letters a character's name has, with room to spare.
const LONGEST_NAME: usize = 40;

/// A part of a piece of HTML.
#[derive(Debug, PartialEq)]
pub(crate) enum Piece<'a> {
  Text(&'a str),
  Tag(Tag<'a>),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Tag<'a> {
  /// In lowercase.
  pub(crate) name: String,
  pub(crate) closing: bool,
  attributes: &'a str,
}

impl Tag<'_> {
  pub(crate) fn attribute(&self, wanted: &str) -> Option<String> {
    let mut rest = self.attributes;
    loop {
      rest = rest.trim_start_matches(|letter: char| letter.is_whitespace() || letter == '/');
      let end = rest
        .find(|letter: char| letter.is_whitespace() || matches!(letter, '=' | '/'))
        .unwrap_or(rest.len());
      if end == 0 {
        return None;
      }
      let name = &rest[..end];
      rest = rest[end..].trim_start();
      let mut value = "";
      if let Some(after) = rest.strip_prefix('=') {
        let after = after.trim_start();
        let quoted = ['"', '\'']
          .into_iter()
          .find_map(|quote| Some((after.strip_prefix(quote)?, quote)));
        (value, rest) = match quoted {
          Some((inner, quote)) => inner.split_once(quote).unwrap_or((inner, "")),
          None => after.split_at(after.find(char::is_whitespace).unwrap_or(after.len())),
        };
      }
      if name.eq_ignore_ascii_case(wanted) {
        return Some(unescape(value));
      }
    }
  }

  /// Whether it starts or ends a line of its own.
  pub(crate) fn is_block(&self) -> bool {
    !matches!(
      self.name.as_str(),
      "a"
        | "abbr"
        | "b"
        | "br"
        | "cite"
        | "code"
        | "del"
        | "em"
        | "font"
        | "i"
        | "img"
        | "ins"
        | "kbd"
        | "mark"
        | "picture"
        | "q"
        | "s"
        | "samp"
        | "small"
        | "source"
        | "span"
        | "strike"
        | "strong"
        | "sub"
        | "sup"
        | "tt"
        | "u"
        | "var"
    )
  }

  /// 1 to 6 for `h1` to `h6`.
  pub(crate) fn heading_level(&self) -> Option<u8> {
    let level = self.name.strip_prefix('h')?.parse().ok()?;
    (1..=6).contains(&level).then_some(level)
  }
}

/// Splits `html`, leaving out its comments, scripts and styles.
pub(crate) fn pieces(html: &str) -> Vec<Piece<'_>> {
  let mut pieces = Vec::new();
  let mut rest = html;
  while let Some(start) = tag_start(rest) {
    if start > 0 {
      pieces.push(Piece::Text(&rest[..start]));
    }
    rest = &rest[start..];
    if rest.starts_with("<!--") {
      rest = rest.split_once("-->").map_or("", |(_, after)| after);
      continue;
    }
    let end = tag_end(rest);
    let inside = &rest[1..end];
    rest = rest.get(end + 1..).unwrap_or("");
    let (inside, closing) = match inside.strip_prefix('/') {
      Some(inside) => (inside, true),
      None => (inside, false),
    };
    let name_end = inside
      .find(|letter: char| !letter.is_ascii_alphanumeric() && letter != '-')
      .unwrap_or(inside.len());
    let name = inside[..name_end].to_ascii_lowercase();
    // A `<!DOCTYPE>` or a `<?xml?>`.
    if name.is_empty() {
      continue;
    }
    if !closing && matches!(name.as_str(), "script" | "style") {
      let close = format!("</{name}");
      rest = rest
        .match_indices("</")
        .map(|(at, _)| &rest[at..])
        .find(|end| {
          let name = end.get(..close.len());
          name.is_some_and(|name| name.eq_ignore_ascii_case(&close))
        })
        .unwrap_or("");
    }
    pieces.push(Piece::Tag(Tag {
      name,
      closing,
      attributes: &inside[name_end..],
    }));
  }
  if !rest.is_empty() {
    pieces.push(Piece::Text(rest));
  }
  pieces
}

/// Where the next tag is. A `<` with a space or a number after it is text.
fn tag_start(html: &str) -> Option<usize> {
  html.match_indices('<').map(|(at, _)| at).find(|at| {
    html[at + 1..]
      .starts_with(|letter: char| letter.is_ascii_alphabetic() || matches!(letter, '/' | '!' | '?'))
  })
}

/// Where the `>` of the tag at the start of `html` is. One inside quotes is part of a value.
fn tag_end(html: &str) -> usize {
  let mut quote = None;
  for (at, letter) in html.char_indices() {
    match (quote, letter) {
      (None, '>') => return at,
      (None, '"' | '\'') => quote = Some(letter),
      (Some(open), _) if open == letter => quote = None,
      _ => {}
    }
  }
  html.len()
}

/// Puts back the characters that HTML writes as names or numbers, such as `&amp;` and `&#8212;`.
pub(crate) fn unescape(text: &str) -> String {
  let mut plain = String::with_capacity(text.len());
  let mut rest = text;
  while let Some(start) = rest.find('&') {
    plain.push_str(&rest[..start]);
    rest = &rest[start..];
    let end = rest
      .bytes()
      .skip(1)
      .take(LONGEST_NAME)
      .position(|letter| !letter.is_ascii_alphanumeric() && letter != b'#')
      .map(|end| end + 1)
      .filter(|end| rest.as_bytes()[*end] == b';');
    let taken = end.map_or(1, |end| end + 1);
    // Markdown has the same names, and its parser knows them all.
    for event in Parser::new(&rest[..taken]) {
      if let Event::Text(letters) = event {
        plain.push_str(&letters);
      }
    }
    rest = &rest[taken..];
  }
  plain.push_str(rest);
  plain
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn tags_and_text_are_told_apart() {
    let pieces = pieces("<!-- a > b -->1 < 2 <IMG alt='x > y' src=a.png/><style>p{}</style></p>");
    let shown: Vec<String> = pieces
      .iter()
      .map(|piece| match piece {
        Piece::Text(text) => text.to_string(),
        Piece::Tag(tag) if tag.closing => format!("/{}", tag.name),
        Piece::Tag(tag) => tag.name.clone(),
      })
      .collect();
    assert_eq!(shown, ["1 < 2 ", "img", "style", "/style", "/p"]);
  }

  #[test]
  fn attributes_are_found_with_any_quotes_or_none() {
    let html = "<img hidden ALT = \"a &amp; 'b'\" width=128 title='' src='c d.png'>";
    let [Piece::Tag(tag)] = &pieces(html)[..] else {
      panic!("one tag");
    };
    assert_eq!(tag.attribute("alt").as_deref(), Some("a & 'b'"));
    assert_eq!(tag.attribute("width").as_deref(), Some("128"));
    assert_eq!(tag.attribute("title").as_deref(), Some(""));
    assert_eq!(tag.attribute("src").as_deref(), Some("c d.png"));
    assert_eq!(tag.attribute("height"), None);
  }

  #[test]
  fn characters_written_as_names_or_numbers_are_put_back() {
    assert_eq!(
      unescape("a &mdash; b &#8212; &#x2192; &amp;lt; R&D & &nope; &nbsp;&lt;"),
      "a — b — → &lt; R&D & &nope; \u{a0}<"
    );
  }

  #[test]
  fn broken_html_is_read_to_its_end() {
    for html in [
      "<",
      "<a",
      "<a href",
      "<a href=",
      "<a href=\"x",
      "<!--",
      "</",
      "<é>",
      "<script>",
    ] {
      for piece in pieces(html) {
        if let Piece::Tag(tag) = piece {
          tag.attribute("none");
        }
      }
    }
  }
}
