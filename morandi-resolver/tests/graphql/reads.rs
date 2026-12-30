//! How often the arguments of a field that is answered at once are read.

use std::{
  cell::Cell,
  pin::Pin,
  task::{Context, Poll, Waker},
};

use morandi_resolver::{
  Answers, Arguments, Failure, Fields, Member, Resolver, Root, arguments,
  graphql::{Document, Operation, Program},
  now, object, read,
};

use super::shop::schema;
use crate::K;

pub(crate) struct Clerk;

impl Resolver for Clerk {
  type Context = ();
  type Error = Failure;
}

struct Row(i32);
object!(Row = "Row");

struct Count {
  count: i32,
}
arguments!(Count { count: "count" });

thread_local! {
  static READS: Cell<usize> = const { Cell::new(0) };
}

/// How often a [`Sum`] was read on this thread since this was asked last.
pub(crate) fn reads() -> usize {
  READS.take()
}

/// One with 13 in it fails, one with 14 panics, and one with 15 panics when it is dropped.
struct Sum {
  xs: Vec<i32>,
}

impl Arguments<K> for Sum {
  fn describe() -> Vec<Member<K>> {
    vec![Member::of::<Option<Vec<i32>>>("xs")]
  }

  fn read(written: &Fields<K>) -> Result<Self, Failure> {
    READS.set(READS.get() + 1);
    let xs = written.get::<Option<Vec<i32>>>("xs")?.unwrap_or_default();
    assert!(!xs.contains(&14), "a reader");
    match xs.contains(&13) {
      true => Err(Failure::new("no thirteen").with_code("UNLUCKY")),
      false => Ok(Self { xs }),
    }
  }
}

impl Drop for Sum {
  fn drop(&mut self) {
    assert!(!self.xs.contains(&15), "a destructor");
  }
}

pub(crate) fn program() -> Program<Clerk, K> {
  let schema = schema(
    "type Query { rows(count: Int!): [Row!]! none: Row }
     type Row { at: Int! sum(xs: [Int!]): Int }",
  );
  let rows = now(|_: &Clerk, _: &Root, args: &Count, _| {
    Ok::<_, Failure>((0..args.count).map(Row).collect::<Vec<_>>())
  });
  let sum = now(|_: &Clerk, row: &Row, args: &Sum, _| {
    Ok::<_, Failure>(row.0 + args.xs.iter().sum::<i32>())
  });
  let answers = [
    object(
      "Query",
      [("rows", rows), ("none", read(|_: &Root| None::<Row>))],
    ),
    object("Row", [("at", read(|row: &Row| row.0)), ("sum", sum)]),
  ];
  let table = answers.into_iter().collect::<Answers<Clerk, K>>();
  Program::new(table.check(&schema).unwrap(), Clerk)
}

/// Polls it until it is ready. Nothing here waits for anything but its next turn.
pub(crate) fn told(operation: &mut Operation<Clerk, K>) -> (String, usize) {
  let mut cx = Context::from_waker(Waker::noop());
  for polls in 1..100 {
    if let Poll::Ready(response) = Pin::new(&mut *operation).poll(&mut cx) {
      return (response.into_string(), polls);
    }
  }
  panic!("it hangs");
}

pub(crate) fn prepared(query: &str) -> Document<Clerk, K> {
  program().prepare(query).unwrap()
}

/// What `query` answers, and how often it read a [`Sum`].
fn asked(query: &str) -> (String, usize) {
  reads();
  let (response, _) = told(&mut prepared(query).call(()));
  (response, reads())
}

