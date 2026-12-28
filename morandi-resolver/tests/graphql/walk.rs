//! Queries by chance, over tables that answer all fields late and in any order, or some of them. Each
//! has the same data as over a table that answers every field at once.

use core::num::{NonZeroU32, NonZeroU64};
use std::{
  fmt::Write as _,
  future::poll_fn,
  pin::Pin,
  sync::atomic::{AtomicU64, Ordering},
  task::{Context, Poll, Waker},
};

use morandi_resolver::{
  Answers, Failure, Level, Resolver, Root, arguments,
  graphql::{CostPolicy, Limits, Program},
  level, now, object, pin, root,
};

use super::shop::schema;
use crate::K;

const SDL: &str = "
  type Query { node(id: Int!): Node nodes(id: Int!): [Node] }
  type Mutation { node(id: Int!): Node nodes(id: Int!): [Node] }
  type Node {
    number(more: Int! = 0): Int!
    odd: Int!
    node: Node
    nodes: [Node]
    whole: [Node!]!
  }
";

/// A node of a tree without an end. All that is below it follows from its number.
struct Node(i32);
object!(Node = "Node");

struct ById {
  id: i32,
}

struct More {
  more: i32,
}

arguments!(ById { id: "id" });
arguments!(More { more: "more" });

impl Node {
  fn number(&self, more: i32) -> i32 {
    self.0.wrapping_add(more)
  }

  /// Fails for one in five.
  fn odd(&self) -> Result<i32, Failure> {
    match self.0 % 5 {
      0 => Err(Failure::new("not odd").with_code("EVEN")),
      _ => Ok(self.0),
    }
  }

  fn node(&self) -> Option<Self> {
    (self.0 % 4 != 0).then(|| Self(self.below(1)))
  }

  fn nodes(&self) -> Option<Vec<Option<Self>>> {
    let one = |at| (self.below(at) % 7 != 0).then(|| Self(self.below(at)));
    (self.0 % 6 != 0).then(|| (0..self.0 % 4).map(one).collect())
  }

  fn whole(&self) -> Vec<Self> {
    (0..self.0 % 3).map(|at| Self(self.below(at))).collect()
  }

  fn below(&self, at: i32) -> i32 {
    self.0.wrapping_mul(3).wrapping_add(at).rem_euclid(1_000)
  }
}

/// What it answers late, it answers as late as its dice say.
struct Late(AtomicU64);

impl Resolver for Late {
  type Context = ();
  type Error = Failure;
}

/// The next of a row of numbers that looks like chance.
fn next(state: u64) -> u64 {
  let state = state ^ (state << 13);
  let state = state ^ (state >> 7);
  state ^ (state << 17)
}

impl Late {
  fn dice(&self, sides: u64) -> u64 {
    let state = next(self.0.load(Ordering::Relaxed));
    self.0.store(state, Ordering::Relaxed);
    state % sides
  }

  async fn wait(&self) {
    let mut left = self.dice(4);
    poll_fn(|cx| match left {
      0 => Poll::Ready(()),
      _ => {
        left -= 1;
        cx.waker().wake_by_ref();
        Poll::Pending
      }
    })
    .await;
  }
}

/// How a field of a node is answered: late, for all nodes of a level, or at once. A macro, since each
/// is a type of its own.
macro_rules! of_node {
  ($is_late:expr, |$node:ident, $args:ident: $of:ty| $answer:expr) => {
    match $is_late {
      true => level(|late: &Late, nodes: Level<'_, Node>, $args: &$of, _| {
        pin(async move {
          late.wait().await;
          Ok::<_, Failure>(nodes.try_map(|$node| $answer))
        })
      }),
      false => now(|_: &Late, $node: &Node, $args: &$of, _| $answer),
    }
  };
}

/// The same for a field of a root.
macro_rules! of_root {
  ($is_late:expr, |$id:ident| $answer:expr) => {
    match $is_late {
      true => root(|late: &Late, args: &ById, _| {
        pin(async move {
          late.wait().await;
          let $id = args.id;
          Ok::<_, Failure>($answer)
        })
      }),
      false => now(|_: &Late, _: &Root, args: &ById, _| {
        let $id = args.id;
        Ok::<_, Failure>($answer)
      }),
    }
  };
}

/// How many fields the table has, those of the two roots taken together.
const FIELDS: u32 = 7;

