//! What a value becomes that is given for a variable: what the schema makes of it.

use morandi_resolver::{
  Answers, Failure, Input, Kind, Resolver, Root, Type, Written, arguments, enumeration,
  graphql::{Program, Response, Variable},
  input, now, object,
};
use std::{
  pin::Pin,
  task::{Context, Poll, Waker},
};

use super::shop::schema;
use crate::K;

const SDL: &str = "
  type Query {
    said(
      int: Int, float: Float, id: ID, text: String, flag: Boolean, size: Size, list: [Int!]
      within: Range, when: When
    ): String
  }
  enum Size { S M }
  input Range { min: Int! = 1, of: String }
  scalar When
";

struct Clerk;

impl Resolver for Clerk {
  type Context = ();
  type Error = Failure;
}

#[derive(Clone, Copy, Debug)]
enum Size {
  Small,
  Middle,
}

enumeration!(Size = "Size" { Small = "S", Middle = "M" });

#[derive(Debug)]
struct Range {
  min: i32,
  of: Option<String>,
}

input!(Range = "Range" { min: "min", of: "of" });

/// A scalar of the schema's own, which reads all that is written for it.
#[derive(Debug)]
struct When(String);

impl<K: Kind> Input<K> for When {
  fn describe() -> Type {
    Type::Named("When")
  }

  fn read(written: &Written<K>) -> Result<Self, Failure> {
    Ok(Self(match written {
      Written::Int(value) => format!("whole {value}"),
      Written::Float(value) => format!("float {value:?}"),
      Written::List(items) => format!("list of {}", items.iter().len()),
      Written::Object(fields) => format!("object of {}", fields.iter().len()),
      other => format!("{other:?}"),
    }))
  }
}

struct Said {
  int: Option<i32>,
  float: Option<f64>,
  id: Option<String>,
  text: Option<String>,
  flag: Option<bool>,
  size: Option<Size>,
  list: Option<Vec<i32>>,
  within: Option<Range>,
  when: Option<When>,
}

arguments!(Said {
  int: "int",
  float: "float",
  id: "id",
  text: "text",
  flag: "flag",
  size: "size",
  list: "list",
  within: "within",
  when: "when"
});

impl Said {
  /// The one that was given.
  fn shown(&self) -> Option<String> {
    let int = self.int.map(|value| value.to_string());
    let float = self.float.map(|value| format!("{value:?}"));
    let flag = self.flag.map(|value| value.to_string());
    let size = self.size.map(|value| format!("{value:?}"));
    let list = self.list.as_ref().map(|value| format!("{value:?}"));
    let within = self.within.as_ref().map(|range| {
      let of = range.of.as_deref().unwrap_or("nothing");
      format!("{} of {of}", range.min)
    });
    let when = self.when.as_ref().map(|When(value)| value.clone());
    let texts = self.id.clone().or(self.text.clone());
    int
      .or(float)
      .or(flag)
      .or(size)
      .or(list)
      .or(within)
      .or(when)
      .or(texts)
  }
}

fn program() -> Program<Clerk, K> {
  let said = now(|_: &Clerk, _: &Root, said: &Said, _| Ok::<_, Failure>(said.shown()));
  let answers = [object("Query", [("said", said)])].into_iter();
  let answers = answers.collect::<Answers<Clerk, K>>();
  Program::new(answers.check(&schema(SDL)).unwrap(), Clerk)
}

fn told(program: &Program<Clerk, K>, argument: &str, ty: &str, value: Variable) -> Response {
  let document = program.prepare(&format!("query($v: {ty}) {{ said({argument}: $v) }}"));
  let mut operation = document.unwrap().call(()).with("v", value);
  let polled = Pin::new(&mut operation).poll(&mut Context::from_waker(Waker::noop()));
  match polled {
    Poll::Ready(response) => response,
    Poll::Pending => panic!("it waits for something"),
  }
}