#[test]
fn arguments_are_read_once_for_all_parents() {
  let (response, reads) = asked("{ rows(count: 1000) { sum(xs: [1, 2]) } }");
  assert!(response.ends_with(r#"{"sum":1001},{"sum":1002}]}}"#));
  assert_eq!(reads, 1);
}

#[test]
fn each_place_has_arguments_of_its_own() {
  let (response, reads) =
    asked("{ rows(count: 2) { a: sum(xs: [1]) b: sum(xs: [10, 20]) c: sum } }");
  assert_eq!(
    response,
    r#"{"data":{"rows":[{"a":1,"b":30,"c":0},{"a":2,"b":31,"c":1}]}}"#
  );
  assert_eq!(reads, 3);
}

/// It stands at each parent, in their order, as if each had read them.
#[test]
fn a_failure_to_read_them_is_that_of_each_parent() {
  let rows = [
    (13, "no thirteen", r#","extensions":{"code":"UNLUCKY"}"#),
    (14, "internal error", ""),
  ];
  for (x, message, rest) in rows {
    let (response, reads) = asked(&format!("{{ rows(count: 3) {{ at sum(xs: [{x}]) }} }}"));
    let error = |at: usize| {
      format!(
        r#"{{"message":"{message}","locations":[{{"line":1,"column":23}}],"path":["rows",{at},"sum"]{rest}}}"#
      )
    };
    let data = r#"{"rows":[{"at":0,"sum":null},{"at":1,"sum":null},{"at":2,"sum":null}]}"#;
    assert_eq!(
      response,
      format!(
        r#"{{"errors":[{},{},{}],"data":{data}}}"#,
        error(0),
        error(1),
        error(2)
      )
    );
    assert_eq!(reads, 1, "{x}");
  }
}

#[test]
fn arguments_that_no_parent_reaches_are_not_read() {
  for query in [
    "{ rows(count: 0) { sum(xs: [1]) } }",
    "{ none { sum(xs: [13]) } }",
    "{ rows(count: 2) { at sum(xs: [1]) @skip(if: true) } }",
  ] {
    let (response, reads) = asked(query);
    assert!(!response.contains("error"), "{response}");
    assert_eq!(reads, 0, "{query}");
  }
}

#[test]
fn two_operations_read_their_own_arguments() {
  reads();
  let document = prepared("query($xs: [Int!]) { rows(count: 2) { sum(xs: $xs) } }");
  let mut one = document.call(()).with("xs", vec![1]);
  let mut other = document.call(()).with("xs", vec![100]);
  assert_eq!(
    (told(&mut one).0, told(&mut other).0),
    (
      r#"{"data":{"rows":[{"sum":1},{"sum":2}]}}"#.to_owned(),
      r#"{"data":{"rows":[{"sum":100},{"sum":101}]}}"#.to_owned()
    )
  );
  assert_eq!(reads(), 2);
}

/// One poll answers 4,096 fields.
#[test]
fn arguments_stay_read_from_one_poll_to_the_next() {
  reads();
  let (response, polls) = told(&mut prepared("{ rows(count: 9000) { sum(xs: [1]) } }").call(()));
  assert!(response.ends_with(r#"{"sum":8999},{"sum":9000}]}}"#));
  assert_eq!((polls, reads()), (3, 1));
}

/// What is read stands until the operation ends, and so do the panics of its destructors.
#[test]
fn a_destructor_of_arguments_ends_nothing_else() {
  let query = "{ rows(count: 1) { a: sum(xs: [15]) b: sum(xs: [15]) } }";
  assert_eq!(asked(query).0, r#"{"data":{"rows":[{"a":15,"b":15}]}}"#);
}

/// One that reads nothing of what a client wrote, and takes its time all the same.
struct Hour;

impl Arguments<K> for Hour {
  fn describe() -> Vec<Member<K>> {
    Vec::new()
  }

  fn read(written: &Fields<K>) -> Result<Self, Failure> {
    READS.set(READS.get() + 1);
    written.only(&[])?;
    Ok(Self)
  }
}

/// A reader that describes nothing is a reader like others. Only `()` is none.
#[test]
fn arguments_that_describe_nothing_are_read_once_too() {
  let schema = schema("type Query { rows: [Row!]! } type Row { hour: Int! at: Int! }");
  let answers = [
    object(
      "Query",
      [(
        "rows",
        read(|_: &Root| (0..1_000).map(Row).collect::<Vec<_>>()),
      )],
    ),
    object(
      "Row",
      [
        (
          "hour",
          now(|_: &Clerk, _: &Row, _: &Hour, _| Ok::<_, Failure>(7)),
        ),
        (
          "at",
          now(|_: &Clerk, row: &Row, _: &(), _| Ok::<_, Failure>(row.0)),
        ),
      ],
    ),
  ];
  let table = answers.into_iter().collect::<Answers<Clerk, K>>();
  let program = Program::new(table.check(&schema).unwrap(), Clerk);
  let document = program.prepare("{ rows { hour again: hour at } }").unwrap();
  reads();
  let (response, _) = told(&mut document.call(()));
  assert!(response.ends_with(r#"{"hour":7,"again":7,"at":999}]}}"#));
  assert_eq!(reads(), 2);
}
