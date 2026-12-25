//! The lines of a source read into its blocks, each line of text laid flat.

use std::sync::LazyLock;

use regex::Regex;

use super::inline::{before, parse_inline, parse_inline_with, push_all, push_text};
use super::{Block, Document, Inline, Line, Reading};
use crate::js::{self, DOT, SPACE, chars};

pub(super) static FENCE_OPEN: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(r"^ {{0,3}}(`{{3,}}|~{{3,}})[ \t]*([^{SPACE}`]*)[^`]*$")).expect("a fence")
});
static FENCE_CLOSE: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^ {0,3}(`{3,}|~{3,})[ \t]*$").expect("a fence's close"));
static LANGUAGE_NAME: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_+#.-]{1,32}$").expect("a language's name"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(r"^ {{0,3}}#{{1,6}}(?:[ \t]+({DOT}*?))?(?:[ \t]+#+)?[ \t]*$")).expect("a heading")
});
static RULE: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r"^ {0,3}(?:-(?:[ \t]*-){2,}|\*(?:[ \t]*\*){2,}|_(?:[ \t]*_){2,})[ \t]*$").expect("a rule")
});
static TABLE_RULE: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r"^[ \t]*\|?[ \t]*:?-+:?[ \t]*(?:\|[ \t]*:?-+:?[ \t]*)*\|?[ \t]*$").expect("a table's rule")
});
static BULLET: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(&format!(r"^([ \t]*)[-*+][ \t]+({DOT}*)$")).expect("a bullet"));
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(&format!(r"^([ \t]*[0-9]{{1,3}}[.)][ \t]+)({DOT}*)$")).expect("a numbered line")
});
static QUOTE_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^ {0,3}>").expect("a quoted line"));
static QUOTE_MARKS: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"^ {0,3}(?:>[ \t]?)+").expect("quote marks"));

// The cells of a table row. A pipe is a cell border only outside a code span or a link, and unescaped.
fn table_cells(row: &str) -> Vec<String> {
  let mut body = js::trim(row);

  if let Some(rest) = body.strip_prefix('|') {
    body = rest;
  }

  if body.ends_with('|') && !body.ends_with("\\|") {
    body = &body[..body.len() - 1];
  }

  let body = chars(body);
  let mut spans = vec![];

  parse_inline(&body, Some(&mut spans));

  let mut cells = vec![];
  let mut from = 0;

  for index in 0..body.len() {
    let inside = spans.iter().any(|span| span.literal && span.start < index && index < span.end);

    if body[index] == '|' && before(&body, index) != Some(&'\\') && !inside {
      cells.push(js::text(&body[from..index]));
      from = index + 1;
    }
  }

  cells.push(js::text(&body[from..]));
  cells.iter().map(|cell| js::trim(cell).to_owned()).collect()
}

fn is_table_start(lines: &[String], at: usize) -> bool {
  let header = lines.get(at).map_or("", String::as_str);
  let rule = lines.get(at + 1).map_or("", String::as_str);

  header.contains('|') && rule.contains('|') && TABLE_RULE.is_match(rule)
}

fn table_row(row: &str, reading: Reading) -> Line {
  let mut line = vec![];

  for (index, cell) in table_cells(row).iter().enumerate() {
    if index > 0 {
      push_text(&mut line, " \u{b7} ");
    }

    push_all(&mut line, parse_inline_with(&chars(cell), None, reading));
  }

  line
}

fn prefixed(prefix: &str, rest: &str, reading: Reading) -> Line {
  let mut line = vec![Inline::Text(prefix.to_owned())];

  push_all(&mut line, parse_inline_with(&chars(rest), None, reading));
  line
}

// A line of text laid flat: a heading loses its marks, a bullet becomes •, a number stays as written. None
// is a line that is no text at all: a rule, or a heading with nothing in it.
fn flat_line(line: &str, reading: Reading) -> Option<Line> {
  if RULE.is_match(line) {
    return None;
  }

  if let Some(heading) = HEADING.captures(line) {
    let words = heading.get(1).map_or("", |words| words.as_str());

    return (!js::trim(words).is_empty()).then(|| parse_inline_with(&chars(words), None, reading));
  }

  if let Some(bullet) = BULLET.captures(line) {
    return Some(prefixed(&format!("{}\u{2022} ", &bullet[1]), &bullet[2], reading));
  }

  if let Some(numbered) = NUMBERED.captures(line) {
    return Some(prefixed(&numbered[1], &numbered[2], reading));
  }

  Some(parse_inline_with(&chars(line), None, reading))
}

pub(super) fn opener_of(found: &regex::Captures<'_>) -> String {
  found.get(1).map_or("```", |opener| opener.as_str()).to_owned()
}

