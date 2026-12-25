import {
  codeMarkup,
  convertMarkdown,
  foldBlocks,
  foldedMarkup,
  markdownParts,
  parseInline,
  parseMarkdown,
  plainInline,
  renderInline,
} from "../markdown";
import type { Reading } from "../markdown";
import cases from "../../cases/markdown.json";
import { holdAll } from "./shared";

// A conversion is compared as its markup, plain text and whether it is formatted, and the fold and the two
// markups made from one are each given the source they are made from.
holdAll("markdown", cases, {
  parseInline: (text: string) => parseInline(text),
  parseMarkdown,
  renderInline,
  plainInline,
  convertMarkdown: (source: string, reading?: Reading) => {
    const { markup, plain, formatted } = convertMarkdown(source, reading);

    return { markup, plain, formatted };
  },
  foldBlocks: (source: string) => foldBlocks(parseMarkdown(source)),
  foldedMarkup: (source: string) => foldedMarkup(convertMarkdown(source)),
  codeMarkup: (source: string) => codeMarkup(convertMarkdown(source)),
  markdownParts,
});
