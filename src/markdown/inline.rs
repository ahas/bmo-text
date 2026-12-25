//! One line of markdown read into its pieces.

use std::sync::LazyLock;

use regex::Regex;

use super::{Inline, Pair, Reading, Span};
use crate::format::{is_linkable, is_person_address};
use crate::js::{self, SPACE, chars, is_space};
use crate::web_address::{bare_address_at, glued_after_address, markdown_link_at};

// The characters a backslash takes the meaning away from; any other backslash is a character of the text.
fn escapable(character: Option<&char>) -> bool {
  matches!(character, Some('`' | '*' | '~' | '|' | '[' | ']' | '\\'))
}

// What may not stand glued to the outside of a pair: a letter, a digit, an underscore or a slash makes the
// marker part of a word or a path.
fn glued_outside(character: Option<&char>) -> bool {
  matches!(character, Some('A'..='Z' | 'a'..='z' | '0'..='9' | '_' | '/'))
}

const PAIRS: [(&str, Pair); 4] =
  [("**", Pair::Bold), ("~~", Pair::Strike), ("||", Pair::Spoiler), ("*", Pair::Italic)];

pub(super) fn before(text: &[char], at: usize) -> Option<&char> {
  at.checked_sub(1).and_then(|at| text.get(at))
}

fn starts_with(text: &[char], at: usize, marker: &str) -> bool {
  let marker = chars(marker);

  text.len() >= at + marker.len() && text[at..at + marker.len()] == *marker
}

fn backtick_run(text: &[char], at: usize) -> usize {
  text[at..].iter().take_while(|character| **character == '`').count()
}

// Where the code span opening at `at` closes: a run of exactly as many backticks.
fn code_close(text: &[char], at: usize, run: usize) -> Option<usize> {
  let mut from = at + run;

  while from < text.len() {
    let next = from + text[from..].iter().position(|character| *character == '`')?;
    let length = backtick_run(text, next);

    if length == run {
      return Some(next);
    }

    from = next + length;
  }

  None
}

fn opens_pair(text: &[char], at: usize, marker: &str) -> bool {
  let character = marker.chars().next();
  let length = marker.chars().count();
  let ahead = before(text, at);
  let after = text.get(at + length);

  starts_with(text, at, marker)
    && !glued_outside(ahead)
    && ahead != character.as_ref()
    && after.is_some_and(|after| !is_space(*after))
    && after != character.as_ref()
}

fn closes_pair(text: &[char], at: usize, marker: &str) -> bool {
  let character = marker.chars().next();
  let length = marker.chars().count();
  let ahead = before(text, at);
  let after = text.get(at + length);

  starts_with(text, at, marker)
    && ahead.is_some_and(|ahead| !is_space(*ahead))
    && ahead != character.as_ref()
    && !glued_outside(after)
    && after != character.as_ref()
}

// Where the pair opening at `at` closes, looking past code spans and escapes, which hold no markers.
fn pair_close(text: &[char], at: usize, marker: &str) -> Option<usize> {
  let mut index = at + marker.chars().count() + 1;

  while index < text.len() {
    if text[index] == '\\' && escapable(text.get(index + 1)) {
      index += 2;
      continue;
    }

    if text[index] == '`' {
      let run = backtick_run(text, index);

      index = code_close(text, index, run).map_or(index + run, |close| close + run);
      continue;
    }

    if closes_pair(text, index, marker) {
      return Some(index);
    }

    index += 1;
  }

  None
}

static AUTOLINK: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(&format!(r"(?i)^<(https?://[^{SPACE}<>]+)>")).expect("an autolink"));

pub(super) fn push_text(nodes: &mut Vec<Inline>, text: &str) {
  if text.is_empty() {
    return;
  }

  if let Some(Inline::Text(last)) = nodes.last_mut() {
    last.push_str(text);
  } else {
    nodes.push(Inline::Text(text.to_owned()));
  }
}

