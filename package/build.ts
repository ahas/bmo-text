// Makes the package's WebAssembly build into `wasm/` (docs/design.md, 「One implementation」): the crate compiled
// with its `wasm` feature alone under its `wasm` profile, its binding's glue and types written by `wasm-bindgen`, the
// module made smaller by Binaryen's `wasm-opt`, its bytes written into a JavaScript module the package
// instantiates on import, the third-party crates compiled into it with their licence texts, and the hash of the
// crate's sources the build was made from.

import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative } from "node:path";
import { gzipSync } from "node:zlib";

import { compiledPackages, crateList, crateOf, text } from "./third-party";
import type { CargoPackage, Crate } from "./third-party";

const TARGET = "wasm32-unknown-unknown";

const root = join(import.meta.dir, "..");
const out = join(import.meta.dir, "wasm");

// The file the hash of the crate's sources is kept in, beside the build made from them.
export const sourceHashFile = join(out, "sources.sha256");

// Every file under a folder, as paths from the repository's root.
function filesUnder(folder: string): string[] {
  return readdirSync(join(root, folder), { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => relative(root, join(entry.parentPath, entry.name)));
}

// What the build reads: the crate's manifest, its lockfile and its sources, in one order.
function sources(): string[] {
  return ["Cargo.toml", "Cargo.lock", ...filesUnder("src")].sort();
}

// The hash of what the build reads, each file by its path and its bytes.
export function sourceHash(): string {
  const hash = createHash("sha256");

  for (const path of sources()) {
    hash.update(`${path}\0`);
    hash.update(readFileSync(join(root, path)));
    hash.update("\0");
  }

  return hash.digest("hex");
}

function run(command: string[], cwd = root, env: Record<string, string> = {}): string {
  const done = Bun.spawnSync(command, {
    cwd, env: { ...process.env, ...env }, stdout: "pipe", stderr: "inherit", maxBuffer: 256 * 1024 * 1024,
  });

  if (done.exitCode !== 0) {
    throw new Error(`${command.join(" ")} failed with exit code ${done.exitCode}.`);
  }

  return done.stdout.toString();
}

// The standard library comes built with the toolchain, so its crates are read from the lockfile and the vendored
// sources of the `rust-src` component: what `std` and the aborting panic runtime stand on for the target. The
// crates of its own tree under the library's licence are one work, the Rust standard library; any other stands
// apart under what its manifest names.
function standardLibrary(): Crate[] {
  const sysroot = run(["rustc", "--print", "sysroot"]).trim();
  const library = join(sysroot, "lib", "rustlib", "src", "rust", "library");
  const licences = join(sysroot, "share", "doc", "rust", "licenses");

  if (!existsSync(library)) {
    throw new Error("The standard library's sources are missing: run `rustup component add rust-src`.");
  }

  // Its manifests use features only a nightly `cargo` reads, and its own config names the vendored sources.
  const cargo = (args: string[]) => run(["cargo", ...args, "--locked", "--offline"], library, { RUSTC_BOOTSTRAP: "1" });
  const manifest = join(library, "sysroot", "Cargo.toml");
  const linked = new Set(
    cargo([
      "tree", "--manifest-path", manifest, "-p", "std", "-p", "panic_abort", "--target", TARGET,
      "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}",
    ]).split("\n").map((line) => line.split(" ").slice(0, 2).join("@").replace("@v", "@")),
  );
  const packages: CargoPackage[] = JSON.parse(
    cargo(["metadata", "--manifest-path", manifest, "--format-version", "1", "--filter-platform", TARGET]),
  ).packages.filter((one: CargoPackage) => linked.has(`${one.name}@${one.version}`));
  const shared = "MIT OR Apache-2.0";
  const apart = packages.filter((one) => one.source !== null || one.license !== shared).map((one) => {
    const crate = crateOf(one);
    // A crate of the library's tree may keep its licence file one folder up.
    const above = join(one.manifest_path, "..", "..", "LICENSE.txt");

    return crate.texts.length === 0 && existsSync(above) ? { ...crate, texts: [text(above, "LICENSE.txt")] } : crate;
  });
  const mit = text(join(licences, "MIT.txt"), "LICENSE-MIT");
  const own: Crate = {
    name: "Rust standard library",
    version: run(["rustc", "--version"]).split(" ")[1]!,
    // Its Unicode tables are Unicode's (the toolchain's COPYRIGHT-library.html), which no manifest names.
    licence: `(${shared}) AND Unicode-3.0`,
    authors: ["The Rust Project contributors"],
    homepage: "https://www.rust-lang.org",
    repository: "https://github.com/rust-lang/rust",
    texts: [
      { ...mit, body: mit.body.replace("<year> <copyright holders>", "The Rust Project contributors") },
      text(join(licences, "Apache-2.0.txt"), "LICENSE-APACHE"),
      text(join(licences, "Unicode-3.0.txt"), "LICENSE-UNICODE"),
    ],
  };

  return [own, ...apart];
}

function build(): void {
  const messages = run([
    "cargo", "rustc", "--lib", "--profile", "wasm", "--target", TARGET, "--features", "wasm", "--crate-type",
    "cdylib", "--message-format", "json-render-diagnostics",
  ]);
  const metadata: { target_directory: string; packages: CargoPackage[] } = JSON.parse(
    run(["cargo", "metadata", "--format-version", "1", "--features", "wasm"]),
  );
  const compiled = compiledPackages(messages, metadata.packages, TARGET)
    .filter((one) => one.manifest_path !== join(root, "Cargo.toml"));
  const crates = crateList([...compiled.map(crateOf), ...standardLibrary()]);
  const target = metadata.target_directory;
  const made = mkdtempSync(join(tmpdir(), "bmo-text-wasm-"));

  try {
    run([
      "wasm-bindgen", join(target, TARGET, "wasm", "bmo_text.wasm"), "--out-dir", made, "--target",
      "web", "--omit-default-module-path",
    ]);
    run([
      "bun", join(import.meta.dir, "node_modules", "binaryen", "bin", "wasm-opt"), "-Oz", "--strip-debug",
      "--strip-producers", join(made, "bmo_text_bg.wasm"), "-o", join(made, "bmo_text.wasm"),
    ]);

    rmSync(out, { recursive: true, force: true });
    mkdirSync(out);
    copyFileSync(join(made, "bmo_text.js"), join(out, "bmo_text.js"));
    copyFileSync(join(made, "bmo_text.d.ts"), join(out, "bmo_text.d.ts"));

    const bytes = readFileSync(join(made, "bmo_text.wasm")).toString("base64");

    writeFileSync(join(out, "bytes.js"), `// The package's WebAssembly module, written by build.ts.\nexport const bytes = "${bytes}";\n`);
    writeFileSync(join(out, "bytes.d.ts"), "// The package's WebAssembly module, in base64.\nexport declare const bytes: string;\n");
    // Compressed, so the authors' addresses the licence texts hold are no text of this repository's.
    writeFileSync(join(out, "third-party.json.gz"), gzipSync(`${JSON.stringify({ crates }, null, 1)}\n`));
    writeFileSync(sourceHashFile, `${sourceHash()}\n`);
  } finally {
    rmSync(made, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  build();
}