#[test]
fn a_value_becomes_what_the_schema_makes_of_it() {
  let program = program();
  let range = |min: i32| Variable::object([("min", min.into()), ("of", "tea".into())]);
  let rows: [(&str, &str, Variable, &str); 22] = [
    ("int", "Int", 3.into(), "3"),
    ("int", "Int", 3.0.into(), "3"),
    ("float", "Float", 2.into(), "2.0"),
    ("float", "Float", 0.1.into(), "0.1"),
    ("id", "ID", 7.into(), "7"),
    ("id", "ID", 3.0.into(), "3"),
    ("id", "ID", u64::MAX.into(), "18446744073709551615"),
    ("id", "ID", "tea".into(), "tea"),
    ("text", "String", String::from("tea").into(), "tea"),
    ("flag", "Boolean", true.into(), "true"),
    ("size", "Size", "M".into(), "Middle"),
    // One value is a list where the schema wants a list.
    ("list", "[Int!]", 3.into(), "[3]"),
    ("list", "[Int!]", [1, 2].into(), "[1, 2]"),
    ("list", "[Int!]", Some(vec![1]).into(), "[1]"),
    ("within", "Range", range(3), "3 of tea"),
    // With what the schema has for a field that nobody gives.
    (
      "within",
      "Range",
      Variable::object([("of", Variable::NULL)]),
      "1 of nothing",
    ),
    ("when", "When", 5.into(), "whole 5"),
    ("when", "When", 5.0.into(), "float 5.0"),
    ("when", "When", "monday".into(), r#"Text(\"monday\")"#),
    ("when", "When", false.into(), "Bool(false)"),
    ("when", "When", [1.5].into(), "list of 1"),
    ("when", "When", range(3), "object of 2"),
  ];
  for (argument, ty, value, expected) in rows {
    let shown = format!("{argument}: {value:?}");
    assert_eq!(
      told(&program, argument, ty, value).as_str(),
      format!(r#"{{"data":{{"said":"{expected}"}}}}"#),
      "{shown}"
    );
  }
  let nothing = told(&program, "int", "Int", None::<i32>.into());
  assert_eq!(nothing.as_str(), r#"{"data":{"said":null}}"#);
}

#[test]
fn a_value_that_does_not_fit_refuses_the_request() {
  let program = program();
  let double = Variable::object([("min", 1.into()), ("min", 2.into())]);
  let rows: [(&str, &str, Variable, &str); 12] = [
    (
      "int",
      "Int",
      2_147_483_648_i64.into(),
      "Int cannot represent value: 2147483648.",
    ),
    (
      "int",
      "Int",
      1.5.into(),
      "Int cannot represent value: 1.5e0.",
    ),
    (
      "int",
      "Int",
      "3".into(),
      "Int cannot represent non-integer value.",
    ),
    (
      "float",
      "Float",
      f64::NAN.into(),
      "Float cannot represent non-finite value: NaN.",
    ),
    ("id", "ID", 1.5.into(), "ID cannot represent value: 1.5e0."),
    (
      "text",
      "String",
      3.into(),
      "String cannot represent a non-string value.",
    ),
    (
      "size",
      "Size",
      "XL".into(),
      r#"Value \"XL\" does not exist in \"Size\" enum."#,
    ),
    (
      "list",
      "[Int!]",
      vec![Some(1), None].into(),
      r#"Expected non-null value of type \"Int!\", found null."#,
    ),
    (
      "within",
      "Range",
      double,
      r#"Duplicate field \"min\" in input object \"Range\"."#,
    ),
    (
      "within",
      "Range",
      Variable::object([("max", 1.into())]),
      r#"Field \"max\" is not defined by type \"Range\"."#,
    ),
    (
      "when",
      "When",
      f64::INFINITY.into(),
      "a number is not finite",
    ),
    (
      "when",
      "When",
      u64::MAX.into(),
      "a whole number does not fit 64 bits with a sign",
    ),
  ];
  for (argument, ty, value, expected) in rows {
    let shown = format!("{argument}: {value:?}");
    let expected = format!(
      r#"{{"errors":[{{"message":"Variable \"$v\" got invalid value: {expected}","locations":[{{"line":1,"column":7}}]}}]}}"#
    );
    assert_eq!(
      told(&program, argument, ty, value).as_str(),
      expected,
      "{shown}"
    );
  }
}
