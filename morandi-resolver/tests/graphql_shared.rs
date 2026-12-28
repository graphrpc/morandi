//! What a query does over a table, in a program whose values move between threads.

/// The kind of every program here.
pub(crate) type K = morandi_resolver::Shared;

mod graphql;

/// Its futures and what its resolvers made go along.
#[test]
fn an_operation_goes_to_another_thread() {
  use graphql::shop::{Running, Shop, asked, open, told_by};
  use morandi_resolver::graphql::{Document, Program};

  const fn crosses<T: Send + Sync>() {}
  crosses::<Program<Shop>>();
  crosses::<Document<Shop>>();

  let (shop, program) = open();
  shop.shut("stock");
  let query = r#"{ products(ids: ["a", "bb"]) { stock id } }"#;
  let mut running = Running::new(asked(&program, query));
  assert!(running.poll().is_pending());
  shop.open("stock");
  let there = std::thread::spawn(move || told_by(running.into_operation()));
  assert_eq!(
    there.join().unwrap(),
    r#"{"data":{"products":[{"stock":1,"id":"a"},{"stock":2,"id":"bb"}]}}"#
  );
}

/// The arguments that it has read go along, and are not read again.
#[test]
fn an_operation_takes_its_arguments_to_another_thread() {
  use std::{
    pin::Pin,
    task::{Context, Waker},
  };

  use graphql::reads::{prepared, reads, told};

  let mut operation = prepared("{ rows(count: 9000) { sum(xs: [1]) } }").call(());
  let mut cx = Context::from_waker(Waker::noop());
  assert!(Pin::new(&mut operation).poll(&mut cx).is_pending());
  assert_eq!(reads(), 1);
  let there = std::thread::spawn(move || (told(&mut operation).0, reads()));
  let (response, reads) = there.join().unwrap();
  assert!(response.ends_with(r#"{"sum":8999},{"sum":9000}]}}"#));
  assert_eq!(reads, 0);
}
