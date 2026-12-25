//! The fold of a long message, and the markup a send asking no gate puts up.

use std::sync::LazyLock;

use regex::Regex;

use super::render::{plain_block, plain_blocks, plain_inline, render_block, render_blocks};
use super::{Block, Converted, Document, Fold};
use crate::format::{LONG_TEXT_LENGTH, expandable_markup, markup_fault};
use crate::js::{self, units};

const FOLD_MAX_OPENING_LENGTH: usize = 400;
const FOLD_MIN_HIDDEN_LENGTH: usize = 80;
const FOLD_MIN_HIDDEN_LINES: usize = 3;
// A last block this short is the few lines that tie the message together and never folds.
const FOLD_MAX_CLOSING_LENGTH: usize = 200;
const FOLD_MAX_CLOSING_LINES: usize = 3;
const FOLD_MIN_LINES: usize = 8;

// A sentence that ends, which a conclusion is and the last line of a list is not.
static FINISHED_SENTENCE: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new("[.!?\u{2026}][\"'\u{201d}\u{2019})\\]\u{300d}\u{300f}]?$").expect("a finished sentence")
});

fn line_count(text: &str) -> usize {
  text.split('\n').count()
}

fn is_conclusion(text: &str) -> bool {
  units(text) <= FOLD_MAX_CLOSING_LENGTH && line_count(text) <= FOLD_MAX_CLOSING_LINES
}

pub fn fold_blocks(document: &Document) -> Option<Fold> {
  let mut body = document.blocks.clone();
  let mut body_gaps = document.gaps.clone();
  let mut closing = None;
  let mut closing_gap = String::new();

  match body.last().cloned() {
    Some(last @ Block::Lines(_)) if body.len() > 1 && is_conclusion(&plain_block(&last)) => {
      closing_gap = body_gaps.last().cloned().unwrap_or_else(|| "\n\n".to_owned());
      closing = Some(last);
      body.pop();
      body_gaps.pop();
    }
    Some(Block::Lines(lines)) if lines.len() > 1 => {
      let (tail, rest) = lines.split_last().expect("more than one line");
      let tail_text = js::trim(&plain_inline(tail)).to_owned();
      let rest = Block::Lines(rest.to_vec());

      if !js::trim(&plain_block(&rest)).is_empty()
        && is_conclusion(&tail_text)
        && FINISHED_SENTENCE.is_match(&tail_text)
      {
        closing = Some(Block::Lines(vec![tail.clone()]));
        closing_gap = "\n".to_owned();
        body.pop();
        body.push(rest);
      }
    }
    _ => {}
  }

  let opening = body
    .first()
    .filter(|first| body.len() > 1 && units(&plain_block(first)) <= FOLD_MAX_OPENING_LENGTH)
    .cloned();
  let hidden: Vec<Block> = if opening.is_none() { body.clone() } else { body[1..].to_vec() };
  let skipped = if opening.is_none() { 1 } else { 2 };
  let hidden_gaps: Vec<String> =
    std::iter::once(String::new()).chain(body_gaps.iter().skip(skipped).cloned()).collect();
  let hidden_text = plain_blocks(&hidden, &hidden_gaps);

  if hidden.is_empty()
    || js::trim(&hidden_text).is_empty()
    || (units(&hidden_text) < FOLD_MIN_HIDDEN_LENGTH && line_count(&hidden_text) < FOLD_MIN_HIDDEN_LINES)
  {
    return None;
  }

  Some(Fold {
    opening,
    opening_gap: body_gaps.get(1).cloned().unwrap_or_else(|| "\n\n".to_owned()),
    hidden,
    hidden_gaps,
    closing,
    closing_gap,
  })
}

/// The message folded, or none where there is too little to hide for a fold to help.
pub fn folded_markup(converted: &Converted) -> Option<String> {
  let fold = fold_blocks(&converted.document)?;
  let opened = fold
    .opening
    .as_ref()
    .map_or_else(String::new, |opening| render_block(opening, true) + &fold.opening_gap);
  let quoted = expandable_markup(&render_blocks(&fold.hidden, &fold.hidden_gaps, false));
  let closed = fold
    .closing
    .as_ref()
    .map_or_else(String::new, |closing| fold.closing_gap.clone() + &render_block(closing, true));

  Some(opened + &quoted + &closed)
}

/// Whether a message is long enough that a fold helps.
pub fn long_enough_to_fold(converted: &Converted) -> bool {
  units(&converted.plain) > LONG_TEXT_LENGTH || line_count(&converted.plain) > FOLD_MIN_LINES
}

/// What a send that asks no gate puts up: the code's own fold where the message is long enough for one, the
/// converted markup where it carries formatting, and none — the plain text — otherwise. Markup the structure
/// check refuses is never it.
pub fn code_markup(converted: &Converted) -> Option<String> {
  let folded = if long_enough_to_fold(converted) { folded_markup(converted) } else { None };
  let chosen = folded.or_else(|| converted.formatted.then(|| converted.markup.clone()));

  chosen.filter(|chosen| markup_fault(chosen).is_none())
}