// Nodes put after others, words joining the words before them.
pub(super) fn push_all(nodes: &mut Vec<Inline>, more: Vec<Inline>) {
  for node in more {
    match node {
      Inline::Text(text) => push_text(nodes, &text),
      node => nodes.push(node),
    }
  }
}

/// One line of markdown as inline nodes; nothing crosses a line break. `spans`, where given, collects where
/// each construct of the line stood.
pub fn parse_inline(text: &[char], spans: Option<&mut Vec<Span>>) -> Vec<Inline> {
  parse_inline_with(text, spans, Reading::default())
}

pub fn parse_inline_with(
  text: &[char],
  mut spans: Option<&mut Vec<Span>>,
  reading: Reading,
) -> Vec<Inline> {
  let mut nodes = vec![];
  let mut index = 0;
  let mut stood = |start: usize, end: usize, literal: bool| {
    if let Some(spans) = spans.as_deref_mut() {
      spans.push(Span {
        start,
        end,
        literal,
      });
    }
  };

  while index < text.len() {
    let character = text[index];

    if character == '\\' && escapable(text.get(index + 1)) {
      push_text(&mut nodes, &text[index + 1].to_string());
      index += 2;
      continue;
    }

    if character == '`' {
      let run = backtick_run(text, index);
      let Some(close) = code_close(text, index, run) else {
        push_text(&mut nodes, &"`".repeat(run));
        index += run;
        continue;
      };
      let mut inner = &text[index + run..close];

      if inner.len() > 1
        && inner[0] == ' '
        && inner[inner.len() - 1] == ' '
        && !js::trim(&js::text(inner)).is_empty()
      {
        inner = &inner[1..inner.len() - 1];
      }

      nodes.push(Inline::Code(js::text(inner)));
      stood(index, close + run, true);
      index = close + run;
      continue;
    }

    let image = character == '!' && text.get(index + 1) == Some(&'[');

    if (character == '[' || image)
      && let Some(found) = markdown_link_at(text, if image { index + 1 } else { index })
    {
      let label = if image {
        vec![Inline::Text(found.label.clone())]
      } else {
        parse_inline_with(&chars(&found.label), None, reading)
      };
      let shown = if label.is_empty() { vec![Inline::Text(found.url.clone())] } else { label };

      if is_linkable(&found.url) || (reading.person_addresses && is_person_address(&found.url)) {
        nodes.push(Inline::Link(found.url.clone(), shown));
      } else {
        push_all(&mut nodes, shown);
        push_text(&mut nodes, &format!(" {}", found.url));
      }

      stood(index, found.end, true);
      index = found.end;
      continue;
    }

    if character == '<'
      && let Some(found) = AUTOLINK.captures(&js::text(&text[index..]))
    {
      let length = found[0].chars().count();

      push_text(&mut nodes, &found[1]);
      stood(index, index + length, true);
      index += length;
      continue;
    }

    // A bare address stays as characters for Telegram to show as a link on its own, except where the
    // sentence runs on straight after it, which Telegram would read as part of the address.
    if (character == 'h' || character == 'H')
      && let Some(url) = bare_address_at(text, index)
    {
      let length = url.chars().count();

      if glued_after_address(text, index + length) {
        nodes.push(Inline::Link(url.clone(), vec![Inline::Text(url)]));
        stood(index, index + length, true);
        index += length;
        continue;
      }
    }

    if let Some((marker, pair)) = PAIRS.iter().find(|(marker, _)| opens_pair(text, index, marker)) {
      let length = marker.chars().count();

      if let Some(close) = pair_close(text, index, marker) {
        nodes.push(Inline::Pair(*pair, parse_inline_with(&text[index + length..close], None, reading)));
        stood(index, close + length, false);
        index = close + length;
        continue;
      }
    }

    // A run of one marker character that opened nothing stays text as one piece.
    if matches!(character, '*' | '~' | '|') {
      let end = index + text[index..].iter().take_while(|one| **one == character).count();

      push_text(&mut nodes, &js::text(&text[index..end]));
      index = end;
      continue;
    }

    push_text(&mut nodes, &character.to_string());
    index += 1;
  }

  nodes
}
