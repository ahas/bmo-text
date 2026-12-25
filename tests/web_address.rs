use crate::shared;

use bmo_text::dashes::{read_dashes, read_dashes_by};
use bmo_text::js::{chars, units_of, within};
use bmo_text::web_address::*;
use serde_json::{Value, json};

use shared::text;

// A case's position, in UTF-16 units, as the index of the character it stands before.
fn character_at(text: &[char], units: &Value) -> usize {
  within(text, usize::try_from(units.as_u64().expect("an index")).expect("an index"))
}

// A position in the characters, in UTF-16 units as a case writes it.
fn units_at(text: &[char], at: usize) -> usize {
  units_of(&text[..at])
}

#[test]
fn the_shared_cases_hold() {
  shared::hold_all(
    "web-address",
    &[
      ("addressAsWritten", &|args| Value::from(address_as_written(text(&args[0])))),
      ("isWebAddress", &|args| Value::from(is_web_address(text(&args[0])))),
      ("markdownLinkAt", &|args| {
        let characters = chars(text(&args[0]));

        markdown_link_at(&characters, character_at(&characters, &args[1])).map_or(
          Value::Null,
          |link| json!({ "label": link.label, "url": link.url, "end": units_at(&characters, link.end) }),
        )
      }),
      ("bareAddressAt", &|args| {
        let characters = chars(text(&args[0]));

        bare_address_at(&characters, character_at(&characters, &args[1])).map_or(Value::Null, Value::from)
      }),
      ("gluedAfterAddress", &|args| {
        let characters = chars(text(&args[0]));

        Value::from(glued_after_address(&characters, character_at(&characters, &args[1])))
      }),
      ("webAddresses", &|args| {
        let characters = chars(text(&args[0]));

        web_addresses_in(text(&args[0]))
          .into_iter()
          .map(|found| {
            json!({
              "start": units_at(&characters, found.start),
              "end": units_at(&characters, found.end),
              "url": found.url,
              "label": found.label,
            })
          })
          .collect()
      }),
    ],
  );
}

#[test]
fn a_halfwidth_letter_ends_an_address_only_in_a_reading_that_counts_it() {
  let halfwidth = 'ﾡ'..='ￜ';
  let letter = *halfwidth.start();
  let said = &format!("see https://example.org/a{letter}\u{2014}b now");
  let counting = AddressReading::new(&[halfwidth]);
  let urls = |found: Vec<FoundAddress>| found.into_iter().map(|one| one.url).collect::<Vec<_>>();

  assert_eq!(urls(web_addresses_in(said)), [format!("https://example.org/a{letter}\u{2014}b")]);
  assert_eq!(urls(counting.web_addresses_in(said)), ["https://example.org/a"]);
  // The dash is the address's in the one reading and the sentence's in the other.
  assert_eq!(read_dashes(said, false).found, 0);
  assert_eq!(read_dashes_by(&counting, said, false).found, 1);
}
