import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { gunzipSync } from "node:zlib";

import { afterAll, expect, test } from "bun:test";

import { compiledPackages, crateList, crateOf } from "../third-party";
import type { CargoPackage, Crate } from "../third-party";

const made = mkdtempSync(join(tmpdir(), "bmo-text-crates-"));

afterAll(() => rmSync(made, { recursive: true, force: true }));

function cargoPackage(name: string, files: Record<string, string> = {}): CargoPackage {
  for (const [path, body] of Object.entries({ "Cargo.toml": "", ...files })) {
    mkdirSync(dirname(join(made, name, path)), { recursive: true });
    writeFileSync(join(made, name, path), body);
  }

  return {
    id: `registry#${name}@1.0.0`, name, version: "1.0.0", source: "registry", manifest_path: join(made, name, "Cargo.toml"),
    license: "MIT", license_file: null, authors: ["A Writer <writer at example>"], homepage: null, repository: null,
  };
}

test("only what the build compiled for the target is taken", () => {
  const packages = ["linked", "macro", "unbuilt"].map((name) => cargoPackage(name));
  const artifact = (name: string, file: string) =>
    JSON.stringify({ reason: "compiler-artifact", package_id: `registry#${name}@1.0.0`, filenames: [file] });
  const messages = [
    artifact("linked", "/t/wasm32-unknown-unknown/wasm/deps/liblinked.rlib"),
    artifact("macro", "/t/wasm/deps/libmacro.so"),
    JSON.stringify({ reason: "build-finished", success: true }),
  ].join("\n");

  expect(compiledPackages(messages, packages, "wasm32-unknown-unknown").map((one) => one.name)).toEqual(["linked"]);
});

test("a crate carries every licence file it ships and no address of its authors", () => {
  const crate = crateOf(cargoPackage("shipping", {
    LICENSE: "the licence", "src/tables/LICENSE-DATA": "the data's licence", "src/license.rs": "code", "src/lib.rs": "code",
  }));

  expect(crate.texts).toEqual([
    { title: "LICENSE", body: "the licence" },
    { title: join("src", "tables", "LICENSE-DATA"), body: "the data's licence" },
  ]);
  expect(crate.authors).toEqual(["A Writer"]);
});

test("a choice written with a slash is written as one", () => {
  expect(crateOf({ ...cargoPackage("slashed"), license: "MIT/Apache-2.0" }).licence).toBe("MIT OR Apache-2.0");
});

test("a name and version stands once", () => {
  const crate = crateOf(cargoPackage("twice"));

  expect(crateList([crate, { ...crate, version: "0.9.0" }, crate]).map((one) => one.version)).toEqual(["0.9.0", "1.0.0"]);
});

test("the build carries the crates it was made from, the standard library's among them", () => {
  const carried = gunzipSync(readFileSync(join(import.meta.dir, "..", "wasm", "third-party.json.gz"))).toString();
  const { crates } = JSON.parse(carried) as { crates: Crate[] };
  const names = crates.map((one) => one.name);

  expect(crates.find((one) => one.name === "compiler_builtins")?.texts.map((one) => one.title)).toEqual(["LICENSE.txt"]);

  expect(names).toEqual(expect.arrayContaining(["lol_html", "dlmalloc", "Rust standard library"]));
  expect(names).not.toContain("syn");
});
