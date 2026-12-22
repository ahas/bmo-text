//! The one-bold rule.

use std::sync::LazyLock;

use regex::Regex;

use super::{Block, Document, Inline, Line, Pair};
use crate::js;

// A line's content once a leading bullet, number or circled number and the spaces around it are set aside.
static ITEM_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new("^[ \t]*(?:\u{2022}|[0-9]{1,3}[.)]|[\u{2460}-\u{2473}])?[ \t]*").expect("an item's prefix")
});

// Whether the bold standing at `at` of a line is the whole of it but an item's prefix.
fn is_whole_line(line: &Line, at: usize) -> bool {
  let mut others = String::new();

  for (index, node) in line.iter().enumerate() {
    match node {
      _ if index == at => {}
      Inline::Text(text) => others.push_str(text),
      _ => return false,
    }
  }

  js::trim(&ITEM_PREFIX.replace(&others, "")).is_empty()
}

fn lines_of(blocks: &[Block]) -> Vec<&Line> {
  blocks
    .iter()
    .flat_map(|block| match block {
      Block::Lines(lines) => lines.iter().collect(),
      Block::Quote(inner) => lines_of(&inner.blocks),
      Block::Pre { .. } => vec![],
    })
    .collect()
}

fn each_line_mut(blocks: &mut [Block], visit: &mut impl FnMut(&mut Line)) {
  for block in blocks {
    match block {
      Block::Lines(lines) => lines.iter_mut().for_each(&mut *visit),
      Block::Quote(inner) => each_line_mut(&mut inner.blocks, visit),
      Block::Pre { .. } => {}
    }
  }
}

// Whether each bold of some nodes is the whole of its line, in order, not looking inside a bold.
fn bolds_in(nodes: &[Inline], line: Option<&Line>, into: &mut Vec<bool>) {
  for (at, node) in nodes.iter().enumerate() {
    match node {
      Inline::Pair(Pair::Bold, _) => into.push(line.is_some_and(|line| is_whole_line(line, at))),
      Inline::Pair(_, children) | Inline::Link(_, children) => bolds_in(children, None, into),
      _ => {}
    }
  }
}

// Every bold after the first, met in order and not looking inside a bold, replaced by what it holds.
fn unbold(nodes: &mut Vec<Inline>, met: &mut usize) {
  let mut kept = Vec::with_capacity(nodes.len());

  for node in std::mem::take(nodes) {
    match node {
      Inline::Pair(Pair::Bold, children) => {
        *met += 1;

        if *met > 1 {
          kept.extend(children);
        } else {
          kept.push(Inline::Pair(Pair::Bold, children));
        }
      }
      Inline::Pair(pair, mut children) => {
        unbold(&mut children, met);
        kept.push(Inline::Pair(pair, children));
      }
      Inline::Link(url, mut children) => {
        unbold(&mut children, met);
        kept.push(Inline::Link(url, children));
      }
      node => kept.push(node),
    }
  }

  *nodes = kept;
}

// Bold is one per message, but for the item names of a list: several survive only where each is a whole
// line, and otherwise the first stands alone and the rest keep their words without the bold.
pub(super) fn limit_bold(document: &mut Document) {
  let mut bolds = vec![];

  for line in lines_of(&document.blocks) {
    bolds_in(line, Some(line), &mut bolds);
  }

  if bolds.len() <= 1 || bolds.iter().all(|whole| *whole) {
    return;
  }

  let mut met = 0;

  each_line_mut(&mut document.blocks, &mut |line| unbold(line, &mut met));
}
