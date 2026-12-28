use std::{format, string::String, vec, vec::Vec};

use morandi_proto::{
  coerce::{Input, InputKind},
  json::{DEFAULT_MAX_DEPTH, read},
};

use super::{Given, Variable, Variables};
use crate::Utf8Bytes;

/// What the coercion sees of `input`, as JSON: each number by the digits that it is given.
fn seen(input: &impl Input) -> String {
  match input.kind() {
    InputKind::Null => "null".to_owned(),
    InputKind::Bool => input.as_bool().unwrap().to_string(),
    InputKind::Number => input.as_number().unwrap().to_owned(),
    InputKind::String => format!("{:?}", input.as_str().unwrap()),
    InputKind::List => {
      let items = input.elements().unwrap().map(|item| seen(&item));
      format!("[{}]", items.collect::<Vec<_>>().join(","))
    }
    InputKind::Object => {
      let members = input.members().unwrap();
      let members = members.map(|(name, value)| format!("{name:?}:{}", seen(&value)));
      format!("{{{}}}", members.collect::<Vec<_>>().join(","))
    }
    other => panic!("{other:?}"),
  }
}

#[test]
fn a_value_is_read_as_its_json_is() {
  let within = Variable::object([("min", 3.into()), ("of", "tea".into())]);
  let whole = Variable::object([("within", within.clone())]);
  let rows: Vec<(Variable, &str)> = vec![
    (true.into(), "true"),
    (0.into(), "0"),
    (i8::MIN.into(), "-128"),
    (i16::MIN.into(), "-32768"),
    (i32::MIN.into(), "-2147483648"),
    (i64::MIN.into(), "-9223372036854775808"),
    (isize::from(7i8).into(), "7"),
    (u8::MAX.into(), "255"),
    (u16::MAX.into(), "65535"),
    (u32::MAX.into(), "4294967295"),
    (u64::MAX.into(), "18446744073709551615"),
    (usize::from(7u8).into(), "7"),
    // The shortest digits that give the same number again.
    (1.5.into(), "1.5e0"),
    (3.0.into(), "3e0"),
    (0.1.into(), "1e-1"),
    (f64::MAX.into(), "1.7976931348623157e308"),
    ((-f64::MIN_POSITIVE).into(), "-2.2250738585072014e-308"),
    ("tea".into(), r#""tea""#),
    (String::from("a\"b").into(), r#""a\"b""#),
    (Utf8Bytes::from("tea").into(), r#""tea""#),
    (Some(3).into(), "3"),
    (None::<i32>.into(), "null"),
    (Variable::NULL, "null"),
    (["a", "b"].into(), r#"["a","b"]"#),
    (vec![Some(1), None].into(), "[1,null]"),
    (Vec::<Variable>::new().into(), "[]"),
    (vec![[1, 2], [3, 4]].into(), "[[1,2],[3,4]]"),
    (within, r#"{"min":3,"of":"tea"}"#),
    (whole, r#"{"within":{"min":3,"of":"tea"}}"#),
  ];
  for (value, expected) in rows {
    assert_eq!(seen(&Given::One(&value)), expected);
    // It is JSON, and JSON is seen as it is written.
    let tape = read(expected, DEFAULT_MAX_DEPTH).unwrap();
    assert_eq!(seen(&Given::Json(tape.root())), expected);
  }
}

/// All variables are one object: those given by name, and then those of the JSON that are new.
#[test]
fn what_is_given_by_name_goes_first() {
  let mut variables = Variables::new();
  assert_eq!(seen(&variables.given().unwrap()), "{}");
  variables.give("id", 1.into());
  variables.give("first", 3.into());
  variables.give("id", "tea".into());
  variables.read(r#"{"last": 9, "first": null, "within": {"first": 4}}"#);
  assert_eq!(
    seen(&variables.given().unwrap()),
    r#"{"id":"tea","first":3,"last":9,"within":{"first":4}}"#
  );
  assert_eq!(variables.names().collect::<Vec<_>>(), ["id", "first"]);
  variables.read("null");
  assert_eq!(
    seen(&variables.given().unwrap()),
    r#"{"id":"tea","first":3}"#
  );
  // The coercion refuses it, as it is no object.
  variables.read("[1]");
  assert_eq!(variables.given().unwrap().kind(), InputKind::List);
}
