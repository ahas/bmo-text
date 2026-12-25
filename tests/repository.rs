//! The one list of modules the crate and the package carry, each held to its file of cases (docs/design.md,
//! 「The twins」).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The repository root, where the crate stands.
fn root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn package_manifest() -> Value {
  let manifest =
    fs::read_to_string(root().join("package/package.json")).expect("the package's manifest reads");

  serde_json::from_str(&manifest).expect("the package's manifest is JSON")
}

// The names of the files a folder holds with an extension, the extension taken off and `_` read as `-`.
fn module_names(folder: &str, extension: &str) -> Vec<String> {
  let mut names: Vec<String> = fs::read_dir(root().join(folder))
    .expect("the folder reads")
    .map(|entry| entry.expect("an entry").path())
    .filter(|path| path.extension().is_some_and(|found| found == extension))
    .map(|path| path.file_stem().expect("a name").to_string_lossy().replace('_', "-"))
    .collect();

  names.sort();
  names
}

#[test]
fn the_crate_and_the_package_carry_one_list_of_modules_each_held_to_its_cases() {
  // The crate's `js` is how it reads as JavaScript does, which the package has from its language, and `marks`
  // is the Rust services' alone.
  let crate_modules: Vec<String> = module_names("src", "rs")
    .into_iter()
    .filter(|name| name != "lib" && name != "js" && name != "marks")
    .collect();
  let mut package_modules: Vec<String> = package_manifest()["exports"]
    .as_object()
    .expect("the package's exports")
    .keys()
    .map(|key| key.trim_start_matches("./").to_owned())
    .collect();

  package_modules.sort();

  assert_eq!(crate_modules, package_modules, "the crate's modules are the package's");
  assert_eq!(module_names("cases", "json"), package_modules, "each module is held to one cases file");
}
