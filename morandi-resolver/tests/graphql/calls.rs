//! Which calls a query makes, and whose answers go where.

use core::num::{NonZeroU32, NonZeroU64};
use std::task::Poll;

use morandi_resolver::graphql::{CostPolicy, Limits, Program, Response};

use super::shop::{Running, Shop, asked, open, told};
use crate::K;

fn running(program: &Program<Shop, K>, query: &str) -> Running {
  Running::new(asked(program, query))
}

/// The same program, for queries of any price, and with as many fields that wait at a time.
fn generous(program: Program<Shop, K>, waiting: u32) -> Program<Shop, K> {
  let policy = CostPolicy::new().with_max_complexity(NonZeroU64::MAX);
  let limits = Limits::new().with_max_in_flight(NonZeroU32::new(waiting).unwrap());
  program.with_cost(policy).with_limits(limits)
}

/// The response, which is there.
fn there(polled: Poll<Response>) -> String {
  match polled {
    Poll::Ready(response) => response.into_string(),
    Poll::Pending => panic!("it waits for something"),
  }
}

#[test]
fn a_query_is_answered() {
  let (shop, program) = open();
  let answer = told(
    &program,
    "{ product(id: 7) { id price { cents } picture big: picture(size: 9) reviews { stars product } } }",
  );
  assert_eq!(
    answer,
    r#"{"data":{"product":{"id":"7","price":{"cents":250},"picture":"/7/64","big":"/7/9","reviews":[{"stars":0,"product":"7"},{"stars":1,"product":"7"}]}}}"#
  );
  assert_eq!(shop.calls(), ["product(7) for ann", "reviews(2) of 7"]);
  assert_eq!(shop.begun(), 1);
}

#[test]
fn a_level_is_one_call() {
  let (shop, program) = open();
  let answer = told(
    &program,
    r#"{ products(ids: ["a", "bb", "a"]) { reviews(first: 1) { product } stock } }"#,
  );
  // Two parents can be equal, and each is answered.
  assert_eq!(
    answer,
    r#"{"data":{"products":[{"reviews":[{"product":"a"}],"stock":1},{"reviews":[{"product":"bb"}],"stock":2},{"reviews":[{"product":"a"}],"stock":1}]}}"#
  );
  assert_eq!(
    shop.calls(),
    [
      "products of 3",
      "reviews(1) of a, bb, a",
      "stock of a, bb, a"
    ]
  );
}

#[test]
fn a_level_is_one_field_of_the_document() {
  let (shop, program) = open();
  // Two aliases are two fields, with arguments of their own.
  told(
    &program,
    r#"{ products(ids: ["a", "b"]) { one: reviews(first: 1) { stars } two: reviews { stars } } }"#,
  );
  assert_eq!(
    shop.calls(),
    ["products of 2", "reviews(1) of a, b", "reviews(2) of a, b"]
  );
  // Two that merge are one.
  told(
    &program,
    r#"{ products(ids: ["a", "b"]) { reviews { stars } reviews { product } } }"#,
  );
  assert_eq!(shop.calls(), ["products of 2", "reviews(2) of a, b"]);
  // One of a fragment is one wherever it stands, for all that are there in one round.
  told(
    &program,
    r#"{ products(ids: ["a", "b"]) { ...F } product(id: "c") { ...F } } fragment F on Product { stock }"#,
  );
  assert_eq!(
    shop.calls(),
    ["products of 2", "product(c) for ann", "stock of a, b, c"]
  );
}

/// One that merges with another field in one place, and stands alone in the other, is two.
#[test]
fn a_level_is_of_the_fields_that_merged() {
  let (shop, program) = open();
  told(
    &program,
    r#"{ products(ids: ["a"]) { ...F reviews { product } } product(id: "b") { ...F } }
       fragment F on Product { reviews { stars } }"#,
  );
  assert_eq!(
    shop.calls(),
    [
      "products of 1",
      "product(b) for ann",
      "reviews(2) of a",
      "reviews(2) of b"
    ]
  );
}

