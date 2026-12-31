//! A request and an answer, as a server has them.
#![cfg(any(feature = "std", feature = "alloc"))]

use serde::Deserialize;
use serde_json::{from_str, to_string};
use morandi_client::{Operation, OperationKind, PathSegment, Request, Response};

struct SearchQuery;

impl Operation for SearchQuery {
  type Variables = [u8; 2];
  const NAME: &'static str = "Search";
  const KIND: OperationKind = OperationKind::Query;
  const TEXT: &'static str = "query Search{a}";
}

#[test]
fn a_request_of_an_operation_has_its_text_its_name_and_its_variables() {
  let request = Request::of::<SearchQuery>(&[1, 2]);
  assert_eq!(
    to_string(&request).unwrap(),
    r#"{"query":"query Search{a}","operationName":"Search","variables":[1,2]}"#
  );
  assert_eq!(
    (request.query(), request.operation_name()),
    ("query Search{a}", Some("Search"))
  );
}

#[test]
fn a_request_of_a_text_leaves_out_what_it_is_not_given() {
  let request = Request::<()>::new("{a}");
  assert_eq!(to_string(&request).unwrap(), r#"{"query":"{a}"}"#);
  let request = Request::new("{a}")
    .with_variables(&1)
    .with_operation_name("A");
  assert_eq!(
    to_string(&request).unwrap(),
    r#"{"query":"{a}","operationName":"A","variables":1}"#
  );
}

#[test]
fn a_kind_has_graphqls_word() {
  let kinds = [
    OperationKind::Query,
    OperationKind::Mutation,
    OperationKind::Subscription,
  ];
  assert_eq!(
    kinds.map(|kind| kind.to_string()),
    ["query", "mutation", "subscription"]
  );
}

#[test]
fn an_answer_without_errors_is_its_data() {
  let answer: Response<u8> = from_str(r#"{"data":1}"#).unwrap();
  assert!(answer.was_executed());
  assert_eq!((answer.data(), answer.errors().len()), (Some(&1), 0));
  assert_eq!(answer.into_result(), Ok(1));
  let answer: Response<u8> =
    from_str(r#"{"errors":null,"data":1,"extensions":{"cost":[3]}}"#).unwrap();
  assert!(answer.was_executed());
  assert_eq!(answer.into_result().ok(), Some(1));
}

#[test]
fn an_answer_with_both_keeps_both() {
  let json = r#"{"data":1,"errors":[{"message":"no","locations":[{"line":1,"column":7}],"path":["items",0,"name"]}]}"#;
  let answer: Response<u8> = from_str(json).unwrap();
  assert!(answer.was_executed());
  let answer = answer.into_result().unwrap_err();
  let error = &answer.errors()[0];
  assert_eq!(error.to_string(), "items.0.name: no");
  assert_eq!(
    (error.locations()[0].line(), error.locations()[0].column()),
    (1, 7)
  );
  assert_eq!(error.path()[1], PathSegment::Index(0));
  assert_eq!(answer.into_data(), Some(1));
}

#[test]
fn a_request_that_failed_has_no_data() {
  for (json, executed) in [
    (r#"{"errors":[{"message":"no"}]}"#, false),
    (
      r#"{"data":null,"errors":[{"message":"no","path":null}]}"#,
      true,
    ),
  ] {
    let answer: Response<u8> = from_str(json).unwrap();
    assert_eq!(answer.was_executed(), executed, "{json}");
    assert_eq!(
      (answer.data(), answer.errors()[0].to_string()),
      (None, String::from("no"))
    );
    assert!(answer.into_result().is_err());
  }
}

#[test]
fn a_missing_data_member_is_told_from_a_null_one() {
  let before: Response<u8> =
    from_str(r#"{"errors":[{"message":"no","locations":[{"line":1,"column":2}]}]}"#).unwrap();
  let during: Response<u8> =
    from_str(r#"{"data":null,"errors":[{"message":"no","locations":[{"line":1,"column":2}]}]}"#)
      .unwrap();
  assert!(!before.was_executed());
  assert!(during.was_executed());
  assert_eq!(before.data(), None);
  assert_eq!(during.data(), None);
  assert_eq!(before.errors(), during.errors());
  assert_ne!(before, during);
}

#[test]
fn what_is_no_answer_is_an_error() {
  for json in [
    "{}",
    r#"{"message":"rate limit"}"#,
    r#"{"data":null}"#,
    r#"{"data":null,"errors":[]}"#,
  ] {
    let error = from_str::<Response<u8>>(json).unwrap_err().to_string();
    assert!(error.contains("has `data`, or `errors`"), "{json}: {error}");
  }
}

#[test]
fn extensions_are_read_where_they_are_named() {
  #[derive(Debug, PartialEq, Deserialize)]
  struct Codes {
    code: String,
  }
  let json = r#"{"errors":[{"message":"no","extensions":{"code":"A","more":1}}]}"#;
  let answer: Response<u8, Codes> = from_str(json).unwrap();
  assert_eq!(
    answer.errors()[0]
      .extensions()
      .map(|codes| codes.code.as_str()),
    Some("A")
  );
}

#[test]
fn a_list_in_place_of_an_object_is_refused() {
  for json in [
    r#"[{"errors":[{"message":"failed"}]}]"#,
    r#"{"errors":[["no"]]}"#,
    r#"{"errors":[{"message":"no","locations":[[1,7]]}]}"#,
  ] {
    let error = from_str::<Response<serde_json::Value>>(json)
      .unwrap_err()
      .to_string();
    assert!(error.contains("an object"), "{json}: {error}");
  }
}
