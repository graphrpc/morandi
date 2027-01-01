//! Each of the three shops answers the same queries in the same words.

use std::{
  future::Future,
  pin::pin,
  task::{Context, Poll, Waker},
};

/// Polls until it is done.
fn done<F: Future>(future: F) -> F::Output {
  let (mut future, mut cx) = (pin!(future), Context::from_waker(Waker::noop()));
  loop {
    if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
      return output;
    }
  }
}

macro_rules! shops {
  ($($kind:ident: $polls:expr),+) => {$(
    mod $kind {
      use morandi_resolver_shop::$kind::{Visitor, program};

      use super::done;

      /// What ann reads, and what the shop wrote down.
      fn told(query: &str) -> String {
        let query = program().1.prepare(query).expect("the query is valid");
        let visitor = Visitor { name: "ann".into() };
        done(query.call(visitor)).as_str().to_owned()
      }

      #[test]
      fn a_struct_answers_what_it_holds() {
        let query = r#"{ product(id: "1") { __typename id name price { cents currency } added } }"#;
        assert_eq!(
          told(query),
          r#"{"data":{"product":{"__typename":"Product","id":"1","name":"tea","price":{"cents":250,"currency":"EUR"},"added":3}}}"#
        );
      }

      #[test]
      fn a_method_answers_with_its_arguments() {
        let query = r#"{
          products(since: 4) all: products
          product(id: "2") { a: picture b: picture(size: 8) reviews { id stars text author { name } } }
        }"#;
        assert_eq!(
          told(query),
          r#"{"data":{"products":1,"all":2,"product":{"a":"/2/64.png","b":"/2/8.png","reviews":[{"id":"2-0","stars":5,"text":null,"author":{"name":"ann"}},{"id":"2-1","stars":4,"text":null,"author":{"name":"ann"}}]}}}"#
        );
      }

      #[test]
      fn a_union_and_an_interface_are_the_object_in_them() {
        let query = r#"{
          search(words: "a") { __typename ... on Product { reviews(first: 1) { stars } } ... on Customer { name } }
          node(id: "1") { __typename id }
        }"#;
        assert_eq!(
          told(query),
          r#"{"data":{"search":[{"__typename":"Product","reviews":[{"stars":5}]},{"__typename":"Product","reviews":[{"stars":5}]},{"__typename":"Customer","name":"ann"}],"node":{"__typename":"Product","id":"1"}}}"#
        );
      }

      #[test]
      fn one_field_of_a_choice_is_read() {
        let query = r#"{ a: find(by: { name: "teapot" }) { id } b: find(by: { id: "1" }) { id } }"#;
        assert_eq!(told(query), r#"{"data":{"a":{"id":"2"},"b":{"id":"1"}}}"#);
      }

      #[test]
      fn an_input_object_is_read() {
        let query = r#"mutation { addReview(review: { product: "1", stars: 4, text: "good" }) { stars text } }"#;
        assert_eq!(told(query), r#"{"data":{"addReview":{"stars":4,"text":"good"}}}"#);
        let query = r#"mutation { addReview(review: { product: "9", stars: 4 }) { stars } }"#;
        assert_eq!(
          told(query),
          r#"{"errors":[{"message":"there is no such product","locations":[{"line":1,"column":12}],"path":["addReview"],"extensions":{"code":"NOT_FOUND"}}],"data":null}"#
        );
      }

      #[test]
      fn a_level_comes_in_one_call_and_absent_is_no_null() {
        let (shop, program) = program();
        let visitor = || Visitor { name: "ann".into() };
        let ask = |query: &str| {
          let query = program.prepare(query).expect("the query is valid");
          done(query.call(visitor())).as_str().to_owned()
        };
        ask(r#"{ search(words: "tea") { ... on Product { reviews { author { id } } } } }"#);
        assert_eq!(shop.calls(), ["reviews of 2", "author of 3"]);
        for (note, told) in [("", "absent"), ("note: null", "null"), (r#"note: "x""#, "x")] {
          let query = format!(r#"mutation {{ change(id: "1", to: {{ name: "chai" {note} }}) {{ name }} }}"#);
          assert_eq!(ask(&query), r#"{"data":{"change":{"name":"chai"}}}"#);
          assert_eq!(shop.calls(), [format!("note {told}")]);
        }
      }

      #[test]
      fn an_error_is_told_to_the_shop_alone() {
        let (shop, program) = program();
        let query = program.prepare(r#"{ product(id: "torn") { id } }"#).expect("the query is valid");
        let response = done(query.call(Visitor { name: "ann".into() }));
        assert!(response.as_str().contains(r#""message":"internal error""#), "{response:?}");
        assert!(!response.as_str().contains("torn"), "{response:?}");
        assert_eq!(shop.calls(), ["Query.product: the table `products` is torn"]);
      }

      #[test]
      fn a_source_gives_one_event_after_another() {
        let ask = |query: &str| {
          let query = program().1.prepare(query).expect("the query is valid");
          let responses = query.call(Visitor { name: "ann".into() }).responses().run();
          responses.map(|response| response.into_string()).collect::<Vec<_>>()
        };
        let price = |cents: i32| {
          let product = format!(r#"{{"name":"tea","price":{{"cents":{cents}}},"picture":"/1/64.png"}}"#);
          format!(r#"{{"data":{{"prices":{product}}}}}"#)
        };
        let query = r#"subscription { prices(product: "1", to: 2) { name price { cents } picture } }"#;
        assert_eq!(ask(query), [price(1), price(2)]);
        let refused = ask(r#"subscription { prices(product: "9", to: 2) { name } }"#);
        assert!(refused.len() == 1 && refused[0].contains("NOT_FOUND"), "{refused:?}");
        let counts = ask("subscription { count(to: 9) }");
        assert_eq!(counts[..2], [r#"{"data":{"count":1}}"#, r#"{"data":{"count":2}}"#]);
        assert!(counts.len() == 3 && counts[2].contains("NOT_FOUND"), "{counts:?}");
      }

      /// One that waits is polled again, and a plain function is done at once.
      #[test]
      fn a_plain_function_needs_no_second_poll() {
        use core::{future::Future as _, pin::pin, task::{Context, Waker}};
        let query = program().1.prepare(r#"{ product(id: "1") { reviews { id } } }"#).expect("the query is valid");
        let mut answer = pin!(query.call(Visitor { name: "ann".into() }));
        let is_ready = answer.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_ready();
        assert_eq!(is_ready, $polls);
      }

      /// A `@sync` root field finishes on the first poll in shared, local, and blocking programs.
      #[test]
      fn a_sync_root_needs_no_second_poll() {
        use core::{future::Future as _, pin::pin, task::{Context, Poll, Waker}};
        let query = program().1.prepare(r#"{ products(since: 4) all: products }"#).expect("the query is valid");
        let mut answer = pin!(query.call(Visitor { name: "ann".into() }));
        let Poll::Ready(response) = answer.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
          panic!("a `@sync` root field must finish on its first poll");
        };
        assert_eq!(response.as_str(), r#"{"data":{"products":1,"all":2}}"#);
      }
    }
  )+};
}

shops!(shared: false, local: false, blocking: true);

/// What may be absent is set by any text, as what may not be.
#[test]
fn a_patch_is_made_of_any_text() {
  use morandi_resolver::Presence;
  use morandi_resolver_shop::shared::shop::ProductPatch;

  let mut patch = ProductPatch::new().with_note(String::from("one"));
  assert_eq!(patch.note(), Presence::Value("one"));
  patch.set_note("two");
  assert_eq!(patch.note(), Presence::Value("two"));
}

#[test]
fn served_sdl_matches_across_all_three_shops() {
  assert_eq!(
    morandi_resolver_shop::shared::SDL,
    morandi_resolver_shop::local::SDL
  );
  assert_eq!(
    morandi_resolver_shop::shared::SDL,
    morandi_resolver_shop::blocking::SDL
  );
}

/// The futures of a shared shop borrow from the call, the parents and the database, and move to another
/// thread between two polls.
#[test]
fn a_call_goes_to_another_thread() {
  use morandi_resolver_shop::shared::{Visitor, program};

  const fn crosses<T: Send>(future: T) -> T {
    future
  }
  let query = program()
    .1
    .prepare(r#"{ product(id: "2") { reviews { author { name } } } }"#)
    .unwrap();
  let mut asked = Box::pin(crosses(query.call(Visitor { name: "ann".into() })));
  assert!(
    asked
      .as_mut()
      .poll(&mut Context::from_waker(Waker::noop()))
      .is_pending()
  );
  let told = std::thread::spawn(move || done(asked).as_str().to_owned())
    .join()
    .unwrap();
  assert_eq!(
    told,
    r#"{"data":{"product":{"reviews":[{"author":{"name":"ann"}},{"author":{"name":"ann"}}]}}}"#
  );
}
