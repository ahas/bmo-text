use bmo_text::marks::fill_marks;

#[test]
fn a_named_mark_is_filled_once_and_any_other_stays() {
  let values = [("name", "{count}"), ("count", "3")];

  assert_eq!(fill_marks("{name} of {count}, {other} { {", &values), "{count} of 3, {other} { {");
  assert_eq!(fill_marks("<{name}> { a } {} {count", &values), "<{count}> { a } {} {count");
}
