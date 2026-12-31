//! The forms of a lowered schema's JSON, each written and read back.
#![cfg(any(feature = "std", feature = "alloc"))]

#[cfg(feature = "std")]
use std::collections::{HashMap, HashSet};
use std::{
  collections::{BTreeMap, BTreeSet},
  fmt::Debug,
  num::NonZero,
};

use morandi_client::wire::{As, Asked, Entries, Members, ReadAs, Same, Text, WriteAs};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{from_str, to_string};
use vitrina::Presence;

/// Asserts that `value` is written as `json` in the form `A`, and `json` read as `value`.
fn round<A, T>(value: T, json: &str)
where
  T: Debug + PartialEq,
  A: WriteAs<T> + for<'de> ReadAs<'de, T>,
{
  let mut out = Vec::new();
  A::write(&value, &mut serde_json::Serializer::new(&mut out)).unwrap();
  assert_eq!(String::from_utf8(out).unwrap(), json);
  assert_eq!(read::<A, T>(json).unwrap(), value, "{json}");
}

fn read<A, T>(json: &str) -> Result<T, serde_json::Error>
where
  A: for<'de> ReadAs<'de, T>,
{
  A::read(&mut serde_json::Deserializer::from_str(json))
}

#[test]
fn a_wide_integer_is_a_string() {
  round::<Text, u64>(u64::MAX, r#""18446744073709551615""#);
  round::<Text, i64>(i64::MIN, r#""-9223372036854775808""#);
  round::<Text, u128>(u128::MAX, r#""340282366920938463463374607431768211455""#);
  round::<Text, i128>(i128::MIN, r#""-170141183460469231731687303715884105728""#);
  round::<Text, u64>(0, r#""0""#);
  round::<Text, NonZero<u64>>(NonZero::new(7).unwrap(), r#""7""#);
}

#[test]
fn what_is_no_integer_in_a_string_is_refused() {
  for json in [
    "7",
    "7.0",
    "null",
    r#""""#,
    r#""a""#,
    r#"" 7""#,
    r#""-1""#,
    r#""18446744073709551616""#,
  ] {
    let error = read::<Text, u64>(json).unwrap_err().to_string();
    assert!(error.contains("an integer in a string"), "{json}: {error}");
  }
  assert!(read::<Text, NonZero<u64>>(r#""0""#).is_err());
}

#[test]
fn a_string_with_an_escape_is_read_too() {
  assert_eq!(read::<Text, u64>(r#""\u0037""#).unwrap(), 7);
}

#[test]
fn a_map_is_a_list_of_its_entries() {
  let map = BTreeMap::from([(String::from("a"), 1_i64), (String::from("b"), -2)]);
  round::<Entries<Same, Text>, _>(map, r#"[{"key":"a","value":"1"},{"key":"b","value":"-2"}]"#);
  #[cfg(feature = "std")]
  round::<Entries<Text, Same>, _>(
    HashMap::from([(7_u64, true)]),
    r#"[{"key":"7","value":true}]"#,
  );
  round::<Entries<Same, Same>, BTreeMap<String, u8>>(BTreeMap::new(), "[]");
}

#[test]
fn a_map_in_a_map_and_in_lists() {
  let inner = BTreeMap::from([(1_u64, vec![Some(2_u64), None])]);
  round::<Vec<Entries<Same, Entries<Text, Vec<Option<Text>>>>>, _>(
    vec![BTreeMap::from([(String::from("a"), inner)])],
    r#"[[{"key":"a","value":[{"key":"1","value":["2",null]}]}]]"#,
  );
}

#[test]
fn an_entry_is_read_in_any_order_with_what_else_is_in_it() {
  let json = r#"[{"__typename":"StringIntEntry","value":1,"key":"a"}]"#;
  let map: BTreeMap<String, u8> = read::<Entries<Same, Same>, _>(json).unwrap();
  assert_eq!(map, BTreeMap::from([(String::from("a"), 1)]));
}

#[test]
fn a_broken_list_of_entries_is_refused() {
  for (json, says) in [
    (r#"[{"key":"a"}]"#, "missing field `value`"),
    (r#"[{"value":1}]"#, "missing field `key`"),
    (
      r#"[{"key":"a","value":1},{"key":"a","value":2}]"#,
      "one key",
    ),
    (r#"{"a":1}"#, "a list of the entries of a map"),
    (r#"[["a",1]]"#, "an object"),
  ] {
    let error = read::<Entries<Same, Same>, BTreeMap<String, u8>>(json)
      .unwrap_err()
      .to_string();
    assert!(error.contains(says), "{json}: {error}");
  }
}

#[test]
fn an_entry_with_optional_value_requires_the_value_member() {
  let missing_opt =
    read::<Entries<Same, Option<Text>>, BTreeMap<String, Option<u64>>>(r#"[{"key":"tea"}]"#)
      .unwrap_err()
      .to_string();
  assert!(
    missing_opt.contains("missing field `value`"),
    "{missing_opt}"
  );

  let missing_asked = read::<
    Entries<Same, Asked<Option<Text>>>,
    BTreeMap<String, Option<Option<u64>>>,
  >(r#"[{"key":"tea"}]"#)
  .unwrap_err()
  .to_string();
  assert!(
    missing_asked.contains("missing field `value`"),
    "{missing_asked}"
  );

  let null_opt: BTreeMap<String, Option<u64>> =
    read::<Entries<Same, Option<Text>>, _>(r#"[{"key":"tea","value":null}]"#).unwrap();
  assert_eq!(null_opt, BTreeMap::from([(String::from("tea"), None)]));

  let null_asked: BTreeMap<String, Option<Option<u64>>> =
    read::<Entries<Same, Asked<Option<Text>>>, _>(r#"[{"key":"tea","value":null}]"#).unwrap();
  assert_eq!(
    null_asked,
    BTreeMap::from([(String::from("tea"), Some(None))])
  );
}

#[test]
fn a_set_of_wide_integers_is_a_list_of_strings() {
  round::<Members<Text>, _>(BTreeSet::from([1_u64, 2]), r#"["1","2"]"#);
  #[cfg(feature = "std")]
  round::<Members<Text>, _>(HashSet::from([1_u64]), r#"["1"]"#);
  let twice: BTreeSet<u64> = read::<Members<Text>, _>(r#"["1","1"]"#).unwrap();
  assert_eq!(twice.len(), 1);
}

#[test]
fn the_wrappers_pass_the_form_on() {
  round::<Option<Text>, Option<u64>>(Some(1), r#""1""#);
  round::<Option<Text>, Option<u64>>(None, "null");
  round::<Box<Text>, Box<u64>>(Box::new(1), r#""1""#);
}

#[test]
fn a_presence_keeps_its_three_states() {
  #[derive(Debug, PartialEq, Serialize, Deserialize)]
  struct Patch {
    #[serde(
      default,
      skip_serializing_if = "::vitrina::Presence::is_absent",
      with = "As::<Presence<Text>>"
    )]
    limit: Presence<u64>,
  }
  for (json, limit) in [
    ("{}", Presence::Absent),
    (r#"{"limit":null}"#, Presence::Null),
    (r#"{"limit":"7"}"#, Presence::Value(7)),
  ] {
    let patch: Patch = from_str(json).unwrap();
    assert_eq!(patch, Patch { limit });
    assert_eq!(to_string(&patch).unwrap(), json);
  }
}

#[test]
fn a_field_that_was_not_asked_for_is_told_from_a_null() {
  #[derive(Debug, PartialEq, Serialize, Deserialize)]
  struct Review {
    #[serde(
      default,
      skip_serializing_if = "Option::is_none",
      with = "As::<Asked<Option<Same>>>"
    )]
    text: Option<Option<String>>,
    #[serde(
      default,
      skip_serializing_if = "Option::is_none",
      with = "As::<Asked<Text>>"
    )]
    likes: Option<u64>,
  }
  for (json, text, likes) in [
    ("{}", None, None),
    (r#"{"text":null}"#, Some(None), None),
    (
      r#"{"text":"good","likes":"7"}"#,
      Some(Some("good")),
      Some(7),
    ),
  ] {
    let review: Review = from_str(json).unwrap();
    let text = text.map(|text| text.map(String::from));
    assert_eq!(review, Review { text, likes });
    assert_eq!(to_string(&review).unwrap(), json);
  }
  // A field that takes no null does not take one because it may be absent.
  assert!(from_str::<Review>(r#"{"likes":null}"#).is_err());
}

#[test]
fn writing_an_unasked_none_is_an_error() {
  #[derive(Debug, Serialize, Deserialize)]
  struct ForgotSkip {
    #[serde(default, with = "As::<Asked<Option<Same>>>")]
    text: Option<Option<String>>,
  }
  let error = to_string(&ForgotSkip { text: None })
    .unwrap_err()
    .to_string();
  assert!(
    error.contains(r#"skip_serializing_if = "Option::is_none""#),
    "{error}"
  );
  assert_eq!(
    to_string(&ForgotSkip { text: Some(None) }).unwrap(),
    r#"{"text":null}"#
  );
  let mut out = Vec::new();
  let direct = Asked::<Text>::write(&None::<u64>, &mut serde_json::Serializer::new(&mut out))
    .unwrap_err()
    .to_string();
  assert!(
    direct.contains(r#"skip_serializing_if = "Option::is_none""#),
    "{direct}"
  );
}

#[test]
fn a_nullable_field_needs_its_default() {
  #[derive(Debug, Serialize, Deserialize)]
  struct Kept {
    #[serde(default, with = "As::<Option<Text>>")]
    sold: Option<u64>,
  }
  #[derive(Debug, Serialize, Deserialize)]
  struct Forgot {
    #[serde(with = "As::<Option<Text>>")]
    sold: Option<u64>,
  }
  assert_eq!(from_str::<Kept>("{}").unwrap().sold, None);
  assert!(
    from_str::<Forgot>("{}")
      .unwrap_err()
      .to_string()
      .contains("missing field `sold`")
  );
}

/// A form is generic code's to use as well.
#[test]
fn a_generic_function_names_a_form() {
  fn copy<A, T>(value: &T) -> T
  where
    A: WriteAs<T> + for<'de> ReadAs<'de, T>,
    T: DeserializeOwned,
  {
    let mut out = Vec::new();
    As::<A>::serialize(value, &mut serde_json::Serializer::new(&mut out)).unwrap();
    As::<A>::deserialize(&mut serde_json::Deserializer::from_slice(&out)).unwrap()
  }
  assert_eq!(copy::<Vec<Text>, _>(&vec![1_u64, 2]), [1, 2]);
}