/// The program whose fields answer late where `late` has their bit.
fn program(seed: u64, late: u64) -> Program<Late, K> {
  let is_late = |field: u32| late >> field & 1 == 1;
  let root = |name| {
    object(
      name,
      [
        ("node", of_root!(is_late(5), |id| Some(Node(id)))),
        ("nodes", of_root!(is_late(6), |id| Node(id).nodes())),
      ],
    )
  };
  let node = object(
    "Node",
    [
      (
        "number",
        of_node!(is_late(0), |node, args: More| Ok::<_, Failure>(
          node.number(args.more)
        )),
      ),
      ("odd", of_node!(is_late(1), |node, _args: ()| node.odd())),
      (
        "node",
        of_node!(is_late(2), |node, _args: ()| Ok::<_, Failure>(node.node())),
      ),
      (
        "nodes",
        of_node!(is_late(3), |node, _args: ()| Ok::<_, Failure>(node.nodes())),
      ),
      (
        "whole",
        of_node!(is_late(4), |node, _args: ()| Ok::<_, Failure>(node.whole())),
      ),
    ],
  );
  let answers = [root("Query"), root("Mutation"), node];
  let table = answers.into_iter().collect::<Answers<Late, K>>();
  let much = CostPolicy::new().with_max_complexity(NonZeroU64::MAX);
  Program::new(
    table.check(&schema(SDL)).unwrap(),
    Late(AtomicU64::new(seed)),
  )
  .with_cost(much)
}

/// Writes a query by chance.
struct Writer {
  state: u64,
  text: String,
}

impl Writer {
  fn dice(&mut self, sides: u64) -> u64 {
    self.state = next(self.state);
    self.state % sides
  }

  fn query(seed: u64) -> String {
    let mut writer = Self {
      state: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
      text: String::new(),
    };
    let kind = ["query", "mutation"][usize::try_from(writer.dice(2)).unwrap()];
    writer.text.push_str(kind);
    writer.text.push_str(" { ");
    for at in 0..1 + writer.dice(3) {
      let field = ["node", "nodes"][usize::try_from(writer.dice(2)).unwrap()];
      let id = writer.dice(100);
      write!(writer.text, "r{at}: {field}(id: {id}) ").unwrap();
      writer.below(0);
    }
    writer
      .text
      .push_str("} fragment F on Node { number node { number(more: 7) } }");
    writer.text
  }

  fn below(&mut self, depth: u64) {
    self.text.push_str("{ ...F ");
    for at in 0..1 + self.dice(3) {
      match self.dice(6) {
        0 => write!(self.text, "f{at}: number(more: {at}) ").unwrap(),
        1 => write!(self.text, "f{at}: odd ").unwrap(),
        _ if depth == 3 => write!(self.text, "f{at}: number ").unwrap(),
        side => {
          let field = ["node", "nodes", "whole", "node"][usize::try_from(side - 2).unwrap()];
          write!(self.text, "f{at}: {field} ").unwrap();
          self.below(depth + 1);
        }
      }
    }
    self.text.push_str("} ");
  }
}

/// The response's `data`, and whether it has `errors`.
fn data(program: &Program<Late, K>, query: &str) -> (String, bool) {
  let mut operation = program.prepare(query).expect(query).call(());
  let mut cx = Context::from_waker(Waker::noop());
  // What answers late has woken it by then, so it is polled again and again. One that hangs would
  // go on for ever.
  for _ in 0..100_000 {
    if let Poll::Ready(response) = Pin::new(&mut operation).poll(&mut cx) {
      let (_, data) = response.as_str().split_once("\"data\":").expect(query);
      return (data.to_owned(), response.has_errors());
    }
  }
  panic!("it hangs: {query}");
}

/// Asks a query for each seed, at one of `ceilings`, where `late` says which fields answer late.
fn walk(seeds: u64, ceilings: &[u32], late: impl Fn(u64) -> u64) {
  let at_once = program(1, 0);
  let (mut with_errors, mut mutations) = (0, 0);
  for seed in 1..=seeds {
    let query = Writer::query(seed);
    let ceiling = ceilings[usize::try_from(seed).unwrap() % ceilings.len()];
    let limits = Limits::new().with_max_in_flight(NonZeroU32::new(ceiling).unwrap());
    let late = late(seed);
    let expected = data(&at_once, &query);
    assert_eq!(
      data(&program(seed, late).with_limits(limits), &query),
      expected,
      "seed {seed}, ceiling {ceiling}, late {late:#b}: {query}"
    );
    with_errors += usize::from(expected.1);
    mutations += usize::from(query.starts_with("mutation"));
  }
  // The dice have thrown some of each.
  assert!(with_errors > 100 && with_errors < 500, "{with_errors}");
  assert!(mutations > 200, "{mutations}");
}

#[test]
fn every_answer_goes_home() {
  walk(600, &[1, 3, 4_096], |_| (1 << FIELDS) - 1);
}

/// One that fails at once gives up what is late beside it. Each choice of the late fields is asked at
/// each ceiling.
#[test]
fn answers_at_once_go_beside_late_ones() {
  let ceilings = [1, 2, 3, 5, 4_096];
  walk(5 << FIELDS, &ceilings, |seed| seed / 5 % (1 << FIELDS));
}
