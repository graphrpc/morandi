//! What a mutation reads and writes, and in which view of the data.

use super::shop::{open, told};

#[test]
fn a_mutation_reads_writes_and_is_read_below() {
  let (shop, program) = open();
  let answer = told(
    &program,
    r#"mutation { a: add(id: "a") { total } b: add(id: "b") { total } }"#,
  );
  // Each `add` has looked before it writes. What stands below it sees what it wrote.
  assert_eq!(
    shop.calls(),
    [
      "add(a) behind 0",
      "total of a",
      "add(b) behind 1",
      "total of b"
    ]
  );
  assert_eq!(answer, r#"{"data":{"a":{"total":1},"b":{"total":2}}}"#);
  assert_eq!(shop.begun(), 4);
}

/// Nothing is selected below it, so nothing asks for a second view.
#[test]
fn a_root_field_that_is_a_leaf_begins_once() {
  let (shop, program) = open();
  assert_eq!(
    told(&program, "mutation { slow }"),
    r#"{"data":{"slow":1}}"#
  );
  assert_eq!(shop.begun(), 1);
}

#[test]
fn a_query_has_one_view() {
  let (shop, program) = open();
  told(
    &program,
    r#"{ products(ids: ["a", "b"]) { total id } product(id: "c") { total } }"#,
  );
  assert_eq!(shop.begun(), 1);
}

/// The turn that gives up what stands below one root field lends the next.
#[test]
fn a_level_that_is_given_up_makes_way_for_the_next_root_field() {
  let (shop, program) = open();
  let answer = told(
    &program,
    r#"mutation { a: add(id: "torn") { stock picture } b: add(id: "b") { stock total } }"#,
  );
  assert_eq!(
    shop.calls(),
    [
      "add(torn) behind 0",
      "add(b) behind 1",
      "stock of b",
      "total of b"
    ]
  );
  assert_eq!(
    answer,
    r#"{"errors":[{"message":"internal error","locations":[{"line":1,"column":39}],"path":["a","picture"]}],"data":{"a":null,"b":{"stock":1,"total":2}}}"#
  );
}

/// One field of the document stands below two root fields. What was gathered below the first is given
/// up in the turn that lends the second, and is no level that another view may join.
#[test]
fn a_level_below_the_next_root_field_is_asked_in_its_view() {
  for first in ["add", "bump"] {
    let (shop, program) = open();
    let query = format!(
      r#"mutation {{ a: {first}(id: "torn") {{ ...F }} b: bump(id: "b") {{ ...F }} }}
         fragment F on Product {{ view picture }}"#
    );
    // The two views of `a`, that of `b`, and the one below `b`.
    let data = r#""data":{"a":null,"b":{"view":4,"picture":"/b/64"}}}"#;
    let answer = told(&program, &query);
    assert!(answer.ends_with(data), "{first}: {answer}");
    let first = format!("{first}(torn) behind 0");
    assert_eq!(shop.calls(), [&first, "bump(b) behind 1", "view of b"]);
    assert_eq!(shop.begun(), 4);
  }
}

/// A view of a mutation root that was given up in the same turn is dropped before the next root
/// field's `begin`.
#[test]
fn an_abandoned_mutation_view_is_dropped_before_the_next_begin() {
  use std::{
    pin::Pin,
    sync::{
      Arc, Mutex,
      atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, Waker},
  };

  use morandi_resolver::{
    Answers, Failure, Level, Resolver, Root, graphql::Program, level, now, object, pin, read, root,
  };

  use super::shop::schema;
  use crate::K;

  const SDL: &str = "
    type Query { ok: Int }
    type Mutation { aNow: Item aLate: Item b: Int! }
    type Item { pending: Int required: Int! }
  ";

  struct Item;
  object!(Item = "Item");

  /// Counts live clones for each `begin` view (1-based; 0 is the caller's context).
  struct Lease {
    counts: Arc<Vec<AtomicUsize>>,
    view: usize,
  }

  impl Clone for Lease {
    fn clone(&self) -> Self {
      if self.view != 0 {
        self.counts[self.view - 1].fetch_add(1, Ordering::Relaxed);
      }
      Self {
        counts: Arc::clone(&self.counts),
        view: self.view,
      }
    }
  }

  impl Drop for Lease {
    fn drop(&mut self) {
      if self.view != 0 {
        self.counts[self.view - 1].fetch_sub(1, Ordering::Relaxed);
      }
    }
  }

  struct Tracked {
    begun: AtomicUsize,
    alive_at_begin: Arc<Mutex<Vec<Vec<usize>>>>,
  }

  impl Resolver for Tracked {
    type Context = Lease;
    type Error = Failure;

    fn begin(&self, context: &Lease) -> Lease {
      let prior = self.begun.fetch_add(1, Ordering::Relaxed);
      let snapshot = context.counts[..prior]
        .iter()
        .map(|count| count.load(Ordering::Relaxed))
        .collect();
      self.alive_at_begin.lock().unwrap().push(snapshot);
      let view = prior + 1;
      context.counts[view - 1].fetch_add(1, Ordering::Relaxed);
      Lease {
        counts: Arc::clone(&context.counts),
        view,
      }
    }
  }

  for first in ["aNow", "aLate"] {
    let alive_at_begin = Arc::new(Mutex::new(Vec::new()));
    let tracked = Tracked {
      begun: AtomicUsize::new(0),
      alive_at_begin: Arc::clone(&alive_at_begin),
    };
    let answers: Answers<Tracked, K> = [
      object("Query", [("ok", read(|_: &Root| 1))]),
      object(
        "Mutation",
        [
          (
            "aNow",
            now(|_: &Tracked, _: &Root, _: &(), _| Ok::<_, Failure>(Some(Item))),
          ),
          (
            "aLate",
            root(|_: &Tracked, _: &(), _| pin(async { Ok::<_, Failure>(Some(Item)) })),
          ),
          (
            "b",
            now(|_: &Tracked, _: &Root, _: &(), _| Ok::<_, Failure>(7)),
          ),
        ],
      ),
      object(
        "Item",
        [
          (
            "pending",
            level(|_: &Tracked, items: Level<'_, Item>, _: &(), _| {
              pin(async move { Ok::<_, Failure>(items.map(|_| Some(1))) })
            }),
          ),
          (
            "required",
            now(|_: &Tracked, _: &Item, _: &(), _| Err::<i32, Failure>(Failure::new("nope"))),
          ),
        ],
      ),
    ]
    .into_iter()
    .collect();
    let program = Program::new(answers.check(&schema(SDL)).unwrap(), tracked);
    let query = format!("mutation {{ a: {first} {{ pending required }} b }}");
    let document = program.prepare(&query).unwrap();
    let counts = Arc::new((0..4).map(|_| AtomicUsize::new(0)).collect());
    let mut operation = document.call(Lease {
      counts: Arc::clone(&counts),
      view: 0,
    });
    let response = match Pin::new(&mut operation).poll(&mut Context::from_waker(Waker::noop())) {
      Poll::Ready(response) => response,
      Poll::Pending => panic!("{first}: waits for something"),
    };
    assert!(response.has_errors(), "{first}: {response}");
    assert!(
      response.as_str().ends_with(r#""data":{"a":null,"b":7}}"#),
      "{first}: {response}"
    );
    // At `b`'s `begin` (the third view), neither of `a`'s views may still be alive.
    let alive = alive_at_begin.lock().unwrap().clone();
    assert_eq!(alive, vec![vec![], vec![0], vec![0, 0]], "{first}");
    let remaining: Vec<usize> = counts
      .iter()
      .map(|count| count.load(Ordering::Relaxed))
      .collect();
    assert_eq!(remaining, vec![0, 0, 0, 0], "{first}");
  }
}
