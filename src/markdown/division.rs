//! A long text divided into consecutive messages.

use std::sync::LazyLock;

use regex::Regex;

use super::blocks::{FENCE_OPEN, closes, opener_of};
use super::inline::parse_inline;
use super::{Reading, convert_markdown_with};
use crate::format::visible_text;
use crate::js::{self, chars, units, units_of, within};

/// How long a piece of markdown is to Telegram: the longer of what its markup shows and its plain text.
pub fn sent_length(source: &[char]) -> usize {
  sent_length_with(source, Reading::default())
}

fn sent_length_with(source: &[char], reading: Reading) -> usize {
  let converted = convert_markdown_with(&js::text(source), reading);

  units(&visible_text(&converted.markup)).max(units(&converted.plain))
}

// Whether the source up to `at` leaves a fence open, and its opening line if so.
fn open_fence(source: &[char], at: usize) -> Option<String> {
  let mut open: Option<String> = None;
  let mut marker = String::new();

  for line in js::text(&source[..at]).split('\n') {
    match &open {
      None => {
        if let Some(found) = FENCE_OPEN.captures(line) {
          open = Some(js::trim_end(line).to_owned());
          marker = opener_of(&found);
        }
      }
      Some(_) => {
        if closes(line, &marker) {
          open = None;
        }
      }
    }
  }

  open
}

// Where a part ends inside a window of so many UTF-16 units: after the last blank line, else the last line
// break, else the last space outside every construct of the first line, else the last space, else the
// window's end.
fn cut_point(text: &[char], window: usize) -> usize {
  let head = &text[..within(text, window)];

  for pause in ["\n\n", "\n"] {
    let pause = chars(pause);

    if let Some(at) = js::rfind(head, &pause, head.len()).filter(|at| *at > 0) {
      return at + pause.len();
    }
  }

  let first_line = text.iter().position(|character| *character == '\n').unwrap_or(text.len());
  let mut spans = vec![];

  parse_inline(&text[..first_line], Some(&mut spans));

  let space = [' '];
  let mut at = js::rfind(head, &space, head.len());

  while let Some(found) = at.filter(|at| *at > 0) {
    if !spans.iter().any(|span| span.start < found && found < span.end) {
      return found + 1;
    }

    at = js::rfind(head, &space, found - 1);
  }

  match js::rfind(head, &space, head.len()) {
    Some(loose) if loose > 0 => loose + 1,
    _ => head.len(),
  }
}

static FENCE_RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new("`{3,}|~{3,}").expect("a fence's run"));

/// A longer text divided into consecutive messages the way a reader pauses, each part a whole piece of
/// markdown: a code block cut in two is closed at the end of one part and opened again, with its language,
/// at the start of the next. A part is measured as Telegram will count it once converted, and cut shorter
/// where that is still too long.
pub fn markdown_parts(text: &str, limit: usize) -> Vec<String> {
  markdown_parts_with(text, limit, Reading::default())
}

pub fn markdown_parts_with(text: &str, limit: usize, reading: Reading) -> Vec<String> {
  let mut parts = vec![];
  let mut rest = chars(text);

  while !rest.is_empty() && sent_length_with(&rest, reading) > limit {
    let mut window = units_of(&rest).min(limit);
    let mut part;
    let mut next;

    loop {
      let cut = cut_point(&rest, window).max(1);
      let fence = open_fence(&rest, cut);

      part = rest[..cut].to_vec();
      next = rest[cut..].to_vec();

      if let Some(fence) = fence {
        let marker = FENCE_RUN.find(&fence).map_or("```", |found| found.as_str());

        if part.last() != Some(&'\n') {
          part.push('\n');
        }

        part.extend(marker.chars());
        next = [chars(&fence), vec!['\n'], next].concat();
      }

      if sent_length_with(&part, reading) <= limit || window <= 1 {
        break;
      }

      window = (window as f64 * 0.9).floor() as usize;
    }

    // A division that gave back as much as it took would never end, so the window is cut as it stands.
    if units_of(&next) >= units_of(&rest) {
      let cut = within(&rest, limit);

      part = rest[..cut].to_vec();
      next = rest[cut..].to_vec();
    }

    parts.push(js::text(&part));
    rest = next;
  }

  if !rest.is_empty() || parts.is_empty() {
    parts.push(js::text(&rest));
  }

  parts
}
