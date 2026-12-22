import { describe, expect, test } from "bun:test";

import { capItems, capValue } from "../answer-cap";
import cases from "../../cases/answer-cap.json";

// A render as thin as a real one: one item per line, so a prefix's length is its item count.
const lines = (kept: readonly string[]) => kept.join("\n");
const said = { unit: "nodes", how: "ask with narrower words." };

describe("cutting a list to the ceiling", () => {
  test("a list that fits is the caller's own list, and an error its render throws is thrown on", () => {
    const items = ["one", "two"];
    const refused = new Error("refused");

    expect(capItems(items, lines, said).kept).toBe(items);
    expect(() => capItems(items, () => { throw refused; }, said)).toThrow(refused);
  });
});

// The cases a Rust twin of the ceiling is held to as well, so the two answer a cut in the same words.
type Piece = string | { text: string; times: number };

const joined = (pieces: readonly Piece[]): string => pieces.map((piece) => (typeof piece === "string" ? piece : piece.text.repeat(piece.times))).join("");
const renders = { lines, json: (kept: readonly string[]) => JSON.stringify(kept, null, 2) };

describe("the cases shared with the Rust ceiling", () => {
  for (const one of cases.items as { name: string; items: Piece[]; copies?: number; limit?: number; render: "lines" | "json"; unit: string; how: string; kept: number; left: number; note: string | null }[]) {
    test(one.name, () => {
      const pieces = one.items.map((piece) => joined([piece]));
      const items = Array.from({ length: one.copies ?? 1 }, () => pieces).flat();
      const capped = capItems(items, renders[one.render], { unit: one.unit, how: one.how, ...(one.limit === undefined ? {} : { limit: one.limit }) });

      expect([capped.kept.length, capped.left, capped.note]).toEqual([one.kept, one.left, one.note]);
    });
  }

  for (const one of cases.values as { name: string; text: Piece[]; limit?: number; expect: Piece[] }[]) {
    test(one.name, () => {
      expect(capValue(joined(one.text), one.limit)).toBe(joined(one.expect));
    });
  }
});
