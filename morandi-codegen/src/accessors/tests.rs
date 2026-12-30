use super::{Accessor, Accessors};

#[test]
fn a_word_names_one_family_and_a_set_holds_what_it_was_given() {
  for family in Accessor::ALL {
    assert_eq!(Accessor::from_word(family.word()), Some(family));
    let alone = Accessors::from_iter([family]);
    assert_eq!(alone.iter().collect::<Vec<_>>(), [family]);
  }
  for word in ["", "get", "into", "Set", "set ", "list"] {
    assert_eq!(Accessor::from_word(word), None, "{word}");
  }
  assert_eq!(Accessors::default().iter().next(), None);
  let all = Accessors::from_iter(Accessor::ALL);
  assert!(all.iter().eq(Accessor::ALL));
}
