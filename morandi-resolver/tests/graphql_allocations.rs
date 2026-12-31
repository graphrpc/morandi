//! What an operation costs, in allocations: a call has a few, however many parents it answers, and
//! none is for the text of its document.

use std::{
  alloc::{GlobalAlloc, Layout, System},
  cell::Cell,
  pin::pin as pinned,
  sync::Arc,
  task::{Context, Poll, Waker},
};

use morandi_compiler::schema::Schema;
use morandi_parser::graphql::Syntactic;
use morandi_resolver::{
  Answers, Failure, Resolver, arguments,
  graphql::{Operation, Program, Response, Variable},
  level, now, object, pin, read, root,
};

thread_local! {
  static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

#[global_allocator]
static ALLOCATOR: Counting = Counting;

// SAFETY: it is the system's allocator, and a count that allocates nothing.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
    // SAFETY: as the caller says.
    unsafe { System.alloc(layout) }
  }

  unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
    // SAFETY: as the caller says.
    unsafe { System.dealloc(pointer, layout) }
  }

  /// A list that grows is one allocation, and this is none.
  unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
    // SAFETY: as the caller says.
    unsafe { System.realloc(pointer, layout, size) }
  }
}

struct Shop;

impl Resolver for Shop {
  type Context = ();
  type Error = Failure;
}

struct Product {
  stars: i32,
}

object!(Product = "Product");

struct Count {
  count: i32,
}

arguments!(Count { count: "count" });

fn program() -> Program<Shop> {
  let products = root(|_: &Shop, args: &Count, _| {
    let products: Vec<Product> = (0..args.count).map(|stars| Product { stars }).collect();
    pin(async { Ok::<_, Failure>(products) })
  });
  let product = object(
    "Product",
    [
      ("stars", read(|product: &Product| product.stars)),
      (
        "more",
        now(|_: &Shop, product: &Product, args: &Count, _| {
          Ok::<_, Failure>(product.stars + args.count)
        }),
      ),
      (
        "stock",
        level(
          |_: &Shop, products: morandi_resolver::Level<'_, Product>, _: &(), _| {
            pin(async move { Ok::<_, Failure>(products.map(|product| product.stars)) })
          },
        ),
      ),
    ],
  );
  let sdl = "type Query { products(count: Int!): [Product!]! }
             type Product { stars: Int! more(count: Int!): Int! stock: Int! }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let answers = [object("Query", [("products", products)]), product];
  let answers = answers.into_iter().collect::<Answers<Shop>>();
  Program::new(answers.check(&schema).unwrap(), Shop)
}

/// What `run` answers, and how often it allocated on this thread.
fn counted<T>(run: impl FnOnce() -> T) -> (T, usize) {
  let before = ALLOCATIONS.get();
  let answer = run();
  (answer, ALLOCATIONS.get() - before)
}

fn response(operation: Operation<Shop>) -> Response {
  let mut operation = pinned!(operation);
  let mut cx = Context::from_waker(Waker::noop());
  loop {
    if let Poll::Ready(response) = operation.as_mut().poll(&mut cx) {
      return response;
    }
  }
}

/// How often one operation allocates, which asks as many products as `count` for `below`.
fn cost(program: &Program<Shop>, count: i32, below: &str) -> usize {
  let query = format!("{{ products(count: {count}) {{ {below} }} }}");
  let document = program.prepare(&query).unwrap();
  let (response, cost) = counted(|| response(document.call(())));
  assert!(!response.has_errors(), "{response}");
  cost
}

/// What a list needs to grow is not counted. Nothing else grows with the parents.
#[test]
fn a_call_costs_the_same_for_any_number_of_parents() {
  let program = program();
  // The first operation of a thread makes what the thread keeps.
  cost(&program, 1, "stars");
  for below in ["stars", "more(count: 1)", "stock"] {
    let few = cost(&program, 16, below);
    assert_eq!(cost(&program, 1_024, below), few, "{below}");
    assert_eq!(cost(&program, 4_096, below), few, "{below}");
  }
  // The key of its field, two lists that are gathered, and the call: its future, the parents that
  // it lends, the resolver's future, the list of its answers, their owner, the list of their
  // values, and its place among the calls that are out. Stars are read, and need two that a level
  // does not: the text that they are written into, and a list of what is unfinished in it.
  let level = cost(&program, 16, "stock") - cost(&program, 16, "stars");
  assert_eq!(level, 10 - 2);
}

/// A document is parsed and validated once, and no operation of it does so again: it costs the same
/// beside one other and beside a hundred.
#[test]
fn an_operation_parses_nothing() {
  let program = program();
  let cost = |others: usize| {
    let mut text = String::from("query One { products(count: 1) { stars } }");
    for other in 0..others {
      text +=
        &format!(" query Other{other} {{ products(count: {other}) {{ stars more(count: 2) }} }}");
    }
    let document = program.prepare(&text).unwrap();
    // It is handed on for a count.
    let (again, cost) = counted(|| (document.clone(), program.clone()));
    assert_eq!(cost, 0);
    let (response, cost) = counted(|| response(again.0.call(()).with_name("One")));
    assert_eq!(response.as_str(), r#"{"data":{"products":[{"stars":0}]}}"#);
    cost
  };
  cost(1);
  assert_eq!(cost(100), cost(1));
}

/// It is its digits, and those stand in the value itself. The longest of an `f64` are 24 bytes.
#[cfg(target_pointer_width = "64")]
#[test]
fn a_number_for_a_variable_costs_none() {
  let (_, cost) = counted(|| {
    let whole = Variable::from(i64::MIN);
    (whole, Variable::from(-f64::MIN_POSITIVE))
  });
  assert_eq!(cost, 0);
}

/// What an event costs does not grow with those before it, so nothing of them is kept.
#[test]
fn each_event_costs_the_same() {
  use futures_util::{StreamExt as _, stream};
  use morandi_resolver::{Root, source};

  let events = source(|_: &Shop, _: &(), _| {
    let events = stream::iter(0..).map(|stars| Ok::<_, Failure>(Product { stars }));
    pin(async { Ok::<_, Failure>(events) })
  });
  let product = object(
    "Product",
    [
      ("stars", read(|product: &Product| product.stars % 10)),
      (
        "stock",
        level(
          |_: &Shop, products: morandi_resolver::Level<'_, Product>, _: &(), _| {
            pin(async move { Ok::<_, Failure>(products.map(|_| 1)) })
          },
        ),
      ),
    ],
  );
  let sdl = "type Query { one: Int } type Subscription { products: Product! }
             type Product { stars: Int! stock: Int! }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let answers = [
    object("Query", [("one", read(|_: &Root| 1))]),
    object("Subscription", [("products", events)]),
    product,
  ];
  let answers = answers.into_iter().collect::<Answers<Shop>>();
  let program = Program::new(answers.check(&schema).unwrap(), Shop);
  let document = program
    .prepare("subscription { products { stars stock } }")
    .unwrap();
  let mut responses = document.call(()).responses();
  let mut cx = Context::from_waker(Waker::noop());
  let mut event = || {
    counted(|| {
      let response = responses.poll_next_unpin(&mut cx);
      assert!(matches!(response, Poll::Ready(Some(_))));
    })
    .1
  };
  // The first ones make the room that the others use again.
  for _ in 0..10 {
    event();
  }
  let costs: Vec<_> = (0..1_000).map(|_| event()).collect();
  assert!(
    costs.iter().all(|cost| *cost == costs[0]),
    "{:?}",
    costs.iter().max()
  );
}