/// As many as 4,096 parents are one call, where a program says nothing.
#[test]
fn a_large_level_is_one_call() {
  let (shop, program) = open();
  let ids = |count| vec![r#""a""#; count].join(",");
  let query = |count| format!("{{ products(ids: [{}]) {{ stock }} }}", ids(count));
  told(&program, &query(4_096));
  assert_eq!(shop.calls(), ["products of 4096", "stock of 4096"]);
  told(&program, &query(4_097));
  assert_eq!(
    shop.calls(),
    ["products of 4097", "stock of 4096", "stock of a"]
  );
  // One poll lends no more than 4,096 fields, and the level is one call all the same.
  told(&generous(program, 10_000), &query(5_000));
  assert_eq!(shop.calls(), ["products of 5000", "stock of 5000"]);
}

#[test]
fn what_still_runs_is_not_waited_for() {
  let (shop, program) = open();
  shop.shut("product");
  let mut running = running(
    &program,
    r#"{ product(id: "a") { ...F } products(ids: ["b", "c"]) { ...F } } fragment F on Product { stock }"#,
  );
  assert!(running.poll().is_pending());
  assert_eq!(
    shop.calls(),
    ["product(a) for ann", "products of 2", "stock of b, c"]
  );
  shop.open("product");
  assert!(running.was_woken());
  let answer = there(running.poll());
  assert_eq!(shop.calls(), ["stock of a"]);
  assert_eq!(
    answer,
    r#"{"data":{"product":{"stock":1},"products":[{"stock":1},{"stock":1}]}}"#
  );
}

/// A level comes in calls of as many parents as may be out.
#[test]
fn a_limit_is_reached_in_the_middle_of_a_level() {
  let (shop, program) = open();
  let two = Limits::new().with_max_in_flight(NonZeroU32::new(2).unwrap());
  let query = r#"{ products(ids: ["a", "b", "c", "d", "e"]) { stock } }"#;
  let answer = told(&program.clone().with_limits(two), query);
  assert_eq!(
    shop.calls(),
    [
      "products of 5",
      "stock of a, b",
      "stock of c, d",
      "stock of e"
    ]
  );
  assert_eq!(answer, told(&program, query));
  assert_eq!(shop.calls(), ["products of 5", "stock of a, b, c, d, e"]);
}

/// A field that was given up has its place until the driver takes that. What the session can lend
/// then is lent, though no call was sent.
#[test]
fn a_limit_is_reached_by_what_was_given_up() {
  let query = r#"{ products(ids: ["torn", "b", "c", "d"]) { stock picture } }"#;
  let expected = r#"{"errors":[{"message":"internal error","locations":[{"line":1,"column":50}],"path":["products",0,"picture"]}],"data":{"products":[null,{"stock":1,"picture":"/b/64"},{"stock":1,"picture":"/c/64"},{"stock":1,"picture":"/d/64"}]}}"#;
  let one: &[&str] = &["products of 4", "stock of b, c, d"];
  for (waiting, calls) in [
    (2, &["products of 4", "stock of b, c", "stock of d"][..]),
    (3, one),
    (4, one),
    (4_096, one),
  ] {
    let (shop, program) = open();
    assert_eq!(told(&generous(program, waiting), query), expected);
    assert_eq!(shop.calls(), calls, "{waiting}");
  }
  // Nor is it held back for a call that is out.
  let (shop, program) = open();
  shop.shut("slow");
  let query = r#"{ slow products(ids: ["torn", "b", "c", "d"]) { stock picture } }"#;
  let mut running = running(&generous(program, 3), query);
  assert!(running.poll().is_pending());
  assert_eq!(
    shop.calls(),
    ["slow", "products of 4", "stock of b, c", "stock of d"]
  );
  shop.open("slow");
  assert_eq!(
    there(running.poll()),
    r#"{"errors":[{"message":"internal error","locations":[{"line":1,"column":55}],"path":["products",0,"picture"]}],"data":{"slow":1,"products":[null,{"stock":1,"picture":"/b/64"},{"stock":1,"picture":"/c/64"},{"stock":1,"picture":"/d/64"}]}}"#
  );
}

/// A field that fails at once takes its parent out of a level that is still gathered.
#[test]
fn a_parent_that_was_given_up_is_in_no_call() {
  let (shop, program) = open();
  let answer = told(
    &program,
    r#"{ products(ids: ["a", "torn", "b"]) { stock picture } }"#,
  );
  assert_eq!(shop.calls(), ["products of 3", "stock of a, b"]);
  assert_eq!(
    answer,
    r#"{"errors":[{"message":"internal error","locations":[{"line":1,"column":45}],"path":["products",1,"picture"]}],"data":{"products":[{"stock":1,"picture":"/a/64"},null,{"stock":1,"picture":"/b/64"}]}}"#
  );
}

#[test]
fn a_call_that_nobody_waits_for_is_dropped() {
  let (shop, program) = open();
  for door in ["slow", "must", "reviews"] {
    shop.shut(door);
  }
  // `whole` is a list of products that are not null, so one that fails takes all of it.
  let mut running = running(
    &program,
    r#"{ slow whole(ids: ["a", "bad"]) { must reviews { stars } } }"#,
  );
  assert!(running.poll().is_pending());
  assert_eq!(
    shop.calls(),
    [
      "slow",
      "whole of 2",
      "must of a, bad",
      "reviews(2) of a, bad"
    ]
  );
  shop.open("must");
  assert!(running.poll().is_pending());
  assert_eq!(shop.book().dropped, ["reviews"]);
  shop.open("slow");
  assert_eq!(
    there(running.poll()),
    r#"{"errors":[{"message":"nobody knows this product","locations":[{"line":1,"column":35}],"path":["whole",1,"must"],"extensions":{"code":"NOT_FOUND"}}],"data":{"slow":1,"whole":null}}"#
  );
}

/// The turn that gives up the last parent of a call lends another field in its place, before anybody
/// has heard of it.
#[test]
fn a_call_is_dropped_though_its_place_is_taken() {
  let (shop, program) = open();
  shop.shut("slow");
  shop.shut("reviews");
  let mut running = running(
    &program,
    r#"{ slow products(ids: ["torn"]) { reviews { stars } part { safe } } product(id: "b") { part { stock } } }"#,
  );
  assert!(running.poll().is_pending());
  assert_eq!(
    shop.calls(),
    [
      "slow",
      "products of 1",
      "product(b) for ann",
      "reviews(2) of torn",
      "part of torn",
      "part of b",
      "stock of 1 parts"
    ]
  );
  assert_eq!(shop.book().dropped, ["reviews"]);
  shop.open("slow");
  assert_eq!(
    there(running.poll()),
    r#"{"errors":[{"message":"it is not safe","locations":[{"line":1,"column":59}],"path":["products",0,"part","safe"]}],"data":{"slow":1,"products":[null],"product":{"part":{"stock":1}}}}"#
  );
}

/// A poll ends in the middle of a round. Then one answer gives up all that was still to be lent,
/// which ends the round, and the next one a parent that was gathered. The call is made behind both.
#[test]
fn a_round_is_sent_behind_all_that_was_given_up() {
  let (shop, program) = open();
  shop.shut("must");
  let mut running = running(
    &generous(program, 10_000),
    r#"{
      few: products(ids: ["bad", "a"]) { must reviews(first: 1) { author } }
      many: whole(ids: ["bad"]) { must reviews(first: 5000) { author } }
    }"#,
  );
  assert!(running.once().is_pending());
  assert_eq!(
    shop.calls(),
    [
      "products of 2",
      "whole of 1",
      "must of bad, a",
      "reviews(1) of bad, a",
      "must of bad",
      "reviews(5000) of bad"
    ]
  );
  // That of `many` is answered first.
  shop.open("must");
  let answer = there(running.once());
  assert_eq!(shop.calls(), ["author of 1"]);
  let data = r#""data":{"few":[null,{"must":1,"reviews":[{"author":1}]}],"many":null}}"#;
  assert!(answer.ends_with(data), "{answer}");
}

