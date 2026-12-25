//! An agent writes markdown and Telegram reads HTML; this is the one place the first becomes the second.
//! The markdown is read once, and the markup sent, the plain text held as its fallback and the blocks the fold
//! and the division work on all come out of that one reading, so none of them says what the others do not.
//!
//! Telegram shows a message line for line, so the reading is line-based rather than CommonMark's: a line
//! break is a line break, an indented line is text, and a heading, a list, a table or a rule — none of which
//! Telegram has a tag for — is laid flat into the text it holds. Only the tags the markup rulebook lists are
//! built, and a marker that pairs with nothing is text. No maintained markdown library reads a text that
//! way, which is why the reading is written here.

mod blocks;
mod bold;
mod division;
mod fold;
mod inline;
mod render;

use bold::limit_bold;
use render::{plain_blocks, render_blocks};

use crate::format::escape_html;

pub use blocks::parse_markdown;
pub use blocks::parse_markdown_with;
pub use division::{markdown_parts, markdown_parts_with, sent_length};
pub use fold::{code_markup, fold_blocks, folded_markup, long_enough_to_fold};
pub use inline::parse_inline;
pub use inline::parse_inline_with;
pub use render::{plain_inline, render_inline};

/// What a consumer's reading takes beyond the default. A person's own address, `tg://user?id=` and their
/// number, is a link only where `person_addresses` says so.
#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
  pub person_addresses: bool,
}

/// What a formatting pair makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
  Bold,
  Italic,
  Strike,
  Spoiler,
}

/// One piece of a line: words, a code span, a formatting pair, or a link, each holding what it wraps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
  Text(String),
  Code(String),
  Pair(Pair, Vec<Inline>),
  Link(String, Vec<Inline>),
}

pub type Line = Vec<Inline>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
  Lines(Vec<Line>),
  Pre {
    language: Option<String>,
    text: String,
  },
  Quote(Document),
}

/// A document is its blocks and, before each, the line breaks that stood between it and the one before, so
/// a message comes out spaced the way it was written. The first gap is always empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
  pub blocks: Vec<Block>,
  pub gaps: Vec<String>,
}

/// A piece of markdown read: its document, its markup, its plain text, and whether the markup says
/// anything the plain text does not.
#[derive(Clone, Debug)]
pub struct Converted {
  pub source: String,
  pub document: Document,
  pub markup: String,
  pub plain: String,
  pub formatted: bool,
}

/// Where a construct stood in the line it was read from: a code span or a link, literal to its end, or a
/// formatting pair. A cut through one would leave both halves holding a marker with nothing to pair with.
#[derive(Clone, Copy, Debug)]
pub struct Span {
  pub start: usize,
  pub end: usize,
  pub literal: bool,
}

/// Where a fold falls, decided on blocks: the opening and the closing stay open and the hidden blocks go
/// behind the quote. A code block or a quote is one block, so the fold never cuts through one.
#[derive(Clone, Debug)]
pub struct Fold {
  pub opening: Option<Block>,
  pub opening_gap: String,
  pub hidden: Vec<Block>,
  pub hidden_gaps: Vec<String>,
  pub closing: Option<Block>,
  pub closing_gap: String,
}

pub fn convert_markdown(source: &str) -> Converted {
  convert_markdown_with(source, Reading::default())
}

pub fn convert_markdown_with(source: &str, reading: Reading) -> Converted {
  let mut document = parse_markdown_with(source, reading);

  limit_bold(&mut document);

  let markup = render_blocks(&document.blocks, &document.gaps, true);
  let plain = plain_blocks(&document.blocks, &document.gaps);
  let formatted = markup != escape_html(&plain);

  Converted {
    source: source.to_owned(),
    document,
    markup,
    plain,
    formatted,
  }
}
