// The third-party crates compiled into the package's WebAssembly, each with its licence texts, read from what the
// build compiled (docs/design.md, 「One implementation」).

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";

export interface Text {
  title: string;
  body: string;
}

export interface Crate {
  name: string;
  version: string;
  licence: string | null;
  authors: string[];
  homepage: string | null;
  repository: string | null;
  texts: Text[];
}

// The fields of a package `cargo metadata` answers that are read here.
export interface CargoPackage {
  id: string;
  name: string;
  version: string;
  source: string | null;
  manifest_path: string;
  license: string | null;
  license_file: string | null;
  authors: string[];
  homepage: string | null;
  repository: string | null;
}

const TEXT_FILE = /^(licen[cs]e|copying|notice|copyright|unlicense|third[-_ ]?party)/i;
const TEXT_FOLDER = /^licen[cs]es$/i;
const SOURCE_FILE = /\.(rs|py|sh)$/i;

// The packages whose library the build compiled for the target, from the messages `cargo` writes with
// `--message-format=json`. A procedural macro or a build script is compiled for the host and lands elsewhere.
export function compiledPackages(messages: string, packages: CargoPackage[], target: string): CargoPackage[] {
  const compiled = new Set<string>();

  for (const line of messages.split("\n")) {
    if (!line.startsWith("{")) continue;

    const message: { reason: string; package_id?: string; filenames?: string[] } = JSON.parse(line);

    if (message.reason !== "compiler-artifact" || message.package_id === undefined) continue;
    if (message.filenames?.some((file) => file.split(sep).includes(target))) compiled.add(message.package_id);
  }

  return packages.filter((one) => compiled.has(one.id));
}

function textPaths(folder: string, inTextFolder = false): string[] {
  return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
    const path = join(folder, entry.name);

    if (entry.isDirectory()) return textPaths(path, inTextFolder || TEXT_FOLDER.test(entry.name));

    return (inTextFolder || TEXT_FILE.test(entry.name)) && !SOURCE_FILE.test(entry.name) ? [path] : [];
  });
}

export function text(path: string, title: string): Text {
  return { title, body: readFileSync(path, "utf8").replaceAll("\r\n", "\n").trimEnd() };
}

// What a package's folder says of it: every licence and notice file it ships, at any depth.
export function crateOf(found: CargoPackage): Crate {
  const folder = join(found.manifest_path, "..");
  const named = found.license_file === null ? [] : [join(folder, found.license_file)];
  const paths = [...new Set([...textPaths(folder), ...named.filter((path) => existsSync(path))])].sort();

  return {
    name: found.name,
    version: found.version,
    // Cargo's older way of writing a choice of licences.
    licence: found.license?.replaceAll("/", " OR ") ?? null,
    authors: found.authors.map((author) => author.replace(/\s*<[^>]*>/g, "").trim()).filter(Boolean),
    homepage: found.homepage,
    repository: found.repository,
    texts: paths.map((path) => text(path, relative(folder, path))),
  };
}

// One entry to a name and version, in one order, whichever build asked for it.
export function crateList(crates: Crate[]): Crate[] {
  const byKey = new Map(crates.map((one) => [`${one.name}@${one.version}`, one]));

  return [...byKey.keys()].sort().map((key) => byKey.get(key)!);
}
