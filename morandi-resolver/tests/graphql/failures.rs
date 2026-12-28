//! What goes wrong in a resolver, and what a client reads of it.

use std::task::Poll;

use morandi_resolver::graphql::Variable;

use super::shop::{Running, Visitor, asked, open, told, told_by};

#[test]
fn one_parent_fails_alone() {
  let (_, program) = open();
  assert_eq!(
    told(&program, r#"{ products(ids: ["a", "bad"]) { id must } }"#),
    r#"{"errors":[{"message":"nobody knows this product","locations":[{"line":1,"column":36}],"path":["products",1,"must"],"extensions":{"code":"NOT_FOUND"}}],"data":{"products":[{"id":"a","must":1},null]}}"#
  );
}

/// What was written for a level cannot be read, so there is no call, and each parent has the error.
/// The document is valid: the variable has a default, which the request takes away.
#[test]
fn an_argument_that_cannot_be_read_fails_for_each_parent() {
  let (shop, program) = open();
  let query = r#"query($id: ID = "c") { products(ids: ["a", "b"]) { among(ids: [$id]) } }"#;
  let call = || asked(&program, query);
  assert_eq!(
    told_by(call()),
    r#"{"data":{"products":[{"among":1},{"among":1}]}}"#
  );
  assert_eq!(shop.calls(), ["products of 2", "among 1 for a, b"]);
  assert_eq!(
    told_by(call().with("id", Variable::NULL)),
    r#"{"errors":[{"message":"`ids`: Variable \"$id\" of non-null type \"ID!\" must not be null.","locations":[{"line":1,"column":52}],"path":["products",0,"among"]},{"message":"`ids`: Variable \"$id\" of non-null type \"ID!\" must not be null.","locations":[{"line":1,"column":52}],"path":["products",1,"among"]}],"data":{"products":[{"among":null},{"among":null}]}}"#
  );
  assert_eq!(shop.calls(), ["products of 2"]);
}

/// The error of a call is that of each parent. Its cause is told once, and to the shop alone.
#[test]
fn a_call_that_fails_says_nothing_of_its_cause() {
  let (shop, program) = open();
  let answer = told(&program, r#"{ products(ids: ["a", "torn"]) { stock id } }"#);
  assert_eq!(
    answer,
    r#"{"errors":[{"message":"internal error","locations":[{"line":1,"column":34}],"path":["products",0,"stock"]},{"message":"internal error","locations":[{"line":1,"column":34}],"path":["products",1,"stock"]}],"data":{"products":[{"stock":null,"id":"a"},{"stock":null,"id":"torn"}]}}"#
  );
  assert_eq!(shop.calls(), ["products of 2", "stock of a, torn"]);
  assert_eq!(
    shop.book().reports,
    ["Product.stock: the disk at /var/shop is gone"]
  );
}

#[test]
fn a_panic_is_an_internal_error_of_its_field() {
  let (shop, program) = open();
  // In a level, at once, and where a view begins.
  assert_eq!(
    told(&program, r#"{ products(ids: ["a", "bomb"]) { stock id } }"#),
    r#"{"errors":[{"message":"internal error","locations":[{"line":1,"column":34}],"path":["products",0,"stock"]},{"message":"internal error","locations":[{"line":1,"column":34}],"path":["products",1,"stock"]}],"data":{"products":[{"stock":null,"id":"a"},{"stock":null,"id":"bomb"}]}}"#
  );
  assert_eq!(
    told(&program, r#"{ products(ids: ["a", "bomb"]) { picture } }"#),
    r#"{"errors":[{"message":"internal error","locations":[{"line":1,"column":34}],"path":["products",1,"picture"]}],"data":{"products":[{"picture":"/a/64"},null]}}"#
  );
  let slow = program.prepare("{ slow }").unwrap();
  assert_eq!(
    told_by(slow.call(Visitor::named("a panic"))),
    r#"{"errors":[{"message":"internal error","locations":[{"line":1,"column":3}],"path":["slow"]}],"data":{"slow":null}}"#
  );
  assert!(shop.book().reports.is_empty());
}

/// A call is dropped in the middle of its operation, and panics there. The operation goes on.
#[test]
fn a_call_that_panics_as_it_is_dropped_ends_alone() {
  let (shop, program) = open();
  for door in ["slow", "must", "fuse"] {
    shop.shut(door);
  }
  let query = r#"{ slow whole(ids: ["bad"]) { must fuse } }"#;
  let mut running = Running::new(asked(&program, query));
  assert!(running.poll().is_pending());
  shop.open("must");
  assert!(running.poll().is_pending());
  assert_eq!(shop.book().dropped, ["fuse"]);
  shop.open("slow");
  let Poll::Ready(response) = running.poll() else {
    panic!("it waits for something");
  };
  assert_eq!(
    response.as_str(),
    r#"{"errors":[{"message":"nobody knows this product","locations":[{"line":1,"column":30}],"path":["whole",0,"must"],"extensions":{"code":"NOT_FOUND"}}],"data":{"slow":1,"whole":null}}"#
  );
}

/// What a resolver made is dropped by the machine that runs the operation. A panic there ends the
/// operation, whose response says so.
#[test]
fn a_row_that_panics_as_it_is_dropped_ends_its_operation() {
  let (_, program) = open();
  assert_eq!(
    told(&program, "{ relic { id } slow }"),
    r#"{"errors":[{"message":"internal error"}],"data":null}"#
  );
  // The program runs on.
  assert_eq!(told(&program, "{ slow }"), r#"{"data":{"slow":1}}"#);
}
