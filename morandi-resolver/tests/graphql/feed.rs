//! Subscriptions by chance. One number says when each thing answers, how the source ends and when
//! its reader goes. A world without a thread and without a clock of its own runs them, and what is
//! read is compared with a model that has neither events nor calls.

use std::{
  future::poll_fn,
  pin::Pin,
  sync::{Arc, Mutex, MutexGuard, PoisonError},
  task::{Context, Poll, Waker},
};

use futures_util::{Stream, stream};
use morandi_resolver::{
  Answers, Cx, Each, Failure, Level, Resolver, Root, arguments, graphql::Program, level, now,
  object, pin, read, source,
};

use super::shop::{Bell, schema};
use crate::K;

const SDL: &str = "
  type Query { none: Int }
  type Subscription { ticks(seed: Int!): Tick }
  type Tick { n: Int! view: Int! odd: Int late: Int! laters: [Tick!]! }
";

struct Tick(i32);
object!(Tick = "Tick");

struct Seed {
  seed: i32,
}
arguments!(Seed { seed: "seed" });

/// Time, chance, and who waits for which moment.
struct World {
  now: u64,
  state: u64,
  waiting: Vec<(u64, Waker)>,
  /// How many events the source was asked for, and how many views were begun.
  asked: i32,
  begun: i32,
  /// The calls and the sources that live.
  lives: i32,
}

#[derive(Clone)]
struct Sim(Arc<Mutex<World>>);

/// Something that lives in the world until it is dropped.
struct Life(Sim);

impl Drop for Life {
  fn drop(&mut self) {
    self.0.world().lives -= 1;
  }
}

impl Sim {
  fn new(seed: u64) -> Self {
    Self(Arc::new(Mutex::new(World {
      now: 0,
      state: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
      waiting: Vec::new(),
      asked: 0,
      begun: 0,
      lives: 0,
    })))
  }

  fn world(&self) -> MutexGuard<'_, World> {
    self.0.lock().unwrap_or_else(PoisonError::into_inner)
  }

  fn live(&self) -> Life {
    self.world().lives += 1;
    Life(self.clone())
  }

  fn dice(&self, sides: u64) -> u64 {
    let mut world = self.world();
    let state = world.state ^ (world.state << 13);
    let state = state ^ (state >> 7);
    world.state = state ^ (state << 17);
    world.state % sides
  }

  /// Waits for a while by chance, and not at all in one case of three.
  async fn wait(&self) {
    let steps = self.dice(3) * self.dice(5);
    let until = self.world().now + steps;
    poll_fn(|cx| {
      let mut world = self.world();
      if world.now >= until {
        return Poll::Ready(());
      }
      world.waiting.push((until, cx.waker().clone()));
      Poll::Pending
    })
    .await;
  }

  /// Goes to the next moment that somebody waits for. Answers whether there was one.
  fn step(&self) -> bool {
    let mut world = self.world();
    let Some(next) = world.waiting.iter().map(|&(at, _)| at).min() else {
      return false;
    };
    world.now = world.now.max(next);
    let (due, left) = core::mem::take(&mut world.waiting)
      .into_iter()
      .partition::<Vec<_>, _>(|&(at, _)| at <= next);
    world.waiting = left;
    drop(world);
    due.into_iter().for_each(|(_, waker)| waker.wake());
    true
  }
}

impl Resolver for Sim {
  type Context = i32;
  type Error = Failure;

  fn begin(&self, _: &i32) -> i32 {
    let mut world = self.world();
    world.begun += 1;
    world.begun
  }
}

/// How a source ends, which its seed alone says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
  /// It does not open.
  Shut,
  Complete,
  Error,
  Panic,
}

/// How many events the source of `seed` has, and its end.
fn plan(seed: i32) -> (i32, End) {
  let end = match seed % 9 {
    0 => End::Shut,
    1 | 2 => End::Error,
    3 => End::Panic,
    _ => End::Complete,
  };
  (seed / 9 % 6, end)
}

impl Sim {
  async fn ticks(
    &self,
    seed: i32,
  ) -> Result<impl Stream<Item = Result<Option<Tick>, Failure>> + use<>, Failure> {
    let _call = self.live();
    self.wait().await;
    let (events, end) = plan(seed);
    if end == End::Shut {
      return Err(Failure::new("shut").with_code("SHUT"));
    }
    let start = (self.clone(), self.live(), 0);
    Ok(Box::pin(stream::unfold(
      start,
      move |(sim, life, n)| async move {
        sim.world().asked += 1;
        sim.wait().await;
        let tick = match end {
          _ if n < events => Ok((n % 4 != 3).then_some(Tick(n))),
          End::Error => Err(Failure::new("cut")),
          End::Panic => panic!("an event"),
          End::Shut | End::Complete => return None,
        };
        Some((tick, (sim, life, n + 1)))
      },
    )))
  }

  async fn late(&self, ticks: Level<'_, Tick>) -> Result<Each<i32>, Failure> {
    let _call = self.live();
    self.wait().await;
    Ok(ticks.map(|tick| tick.0 * 10))
  }