/// The same, where the next answer brings a level that one poll cannot lend. The round that has
/// ended is over before any of it is lent, or it would go out in two calls.
#[test]
fn a_round_is_over_before_the_next_is_lent() {
  let (shop, program) = open();
  shop.shut("must");
  shop.shut("products");
  let ids = vec![r#""a""#; 5_000].join(",");
  let query = format!(
    r#"{{
      whole(ids: ["bad"]) {{ must reviews(first: 5000) {{ author }} }}
      products(ids: [{ids}]) {{ stock }}
    }}"#
  );
  let mut running = running(&generous(program, 10_000), &query);
  assert!(running.once().is_pending());
  shop.calls();
  shop.open("must");
  shop.open("products");
  let answer = there(running.poll());
  assert!(answer.contains(r#""data":{"whole":null,"products":[{"stock":1},"#));
  assert_eq!(shop.calls(), ["stock of 5000"]);
}

/// The others of its call are answered, each with its own.
#[test]
fn a_call_runs_on_for_the_parents_that_are_left() {
  let (shop, program) = open();
  shop.shut("must");
  shop.shut("reviews");
  let mut running = running(
    &program,
    r#"{ products(ids: ["a", "bad", "c"]) { must reviews(first: 1) { product } } }"#,
  );
  assert!(running.poll().is_pending());
  shop.open("must");
  assert!(running.poll().is_pending());
  assert!(shop.book().dropped.is_empty());
  shop.open("reviews");
  assert_eq!(
    there(running.poll()),
    r#"{"errors":[{"message":"nobody knows this product","locations":[{"line":1,"column":38}],"path":["products",1,"must"],"extensions":{"code":"NOT_FOUND"}}],"data":{"products":[{"must":1,"reviews":[{"product":"a"}]},null,{"must":1,"reviews":[{"product":"c"}]}]}}"#
  );
}

/// Two of its calls panic as they are dropped, and whoever drops the operation hears of neither.
#[test]
fn an_operation_that_is_dropped_ends_its_calls() {
  let (shop, program) = open();
  shop.shut("fuse");
  let mut running = running(&program, r#"{ product(id: "a") { one: fuse two: fuse } }"#);
  assert!(running.poll().is_pending());
  drop(running);
  assert_eq!(shop.book().dropped, ["fuse", "fuse"]);
}
