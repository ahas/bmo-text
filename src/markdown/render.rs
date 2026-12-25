//! A reading written out: its markup and its plain text.

use super::{Block, Inline, Pair};
use crate::format::{escape_attribute, escape_html, is_person_address};

// A formatting or a link around a leaf, told apart from every other by the number it was met as.
#[derive(Clone, Debug)]
struct Wrapper<'a> {
  id: usize,
  node: &'a Inline,
}

impl Wrapper<'_> {
  fn open(&self) -> String {
    match self.node {
      Inline::Link(url, _) => format!("<a href=\"{}\">", escape_attribute(url)),
      Inline::Pair(Pair::Spoiler, _) => "<tg-spoiler>".to_owned(),
      Inline::Pair(pair, _) => format!("<{}>", tag(*pair)),
      _ => String::new(),
    }
  }

  fn close(&self) -> String {
    match self.node {
      Inline::Link(..) => "</a>".to_owned(),
      Inline::Pair(Pair::Spoiler, _) => "</tg-spoiler>".to_owned(),
      Inline::Pair(pair, _) => format!("</{}>", tag(*pair)),
      _ => String::new(),
    }
  }
}

fn tag(pair: Pair) -> &'static str {
  match pair {
    Pair::Bold => "b",
    Pair::Italic => "i",
    Pair::Strike => "s",
    Pair::Spoiler => "tg-spoiler",
  }
}

// A code span inside a link keeps its letters and loses its tag, since a link may not hold one.
struct Leaf<'a> {
  code: bool,
  text: &'a str,
  wrappers: Vec<Wrapper<'a>>,
}

fn leaves<'a>(nodes: &'a [Inline], wrappers: &[Wrapper<'a>], next: &mut usize, into: &mut Vec<Leaf<'a>>) {
  for node in nodes {
    match node {
      Inline::Text(text) | Inline::Code(text) => {
        let in_link = wrappers.iter().any(|one| matches!(one.node, Inline::Link(..)));

        into.push(Leaf {
          code: matches!(node, Inline::Code(_)) && !in_link,
          text,
          wrappers: wrappers.to_vec(),
        });
      }
      Inline::Pair(_, children) | Inline::Link(_, children) => {
        let mut inner = wrappers.to_vec();

        *next += 1;
        inner.push(Wrapper { id: *next, node });
        leaves(children, &inner, next, into);
      }
    }
  }
}

/// A line's markup, built from its leaves with a stack of open tags. A code leaf closes every tag around it
/// and reopens them after, since Telegram refuses a code inside a bold; opening and closing by the stack keeps
/// every tag paired and nested.
pub fn render_inline(nodes: &[Inline]) -> String {
  let mut found = vec![];
  let mut open: Vec<Wrapper<'_>> = vec![];
  let mut out = String::new();

  leaves(nodes, &[], &mut 0, &mut found);

  for leaf in &found {
    if leaf.text.is_empty() {
      continue;
    }

    let wanted: &[Wrapper<'_>] = if leaf.code { &[] } else { &leaf.wrappers };
    let shared = open.iter().zip(wanted).take_while(|(one, other)| one.id == other.id).count();

    while open.len() > shared {
      out += &open.pop().map(|wrapper| wrapper.close()).unwrap_or_default();
    }

    for wrapper in &wanted[shared..] {
      out += &wrapper.open();
      open.push(wrapper.clone());
    }

    if leaf.code {
      out += &format!("<code>{}</code>", escape_html(leaf.text));
    } else {
      out += &escape_html(leaf.text);
    }
  }

  while let Some(wrapper) = open.pop() {
    out += &wrapper.close();
  }

  out
}

pub fn plain_inline(nodes: &[Inline]) -> String {
  nodes
    .iter()
    .map(|node| match node {
      Inline::Text(text) | Inline::Code(text) => text.clone(),
      Inline::Link(url, children) => {
        let label = plain_inline(children);

        if label == *url || is_person_address(url) { label } else { format!("{label} ({url})") }
      }
      Inline::Pair(_, children) => plain_inline(children),
    })
    .collect()
}

// `quoted` is false inside the folded part: an expandable quote cannot hold a quote, so one there stands as
// its own lines.
pub(super) fn render_block(block: &Block, quoted: bool) -> String {
  match block {
    Block::Lines(lines) => lines.iter().map(|line| render_inline(line)).collect::<Vec<_>>().join("\n"),
    Block::Pre {
      language: None,
      text,
    } => format!("<pre>{}</pre>", escape_html(text)),
    Block::Pre {
      language: Some(language),
      text,
    } => {
      format!("<pre><code class=\"language-{language}\">{}</code></pre>", escape_html(text))
    }
    Block::Quote(inner) => {
      let inner = render_blocks(&inner.blocks, &inner.gaps, true);

      if quoted { format!("<blockquote>{inner}</blockquote>") } else { inner }
    }
  }
}

fn gap(gaps: &[String], index: usize) -> &str {
  gaps.get(index).map_or("", String::as_str)
}

pub(super) fn render_blocks(blocks: &[Block], gaps: &[String], quoted: bool) -> String {
  blocks
    .iter()
    .enumerate()
    .map(|(index, block)| format!("{}{}", gap(gaps, index), render_block(block, quoted)))
    .collect()
}

pub(super) fn plain_block(block: &Block) -> String {
  match block {
    Block::Lines(lines) => lines.iter().map(|line| plain_inline(line)).collect::<Vec<_>>().join("\n"),
    Block::Pre { text, .. } => text.clone(),
    Block::Quote(inner) => plain_blocks(&inner.blocks, &inner.gaps),
  }
}

pub(super) fn plain_blocks(blocks: &[Block], gaps: &[String]) -> String {
  blocks
    .iter()
    .enumerate()
    .map(|(index, block)| format!("{}{}", gap(gaps, index), plain_block(block)))
    .collect()
}