// A fence's closing line for the run that opened it: the same character, at least as many of it.
pub(super) fn closes(line: &str, opener: &str) -> bool {
  FENCE_CLOSE.captures(line).is_some_and(|closing| {
    let run = &closing[1];

    run.chars().next() == opener.chars().next() && run.chars().count() >= opener.chars().count()
  })
}

fn parse_blocks(lines: &[String], quotes: bool, reading: Reading) -> Document {
  let mut document = Document::default();
  let mut current: Vec<Line> = vec![];
  // Line breaks owed before the next block: one ends the line before it, and every blank line adds one.
  let mut pending: usize = 0;
  let mut index = 0;

  fn push(document: &mut Document, pending: &mut usize, block: Block) {
    document.gaps.push(if document.blocks.is_empty() {
      String::new()
    } else {
      "\n".repeat((*pending).max(1))
    });
    document.blocks.push(block);
    *pending = 0;
  }

  let flush = |document: &mut Document, pending: &mut usize, current: &mut Vec<Line>| {
    if !current.is_empty() {
      push(document, pending, Block::Lines(std::mem::take(current)));
      *pending = 1;
    }
  };

  while index < lines.len() {
    let line = &lines[index];

    if js::trim(line).is_empty() {
      flush(&mut document, &mut pending, &mut current);
      pending += 1;
      index += 1;
      continue;
    }

    if let Some(fence) = FENCE_OPEN.captures(line) {
      flush(&mut document, &mut pending, &mut current);

      let opener = opener_of(&fence);
      let language = fence.get(2).map_or("", |language| language.as_str()).to_owned();
      let mut body: Vec<&str> = vec![];

      index += 1;

      while index < lines.len() && !closes(&lines[index], &opener) {
        body.push(&lines[index]);
        index += 1;
      }

      index += 1;

      // An empty code block is a tag around nothing, which Telegram has no use for.
      if !js::trim(&body.concat()).is_empty() {
        let language = LANGUAGE_NAME.is_match(&language).then_some(language);

        push(
          &mut document,
          &mut pending,
          Block::Pre {
            language,
            text: body.join("\n"),
          },
        );
        pending = 1;
      }

      continue;
    }

    if quotes && QUOTE_LINE.is_match(line) {
      flush(&mut document, &mut pending, &mut current);

      let mut inner = vec![];

      while index < lines.len() && QUOTE_LINE.is_match(&lines[index]) {
        inner.push(QUOTE_MARKS.replace(&lines[index], "").into_owned());
        index += 1;
      }

      let quoted = parse_blocks(&inner, false, reading);

      if !quoted.blocks.is_empty() {
        push(&mut document, &mut pending, Block::Quote(quoted));
        pending = 1;
      }

      continue;
    }

    if is_table_start(lines, index) {
      current.push(table_row(line, reading));
      index += 2;

      while index < lines.len() && lines[index].contains('|') && !js::trim(&lines[index]).is_empty() {
        current.push(table_row(&lines[index], reading));
        index += 1;
      }

      continue;
    }

    match flat_line(line, reading) {
      Some(flat) => current.push(flat),
      // A rule standing between blank lines takes one of them with it.
      None if current.is_empty() => pending = pending.saturating_sub(1),
      None => {}
    }

    index += 1;
  }

  flush(&mut document, &mut pending, &mut current);
  document
}

pub fn parse_markdown(source: &str) -> Document {
  parse_markdown_with(source, Reading::default())
}

pub fn parse_markdown_with(source: &str, reading: Reading) -> Document {
  let lines: Vec<String> = source.replace("\r\n", "\n").split('\n').map(str::to_owned).collect();

  parse_blocks(&lines, true, reading)
}