  async fn laters(&self, ticks: Level<'_, Tick>) -> Result<Each<Vec<Tick>>, Failure> {
    let _call = self.live();
    self.wait().await;
    Ok(ticks.map(|tick| vec![Tick(tick.0 + 1), Tick(tick.0 + 2)]))
  }
}

/// Fails for each third one.
fn odd(n: i32) -> Result<i32, Failure> {
  match n % 3 {
    2 => Err(Failure::new("not odd")),
    _ => Ok(n),
  }
}

fn program(sim: &Sim) -> Program<Sim, K> {
  let ticks = source(|sim: &Sim, args: &Seed, _| {
    let seed = args.seed;
    pin(sim.ticks(seed))
  });
  let tick = object(
    "Tick",
    [
      ("n", read(|tick: &Tick| tick.0)),
      (
        "view",
        now(|_: &Sim, _: &Tick, _: &(), cx: Cx<'_, Sim>| Ok::<_, Failure>(*cx.context())),
      ),
      (
        "odd",
        now(|_: &Sim, tick: &Tick, _: &(), _| odd(tick.0).map(Some)),
      ),
      (
        "late",
        level(|sim: &Sim, ticks, _: &(), _| pin(sim.late(ticks))),
      ),
      (
        "laters",
        level(|sim: &Sim, ticks, _: &(), _| pin(sim.laters(ticks))),
      ),
    ],
  );
  let answers = [
    object("Query", [("none", read(|_: &Root| 0))]),
    object("Subscription", [("ticks", ticks)]),
    tick,
  ];
  let table = answers.into_iter().collect::<Answers<Sim, K>>();
  Program::new(table.check(&schema(SDL)).unwrap(), sim.clone())
}

const TEXT: &str =
  "subscription($s: Int!) { ticks(seed: $s) { n view laters { late n odd } late odd } }";

/// The `data` of the event `n`, and whether it has errors. The source was opened in the first view.
fn expected(n: i32) -> (String, bool) {
  if n % 4 == 3 {
    return (r#"{"ticks":null}}"#.to_owned(), false);
  }
  let odd = |n| odd(n).map_or("null".to_owned(), |n| n.to_string());
  let below = |n| format!(r#"{{"late":{},"n":{n},"odd":{}}}"#, n * 10, odd(n));
  // An event of `null` asks for nothing, and so begins no view.
  let view = 2 + n - (n + 1) / 4;
  let data = format!(
    r#"{{"ticks":{{"n":{n},"view":{view},"laters":[{},{}],"late":{},"odd":{}}}}}}}"#,
    below(n + 1),
    below(n + 2),
    n * 10,
    odd(n)
  );
  (data, true)
}

/// Runs the subscription of `seed`, and answers how many responses were read.
fn run(seed: i32) -> usize {
  let sim = Sim::new(u64::try_from(seed).unwrap());
  let program = program(&sim);
  let document = program.prepare(TEXT).unwrap();
  let mut responses = Box::pin(document.call(0).with("s", seed).responses());
  let bell = Arc::new(Bell::default());
  let waker = Waker::from(Arc::clone(&bell));
  let (events, end) = plan(seed);
  // One reader in four goes, at a moment of its own.
  let mut left = match sim.dice(4) {
    0 => sim.dice(30),
    _ => u64::MAX,
  };
  let mut read = 0;
  loop {
    if left == 0 {
      break;
    }
    left -= 1;
    let next = Pin::new(&mut responses).poll_next(&mut Context::from_waker(&waker));
    let asked = sim.world().asked;
    assert!(
      asked <= read + 1,
      "seed {seed}: an event that nobody asked for"
    );
    let response = match next {
      Poll::Pending => {
        // It is polled again when somebody has woken it, and not before.
        while !bell.rung() {
          assert!(sim.step(), "seed {seed}: it hangs behind {read} responses");
        }
        continue;
      }
      Poll::Ready(response) => response,
    };
    let Some(response) = response else {
      assert_eq!((read, end), (events, End::Complete), "seed {seed}");
      break;
    };
    let text = response.as_str();
    if read < events && end != End::Shut {
      let (_, data) = text.split_once(r#""data":"#).expect(text);
      let has_errors = response.has_errors();
      assert_eq!((data.to_owned(), has_errors), expected(read), "seed {seed}");
      read += 1;
      // Its reader is slow, and time goes on.
      for _ in 0..sim.dice(3) {
        sim.step();
      }
      continue;
    }
    let last = match end {
      End::Shut => r#"{"errors":[{"message":"shut","extensions":{"code":"SHUT"}}]}"#,
      End::Error => r#"{"errors":[{"message":"cut"}]}"#,
      _ => r#"{"errors":[{"message":"internal error"}]}"#,
    };
    assert_eq!((text, end == End::Complete), (last, false), "seed {seed}");
    let after = Pin::new(&mut responses).poll_next(&mut Context::from_waker(&waker));
    assert_eq!(after, Poll::Ready(None), "seed {seed}");
    break;
  }
  drop(responses);
  assert_eq!(sim.world().lives, 0, "seed {seed}: something is left open");
  usize::try_from(read).unwrap()
}

#[test]
fn each_event_has_one_response_whatever_waits() {
  let read: usize = (1..=1_500).map(run).sum();
  assert!(read > 2_000, "{read}");
}
