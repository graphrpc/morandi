//! What a request asks for, and what refuses one.

use core::num::{NonZeroU32, NonZeroU64};

use morandi_resolver::graphql::{Budget, CostPolicy, Limits, json};

use super::shop::{Visitor, asked, open, told, told_by};

const TWO: &str = r#"query One { slow } query Two($id: ID!) { product(id: $id) { id } }"#;

/// It holds its program, and needs no text any more.
#[test]
fn a_document_is_asked_again_and_again() {
  let (shop, program) = open();
  let text = String::from("query($id: ID!) { product(id: $id) { id } }");
  let product = program.prepare(&text).unwrap();
  let again = product.clone();
  drop((program, text));
  for (document, who, id) in [
    (&product, "ann", "a"),
    (&again, "bob", "b"),
    (&product, "bob", "c"),
  ] {
    assert_eq!(
      told_by(document.call(Visitor::named(who)).with("id", id)),
      format!(r#"{{"data":{{"product":{{"id":"{id}"}}}}}}"#)
    );
  }
  assert_eq!(
    shop.calls(),
    [
      "product(a) for ann",
      "product(b) for bob",
      "product(c) for bob"
    ]
  );
}

/// The parser says what it finds, and the validator all that it finds.
#[test]
fn a_document_that_is_refused_says_why() {
  let (_, program) = open();
  let rows = [
    (
      "{ slow(",
      r#"{"errors":[{"message":"unclosed `(`","locations":[{"line":1,"column":7}]}]}"#,
    ),
    (
      "{ fast slow { id } }",
      r#"{"errors":[{"message":"5.3.1 Field Selections: `fast` on type `Query`","locations":[{"line":1,"column":3}]},{"message":"5.3.3 Leaf Field Selections: `slow`, expected `Int`","locations":[{"line":1,"column":8}]}]}"#,
    ),
    (
      "subscription { slow }",
      r#"{"errors":[{"message":"5.2.1.1 Operation Type Existence: <here>, no `subscription` root operation type","locations":[{"line":1,"column":1}]}]}"#,
    ),
  ];
  for (text, expected) in rows {
    let refused = program.prepare(text).unwrap_err();
    // For a person, for whoever unwraps it, and for a client.
    assert_eq!(refused.to_string(), expected);
    assert_eq!(format!("{refused:?}"), expected);
    let response = refused.into_response();
    assert_eq!((response.as_str(), response.has_errors()), (expected, true));
  }
}

#[test]
fn an_operation_is_named_and_given_variables() {
  let (_, program) = open();
  let two = program.prepare(TWO).unwrap();
  let call = || two.call(Visitor::named("ann"));
  assert_eq!(told_by(call().with_name("One")), r#"{"data":{"slow":1}}"#);
  assert_eq!(
    told_by(call().with_name("Two").with("id", 7)),
    r#"{"data":{"product":{"id":"7"}}}"#
  );
  // The last value of a name counts.
  assert_eq!(
    told_by(call().with("id", 7).with("id", "tea").with_name("Two")),
    r#"{"data":{"product":{"id":"tea"}}}"#
  );
}

/// What the machine reads itself of the variables: the condition of a directive, and the name of a
/// type.
#[test]
fn a_directive_and_introspection_read_variables() {
  let (shop, program) = open();
  let query = "query($yes: Boolean!, $name: String!) {
    slow @include(if: $yes) product(id: 1) @skip(if: $yes) { id } __type(name: $name) { name }
  }";
  let operation = asked(&program, query)
    .with("yes", true)
    .with("name", "Money");
  assert_eq!(
    told_by(operation),
    r#"{"data":{"slow":1,"__type":{"name":"Money"}}}"#
  );
  assert_eq!(shop.calls(), ["slow"]);
}

/// Whoever has JSON says so, and it is read as over HTTP.
#[test]
fn json_is_read_as_a_server_reads_it() {
  let (_, program) = open();
  let query = "query($id: ID = 5) { product(id: $id) { id } }";
  let answer = |id: &str| format!(r#"{{"data":{{"product":{{"id":"{id}"}}}}}}"#);
  let rows = [
    (r#"{"id": 7}"#, "7"),
    // A number of any size is an `ID`, by its digits.
    (
      r#"{"id": 123456789012345678901234567890}"#,
      "123456789012345678901234567890",
    ),
    // What nobody declares is passed over.
    (r#"{"first": [1, {}], "id": "tea", "id2": null}"#, "tea"),
    ("{}", "5"),
    ("null", "5"),
  ];
  for (text, id) in rows {
    let operation = asked(&program, query).with_json(text);
    assert_eq!(told_by(operation), answer(id), "{text}");
    let tape = json::read(text, json::DEFAULT_MAX_DEPTH).unwrap();
    let operation = asked(&program, query).with_json_tape(tape);
    assert_eq!(told_by(operation), answer(id), "{text}");
  }
  // What is given by name goes before it, whichever comes first.
  let text = r#"{"id": "from JSON"}"#;
  let operation = asked(&program, query).with("id", "tea").with_json(text);
  assert_eq!(told_by(operation), answer("tea"));
  let operation = asked(&program, query).with_json(text).with("id", "tea");
  assert_eq!(told_by(operation), answer("tea"));
  // The last JSON counts, and not what was wrong with one before it.
  let operation = asked(&program, query).with_json("{").with_json(text);
  assert_eq!(told_by(operation), answer("from JSON"));
}

/// A request that is refused has a response with `errors`, and no `data`: nothing was run.
#[test]
fn a_request_that_is_refused_is_answered_too() {
  let (shop, program) = open();
  let two = program.prepare(TWO).unwrap();
  let call = || two.call(Visitor::named("ann"));
  let rows = [
    // By the name of the operation.
    (
      call(),
      r#"{"errors":[{"message":"the document contains more than one operation and none was named"}]}"#,
    ),
    (
      call().with_name("Three").with("id", 7),
      r#"{"errors":[{"message":"the document contains no operation with that name"}]}"#,
    ),
    // By its variables.
    (
      call().with_name("Two"),
      r#"{"errors":[{"message":"Variable \"$id\" of required type \"ID!\" was not provided.","locations":[{"line":1,"column":30}]}]}"#,
    ),
    (
      call().with_name("Two").with("id", true),
      r#"{"errors":[{"message":"Variable \"$id\" got invalid value: ID cannot represent value; expected string or integer.","locations":[{"line":1,"column":30}]}]}"#,
    ),
    // One that the operation does not declare, though another of the document does.
    (
      call().with_name("One").with("id", 7),
      r#"{"errors":[{"message":"the operation declares no variable \"id\""}]}"#,
    ),
    (
      asked(&program, "{ slow }").with("id", 7),
      r#"{"errors":[{"message":"the operation declares no variable \"id\""}]}"#,
    ),
    (
      call().with_name("Two").with("id", 7).with("$id", 7),
      r#"{"errors":[{"message":"the operation declares no variable \"$id\""}]}"#,
    ),
    (
      call().with_name("Two").with_json("{id: 7}"),
      r#"{"errors":[{"message":"the variables are not JSON: a byte the JSON grammar does not allow here at byte 1"}]}"#,
    ),
    // JSON that is no object, whatever stands beside it.
    (
      call().with_name("Two").with("id", 7).with_json("7"),
      r#"{"errors":[{"message":"Variables must be a JSON object or null.","locations":[{"line":1,"column":20}]}]}"#,
    ),
  ];
  for (operation, expected) in rows {
    assert_eq!(told_by(operation), expected);
  }
  assert!(shop.calls().is_empty());
  assert_eq!(shop.begun(), 0);
}

/// Of the text of a document this is all that is left: the places of its errors.
#[test]
fn an_error_stands_where_the_text_has_it() {
  let (_, program) = open();
  let text = "query(\n  $id: ID!\n) {\n  product(id: $id) {\n    id must\n  }\n}";
  let product = program.prepare(text).unwrap();
  let call = || product.call(Visitor::named("ann"));
  assert_eq!(
    told_by(call().with("id", "bad")),
    r#"{"errors":[{"message":"nobody knows this product","locations":[{"line":5,"column":8}],"path":["product","must"],"extensions":{"code":"NOT_FOUND"}}],"data":{"product":null}}"#
  );
  assert_eq!(
    told_by(call()),
    r#"{"errors":[{"message":"Variable \"$id\" of required type \"ID!\" was not provided.","locations":[{"line":2,"column":3}]}]}"#
  );
}

#[test]
fn a_program_has_limits() {
  let (shop, program) = open();
  let query = "{ product(id: 1) { id } }";
  let little = Budget::default().with_validation_work(1);
  let refused = program.clone().with_budget(little).prepare(query);
  assert_eq!(
    refused.unwrap_err().to_string(),
    r#"{"errors":[{"message":"§5/work Validation Work Ceiling Exceeded: <here>, found 1","locations":[{"line":1,"column":1}]}]}"#
  );
  let one = CostPolicy::new().with_max_complexity(NonZeroU64::new(1).unwrap());
  assert_eq!(
    told(&program.clone().with_cost(one), query),
    r#"{"errors":[{"message":"estimated complexity 2 exceeds 1"}]}"#
  );
  assert!(shop.calls().is_empty());
  // This one is reached while the operation runs.
  let few = Limits::new().with_max_response_slots(NonZeroU32::new(2).unwrap());
  let document = program.prepare(query).unwrap();
  assert_eq!(
    told(&program.with_limits(few), query),
    r#"{"errors":[{"message":"Cannot complete field Query.product: the response would exceed the executor's limit of 2 positions.","locations":[{"line":1,"column":20}],"path":["product"]}],"data":{"product":null}}"#
  );
  // A document that was prepared before has the limits of then.
  assert_eq!(
    told_by(document.call(Visitor::named("ann"))),
    r#"{"data":{"product":{"id":"1"}}}"#
  );
}

#[test]
fn introspection_is_answered_without_the_shop() {
  let (shop, program) = open();
  let query = r#"{ __typename __type(name: "Money") { name fields { name } } product(id: 1) { __typename } }"#;
  assert_eq!(
    told(&program, query),
    r#"{"data":{"__typename":"Query","__type":{"name":"Money","fields":[{"name":"cents"}]},"product":{"__typename":"Product"}}}"#
  );
  assert_eq!(shop.calls(), ["product(1) for ann"]);
  assert_eq!(
    told(&program, "{ __typename }"),
    r#"{"data":{"__typename":"Query"}}"#
  );
  // Nothing was asked of the shop, so no view of its data was begun but the first.
  assert_eq!(shop.begun(), 1);
  let closed = CostPolicy::new().with_introspection(false);
  assert_eq!(
    told(
      &program.with_cost(closed),
      "{ __schema { types { name } } }"
    ),
    r#"{"errors":[{"message":"introspection is disabled"}]}"#
  );
}

/// It holds what it needs, so a runtime can take it as a task of its own.
#[test]
fn an_operation_borrows_nothing() {
  const fn taken<T: 'static>(_: &T) {}
  let (_, program) = open();
  let id = String::from("tea");
  let document = program.prepare("query($id: ID!) { product(id: $id) { id } }");
  let operation = document.as_ref().unwrap().call(Visitor::named("ann"));
  let operation = operation.with("id", id.as_str());
  drop((program, document, id));
  taken(&operation);
  assert_eq!(told_by(operation), r#"{"data":{"product":{"id":"tea"}}}"#);
}
