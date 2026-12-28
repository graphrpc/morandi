//! How long an operation keeps its thread.

use std::task::{Context, Poll, Waker};

use super::shop::{Running, asked, open};

/// Every field here is answered at once, and there are more of them than one poll answers.
#[test]
fn a_large_answer_lets_others_run() {
  let (_, program) = open();
  let ids = vec![r#""a""#; 3_000].join(",");
  let query = format!("{{ products(ids: [{ids}]) {{ id price {{ cents }} }} }}");
  let mut running = Running::new(asked(&program, &query));
  // Its one call and 9,000 fields: 4,096 in each of two polls, and what is left in the third.
  let mut polls = 0;
  let response = loop {
    polls += 1;
    match running.once() {
      Poll::Ready(response) => break response,
      Poll::Pending => assert!(running.was_woken()),
    }
  };
  assert_eq!(polls, 3);
  assert!(!response.has_errors());
  assert_eq!(response.as_str().matches("250").count(), 3_000);
}

/// It is never ready again, and runs nothing twice.
#[test]
fn an_operation_that_is_over_stays_over() {
  let (shop, program) = open();
  let mut operation = asked(&program, "{ slow }");
  let mut cx = Context::from_waker(Waker::noop());
  let mut poll = || core::pin::Pin::new(&mut operation).poll(&mut cx);
  assert!(poll().is_ready());
  assert!(poll().is_pending());
  assert_eq!(shop.calls(), ["slow"]);
}
