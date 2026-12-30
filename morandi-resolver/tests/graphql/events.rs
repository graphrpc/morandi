//! What a subscription does: a source, and one response for each of its events.

use std::{
  pin::Pin,
  sync::{
    Arc, Mutex, MutexGuard, PoisonError, Weak,
    atomic::{AtomicUsize, Ordering},
  },
  task::{Context, Poll, Waker},
};

use futures_util::{Stream, StreamExt as _, stream};
use morandi_resolver::{
  Answers, Cx, Each, Failure, Level, ObjectAnswers, Resolver, Root, arguments, blocking_source,
  graphql::{Program, Response, Responses},
  level, now, object, pin, read, source,
};

use super::shop::{Bell, schema};
use crate::K;

const SDL: &str = "
  type Query { one: Int! }
  type Subscription {
    price(from: Int! = 1, count: Int! = 2): Price
    listed: Price
  }
  type Price { cents: Int! view: Int! late: Int! must: Int! }
";

pub(super) struct Price {
  pub(super) cents: i32,
}

object!(Price = "Price");

struct From {
  from: i32,
  count: i32,
}

arguments!(From {
  from: "from",
  count: "count"
});

/// What has happened, and what the source is told to do.
#[derive(Default)]
struct Book {
  /// The events that the source was asked for.
  asked: Vec<i32>,
  reports: Vec<String>,
  is_shut: bool,
  /// The next one that passes shuts the door behind it.
  shuts_again: bool,
  waiting: Vec<Waker>,
}

#[derive(Clone, Default)]
struct Market {
  book: Arc<Mutex<Book>>,
  begun: Arc<AtomicUsize>,
  /// The views that were begun.
  views: Arc<Mutex<Vec<Weak<usize>>>>,
  /// How many sources live.
  sources: Arc<AtomicUsize>,
}

/// A source that lives, or an event that it is asked for.
struct Alive(Arc<AtomicUsize>);

impl Alive {
  fn one(all: &Arc<AtomicUsize>) -> Self {
    all.fetch_add(1, Ordering::Relaxed);
    Self(Arc::clone(all))
  }
}

impl Drop for Alive {
  fn drop(&mut self) {
    self.0.fetch_sub(1, Ordering::Relaxed);
  }
}

/// Which `begin` made the view. It is 0 for who asks.
type View = Arc<usize>;

#[derive(Debug)]
struct Torn;

impl core::fmt::Display for Torn {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("the wire to 10.0.0.7 is cut")
  }
}

impl core::error::Error for Torn {}

impl Resolver for Market {
  type Context = View;
  type Error = Failure;

  fn begin(&self, who: &View) -> View {
    assert!(**who != 99, "a view");
    let view = Arc::new(self.begun.fetch_add(1, Ordering::Relaxed) + 1);
    self.views.lock().unwrap().push(Arc::downgrade(&view));
    view
  }

  fn report(&self, view: &View, field: &str, error: &(dyn core::error::Error + 'static)) {
    let line = format!("{field} in {view}: {error}");
    self.book().reports.push(line);
  }
}

impl Market {
  fn book(&self) -> MutexGuard<'_, Book> {
    self.book.lock().unwrap_or_else(PoisonError::into_inner)
  }

  fn sources(&self) -> usize {
    self.sources.load(Ordering::Relaxed)
  }

  /// Lets those in who wait.
  fn open(&self) {
    let mut book = self.book();
    book.is_shut = false;
    book.waiting.drain(..).for_each(Waker::wake);
  }

  async fn pass(&self) {
    core::future::poll_fn(|cx| {
      let mut book = self.book();
      if book.is_shut {
        book.waiting.push(cx.waker().clone());
        return Poll::Pending;
      }
      book.is_shut = core::mem::take(&mut book.shuts_again);
      Poll::Ready(())
    })
    .await;
  }

  /// `count` prices from `from`. A price of 13 is an error, one of 66 a panic, and one of 0 none.
  async fn price(
    &self,
    args: &From,
  ) -> Result<impl Stream<Item = Result<Option<Price>, Failure>> + use<>, Failure> {
    match args.from {
      13 => return Err(Failure::internal(Torn)),
      14 => return Err(Failure::new("sign in first").with_code("UNAUTHENTICATED")),
      66 => panic!("a source that does not open"),
      _ => {}
    }
    self.pass().await;
    let (market, alive) = (self.clone(), Alive::one(&self.sources));
    let events = stream::iter(args.from + 1..=args.from + args.count);
    Ok(events.then(move |cents| {
      let (market, alive) = (market.clone(), Alive::one(&alive.0));
      market.book().asked.push(cents);
      Box::pin(async move {
        market.pass().await;
        drop(alive);
        match cents {
          13 => Err(Failure::internal(Torn)),
          66 => panic!("an event"),
          _ => Ok((cents != 20).then_some(Price { cents })),
        }
      })
    }))
  }

  /// Waits, and is given up where a field beside it has failed.
  async fn late(&self, prices: Level<'_, Price>) -> Result<Each<i32>, Failure> {
    self.pass().await;
    Ok(prices.map(|price| price.cents * 2))
  }
}

fn answers() -> [ObjectAnswers<Market, K>; 3] {
  [
    object("Query", [("one", read(|_: &Root| 1))]),
    object(
      "Subscription",
      [
        (
          "price",
          source(|market: &Market, args: &From, _| pin(market.price(args))),
        ),
        (
          "listed",
          blocking_source(|_: &Market, _: &(), _| {
            Ok::<_, Failure>([1, 2, 3].map(|cents| Ok::<_, Failure>(Price { cents })))
          }),
        ),
      ],
    ),
    object(
      "Price",
      [
        ("cents", read(|price: &Price| price.cents)),
        (
          "view",
          now(|_: &Market, _: &Price, _: &(), cx: Cx<'_, Market>| {
            Ok::<_, Failure>(i32::try_from(**cx.context()).unwrap())
          }),
        ),
        (
          "late",
          level(|market: &Market, prices, _: &(), _| pin(market.late(prices))),
        ),
        (
          "must",
          now(|_: &Market, price: &Price, _: &(), _| match price.cents {
            3 => Err(Failure::new("nobody knows")),
            cents => Ok(cents),
          }),
        ),
      ],
    ),
  ]
}

fn open() -> (Market, Program<Market, K>) {
  let market = Market::default();
  let table = answers().into_iter().collect::<Answers<_, _>>();
  let table = table.check(&schema(SDL)).unwrap();
  (market.clone(), Program::new(table, market))
}

/// The responses to a text, polled by hand.
struct Heard {
  responses: Responses<Market, K>,
  bell: Arc<Bell>,
}

impl Heard {
  fn new(program: &Program<Market, K>, text: &str) -> Self {
    let document = program.prepare(text).expect(text);
    Self {
      responses: document.call(View::default()).responses(),
      bell: Arc::default(),
    }
  }

  fn once(&mut self) -> Poll<Option<String>> {
    let waker = Waker::from(Arc::clone(&self.bell));
    let next = Pin::new(&mut self.responses).poll_next(&mut Context::from_waker(&waker));
    next.map(|response| response.map(Response::into_string))
  }

  /// The next one, where nothing waits for the test.
  fn told(&mut self) -> Option<String> {
    match self.once() {
      Poll::Ready(response) => response,
      Poll::Pending => panic!("it waits for something"),
    }
  }

  fn all(mut self) -> Vec<String> {
    let all = core::iter::from_fn(|| self.told()).collect();
    // It stays over.
    assert_eq!(self.told(), None);
    all
  }
}

#[test]
fn an_event_is_the_value_of_its_field() {
  let (market, program) = open();
  let text = "subscription { again: price { cents ... on Price { late __typename } } }";
  assert_eq!(
    Heard::new(&program, text).all(),
    [
      r#"{"data":{"again":{"cents":2,"late":4,"__typename":"Price"}}}"#,
      r#"{"data":{"again":{"cents":3,"late":6,"__typename":"Price"}}}"#,
    ]
  );
  assert_eq!(market.sources(), 0);
}

/// The one that opens the source has a view of its own, and each event begins another.
#[test]
fn each_event_begins_a_view() {
  let (market, program) = open();
  let heard = Heard::new(&program, "subscription { price { view more: view } }");
  assert_eq!(
    heard.all(),
    [
      r#"{"data":{"price":{"view":2,"more":2}}}"#,
      r#"{"data":{"price":{"view":3,"more":3}}}"#,
    ]
  );
  assert_eq!(market.begun.load(Ordering::Relaxed), 3);
}

/// Nobody asks for an event whose response nobody has asked for.
#[test]
fn a_slow_reader_slows_the_source() {
  let (market, program) = open();
  let mut heard = Heard::new(&program, "subscription { price(count: 9) { cents } }");
  assert!(market.book().asked.is_empty());
  for asked in 2..5 {
    assert!(heard.told().is_some());
    assert_eq!(market.book().asked.last(), Some(&asked));
  }
  assert_eq!(market.book().asked, [2, 3, 4]);
}

/// While the source waits nobody runs, and one wake brings the event.
#[test]
fn an_event_that_comes_late_wakes_the_reader() {
  let (market, program) = open();
  market.book().is_shut = true;
  let mut heard = Heard::new(&program, "subscription { price(count: 1) { late } }");
  assert!(heard.once().is_pending());
  assert!(!heard.bell.rung(), "it waits, and does not spin");
  market.open();
  assert!(heard.bell.rung());
  assert_eq!(
    heard.told().as_deref(),
    Some(r#"{"data":{"price":{"late":4}}}"#)
  );
  assert_eq!(heard.told(), None);
}

/// A subscription that waits for its next event holds no view of the data, which may be a snapshot of
/// a database.
#[test]
fn a_view_ends_with_its_call_and_with_its_event() {
  let (market, program) = open();
  let held = || {
    let views = market.views.lock().unwrap();
    views
      .iter()
      .filter_map(|view| view.upgrade().map(|view| *view))
      .collect::<Vec<_>>()
  };
  let text = "subscription { price(count: 2) { view } }";
  market.book().is_shut = true;
  let mut heard = Heard::new(&program, text);
  assert!(heard.once().is_pending());
  assert_eq!(held(), [1]);
  // The source opens, and shuts the door in front of its first event.
  market.book().shuts_again = true;
  market.open();
  assert!(heard.once().is_pending());
  assert_eq!(held(), [] as [usize; 0]);
  market.open();
  assert!(heard.told().is_some());
  assert_eq!(held(), [] as [usize; 0]);
}

/// A field that fails ends its event and no more: the call beside it is given up, and is none of the
/// next event's.
#[test]
fn an_error_below_an_event_is_of_that_event() {
  let (_, program) = open();
  let heard = Heard::new(&program, "subscription { price(count: 3) { late must } }");
  assert_eq!(
    heard.all(),
    [
      r#"{"data":{"price":{"late":4,"must":2}}}"#,
      r#"{"errors":[{"message":"nobody knows","locations":[{"line":1,"column":39}],"path":["price","must"]}],"data":{"price":null}}"#,
      r#"{"data":{"price":{"late":8,"must":4}}}"#,
    ]
  );
}

#[test]
fn an_event_may_be_null() {
  let (_, program) = open();
  let heard = Heard::new(&program, "subscription { price(from: 19) { cents } }");
  assert_eq!(
    heard.all(),
    [
      r#"{"data":{"price":null}}"#,
      r#"{"data":{"price":{"cents":21}}}"#,
    ]
  );
}

/// It is the last response, it has no `data`, and nothing of its cause.
#[test]
fn an_error_of_the_source_is_the_end() {
  let (market, program) = open();
  let heard = Heard::new(
    &program,
    "subscription { price(from: 11, count: 9) { cents } }",
  );
  assert_eq!(
    heard.all(),
    [
      r#"{"data":{"price":{"cents":12}}}"#,
      r#"{"errors":[{"message":"internal error"}]}"#,
    ]
  );
  let book = market.book();
  assert_eq!(book.asked, [12, 13]);
  assert_eq!(
    book.reports,
    ["Subscription.price in 0: the wire to 10.0.0.7 is cut"]
  );
}

#[test]
fn a_source_that_does_not_open_says_why() {
  let (market, program) = open();
  let all = |from| {
    let text = format!("subscription {{ price(from: {from}) {{ cents }} }}");
    Heard::new(&program, &text).all()
  };
  assert_eq!(all(13), [r#"{"errors":[{"message":"internal error"}]}"#]);
  assert_eq!(
    market.book().reports,
    ["Subscription.price in 1: the wire to 10.0.0.7 is cut"]
  );
  assert_eq!(
    all(14),
    [r#"{"errors":[{"message":"sign in first","extensions":{"code":"UNAUTHENTICATED"}}]}"#]
  );
}

/// It fails before there is a call: its arguments do not fit, or the view of its call panics. The
/// place of an error is counted in the text of the document.
#[test]
fn a_source_that_is_not_asked_says_why() {
  let (market, program) = open();
  let text = "subscription($n: Int = 1) {\n  price(from: $n) { cents } }";
  let document = program.prepare(text).unwrap();
  let call = document.call(View::default());
  let responses = call.with("n", None::<i32>).responses().run();
  let responses: Vec<_> = responses.map(Response::into_string).collect();
  assert_eq!(responses.len(), 1, "{responses:?}");
  assert!(
    responses[0].contains(r#""locations":[{"line":2,"column":"#),
    "{responses:?}"
  );
  assert!(!responses[0].contains("\"data\""), "{responses:?}");
  assert_eq!(market.begun.load(Ordering::Relaxed), 0);

  let document = program.prepare("subscription { price { cents } }").unwrap();
  let responses = document.call(View::new(99)).responses().run();
  let responses: Vec<_> = responses.map(Response::into_string).collect();
  assert_eq!(responses, [r#"{"errors":[{"message":"internal error"}]}"#]);
}

/// What an event is, is compared with the type that its fields are read off, as any other answer.
#[test]
fn an_event_of_another_row_is_refused_at_the_start() {
  struct Other;
  object!(Other = "Price");
  let sdl = "type Query { one: Int! } type Subscription { p: Price } type Price { cents: Int! }";
  let answers = [
    object("Query", [("one", read(|_: &Root| 1))]),
    object(
      "Subscription",
      [(
        "p",
        source(|_: &Market, _: &(), _| {
          pin(async { Ok::<_, Failure>(stream::iter([Ok::<_, Failure>(Some(Other))])) })
        }),
      )],
    ),
    object("Price", [("cents", read(|price: &Price| price.cents))]),
  ];
  let answers = answers.into_iter().collect::<Answers<Market, K>>();
  let wrong = answers.check(&schema(sdl)).unwrap_err().to_string();
  assert!(wrong.starts_with("`Subscription.p` gives `"), "{wrong}");
}

#[test]
fn a_panic_of_the_source_ends_the_subscription_alone() {
  let (market, program) = open();
  let broken = r#"{"errors":[{"message":"internal error"}]}"#;
  let opening = Heard::new(&program, "subscription { price(from: 66) { cents } }");
  assert_eq!(opening.all(), [broken]);
  let event = Heard::new(&program, "subscription { price(from: 64) { cents } }");
  assert_eq!(event.all(), [r#"{"data":{"price":{"cents":65}}}"#, broken]);
  assert_eq!(market.sources(), 0);
}

/// Dropped while the source is asked, while a call is out, and between two events.
#[test]
fn whoever_goes_takes_the_source_along() {
  let (market, program) = open();
  let mut heard = Heard::new(&program, "subscription { price { late } }");
  assert!(heard.told().is_some());
  assert_eq!(market.sources(), 1);
  market.book().is_shut = true;
  assert!(heard.once().is_pending());
  drop(heard);
  assert_eq!(market.sources(), 0);
}

#[test]
fn a_query_has_one_response_and_a_subscription_is_not_awaited() {
  let (_, program) = open();
  let heard = Heard::new(&program, "{ one }");
  assert_eq!(heard.all(), [r#"{"data":{"one":1}}"#]);
  let document = program.prepare("subscription { price { cents } }").unwrap();
  assert_eq!(
    document.call(View::default()).run().as_str(),
    r#"{"errors":[{"message":"a subscription has more than one response"}]}"#
  );
  // What refuses the operation is its one response.
  let refused = document.call(View::default()).with("no", 1).responses();
  assert_eq!(refused.run().count(), 1);
}

/// Without a runtime: an iterator of events gives one of responses.
#[test]
fn a_program_that_blocks_iterates() {
  let (_, program) = open();
  let document = program.prepare("subscription { listed { late } }").unwrap();
  let responses = document.call(View::default()).responses().run();
  let texts: Vec<_> = responses.map(Response::into_string).collect();
  assert_eq!(
    texts,
    [
      r#"{"data":{"listed":{"late":2}}}"#,
      r#"{"data":{"listed":{"late":4}}}"#,
      r#"{"data":{"listed":{"late":6}}}"#,
    ]
  );
}

#[test]
fn a_table_says_where_a_source_is_missing() {
  let one = object(
    "Query",
    [(
      "one",
      source(|_: &Market, _: &(), _| {
        pin(async { Ok::<_, Failure>(stream::iter([Ok::<_, Failure>(1)])) })
      }),
    )],
  );
  let two = object("Subscription", [("two", read(|_: &Root| 2))]);
  let answers = [one, two].into_iter().collect::<Answers<Market, K>>();
  let schema = schema("type Query { one: Int! } type Subscription { two: Int! }");
  let wrong = answers.check(&schema).unwrap_err();
  assert_eq!(
    wrong.iter().collect::<Vec<_>>(),
    [
      "`Query.one` is one value, and its answer gives a source of events",
      "`Subscription.two` is a source of events, and its answer gives one value",
    ]
  );
}

/// By an interface as well, whose objects a schema of the whole knows.
#[test]
fn a_field_that_can_give_the_root_of_a_subscription_is_refused() {
  struct Events;
  object!(Events = "Subscription");
  let answers = [
    object("Query", [("node", read(|_: &Root| None::<Events>))]),
    object(
      "Subscription",
      [(
        "n",
        source(|_: &Market, _: &(), _| {
          pin(async { Ok::<_, Failure>(stream::iter([Ok::<_, Failure>(1)])) })
        }),
      )],
    ),
  ];
  let sdl = "type Query { node: Node } interface Node { n: Int! }
             type Subscription implements Node { n: Int! }";
  let answers = answers.into_iter().collect::<Answers<Market, K>>();
  let wrong = answers.check(&schema(sdl)).unwrap_err().to_string();
  assert!(
    wrong.starts_with("`Query.node` can give `Subscription`"),
    "{wrong}"
  );
}

/// It panics as it is told of an error.
struct Loud;

impl Resolver for Loud {
  type Context = ();
  type Error = Failure;

  fn report(&self, _: &(), field: &str, _: &(dyn core::error::Error + 'static)) {
    panic!("told of {field}");
  }
}

/// A source that panics as it is dropped.
struct Sticky<S>(S);

impl<S: Stream + Unpin> Stream for Sticky<S> {
  type Item = S::Item;

  fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<S::Item>> {
    self.0.poll_next_unpin(cx)
  }
}

impl<S> Drop for Sticky<S> {
  fn drop(&mut self) {
    if !std::thread::panicking() {
      panic!("a source that does not go quietly");
    }
  }
}

/// Neither changes what a client reads, and neither leaves the operation.
#[test]
fn a_panic_beside_the_end_of_a_source_is_nobodys() {
  let answers = [
    object("Query", [("one", read(|_: &Root| 1))]),
    object(
      "Subscription",
      [
        (
          "cut",
          source(|_: &Loud, _: &(), _| {
            let events = [Ok(1), Err(Failure::internal("the wire is cut"))];
            pin(async { Ok::<_, Failure>(stream::iter(events)) })
          }),
        ),
        (
          "shut",
          source(|_: &Loud, _: &(), _| {
            let shut = Failure::internal("it does not open");
            pin(async { Err::<stream::Empty<Result<i32, Failure>>, _>(shut) })
          }),
        ),
        (
          "sticky",
          source(|_: &Loud, _: &(), _| {
            let events = Sticky(stream::iter([Ok::<_, Failure>(1), Ok(2)]));
            pin(async { Ok::<_, Failure>(events) })
          }),
        ),
      ],
    ),
  ];
  let sdl = "type Query { one: Int } type Subscription { cut: Int! shut: Int! sticky: Int! }";
  let table = answers.into_iter().collect::<Answers<Loud, K>>();
  let program = Program::new(table.check(&schema(sdl)).unwrap(), Loud);
  let broken = r#"{"errors":[{"message":"internal error"}]}"#;
  let rows: [(&str, &[&str]); 3] = [
    ("cut", &[r#"{"data":{"cut":1}}"#, broken]),
    ("shut", &[broken]),
    (
      "sticky",
      &[r#"{"data":{"sticky":1}}"#, r#"{"data":{"sticky":2}}"#],
    ),
  ];
  let responses = |field: &str| {
    let document = program.prepare(&format!("subscription {{ {field} }}"));
    document.unwrap().call(()).responses()
  };
  for (field, expected) in rows {
    let all: Vec<_> = responses(field).run().map(Response::into_string).collect();
    assert_eq!(all, expected, "{field}");
  }
  // Dropped while it is open.
  let mut responses = responses("sticky");
  let mut cx = Context::from_waker(Waker::noop());
  assert!(responses.poll_next_unpin(&mut cx).is_ready());
  drop(responses);
}

/// Runs `row` on a thread of its own, and waits for a while. A row that sleeps for ever fails so.
pub(crate) fn in_time(row: impl FnOnce() + Send + 'static) {
  let (sender, receiver) = std::sync::mpsc::channel();
  let there = std::thread::spawn(move || {
    row();
    sender.send(()).unwrap();
  });
  let ended = receiver.recv_timeout(core::time::Duration::from_secs(30));
  assert!(ended.is_ok() || there.is_finished(), "it sleeps for ever");
  there.join().unwrap();
}

/// A source that is ready each second time that it is asked. In between it wakes who waits, and then
/// parks for something of its own, which takes the token of the thread. It notes each waker.
struct Napping {
  left: i32,
  is_ready: bool,
  wakers: Arc<Mutex<Vec<Waker>>>,
}

impl Stream for Napping {
  type Item = Result<i32, Failure>;

  fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
    let mut wakers = self.wakers.lock().unwrap();
    if !wakers.iter().any(|waker| waker.will_wake(cx.waker())) {
      wakers.push(cx.waker().clone());
    }
    drop(wakers);
    self.is_ready = !self.is_ready;
    if self.is_ready {
      cx.waker().wake_by_ref();
      std::thread::park_timeout(core::time::Duration::from_secs(5));
      return Poll::Pending;
    }
    self.left -= 1;
    Poll::Ready((self.left >= 0).then_some(Ok(self.left)))
  }
}

/// A wake is not lost where a source parks inside of its poll, and all responses have one waker.
#[test]
fn a_thread_hears_a_wake_though_a_source_has_slept_there() {
  in_time(|| {
    let wakers = Arc::new(Mutex::new(Vec::new()));
    let noted = Mutex::new(Arc::clone(&wakers));
    let answers = [
      object("Query", [("one", read(|_: &Root| 1))]),
      object(
        "Subscription",
        [(
          "n",
          source(move |_: &Market, _: &(), _| {
            let napping = Napping {
              left: 1_000,
              is_ready: false,
              wakers: Arc::clone(&noted.lock().unwrap()),
            };
            pin(async { Ok::<_, Failure>(napping) })
          }),
        )],
      ),
    ];
    let sdl = "type Query { one: Int } type Subscription { n: Int! }";
    let table = answers.into_iter().collect::<Answers<Market, K>>();
    let program = Program::new(table.check(&schema(sdl)).unwrap(), Market::default());
    let document = program.prepare("subscription { n }").unwrap();
    let responses = document.call(View::default()).responses().run();
    assert_eq!(responses.count(), 1_000);
    assert_eq!(wakers.lock().unwrap().len(), 1);
  });
}

/// It panics as it is dropped, which is where the last clone of its failure goes.
#[derive(Debug)]
struct LoudCause;

impl core::fmt::Display for LoudCause {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("loud")
  }
}

impl core::error::Error for LoudCause {}

impl Drop for LoudCause {
  fn drop(&mut self) {
    panic!("a cause that does not go quietly");
  }
}

/// The error keeps its code, and one below an event stays that event's. The failure of one parent
/// lives beside the value of the other, and goes with it.
#[test]
fn a_cause_that_panics_changes_no_response() {
  let torn = || Failure::internal(LoudCause).with_code("TORN");
  let answers = [
    object("Query", [("one", read(|_: &Root| 1))]),
    object(
      "Subscription",
      [
        (
          "cut",
          source(move |_: &Market, _: &(), _| {
            pin(async move { Ok::<_, Failure>(stream::iter([Ok(1), Err(torn())])) })
          }),
        ),
        (
          "shut",
          source(move |_: &Market, _: &(), _| {
            pin(async move { Err::<stream::Empty<Result<i32, Failure>>, _>(torn()) })
          }),
        ),
        (
          "prices",
          source(|_: &Market, _: &(), _| {
            let prices = |from| vec![Price { cents: from }, Price { cents: from + 1 }];
            pin(
              async move { Ok::<_, Failure>(stream::iter([1, 5].map(prices).map(Ok::<_, Failure>))) },
            )
          }),
        ),
      ],
    ),
    object(
      "Price",
      [
        (
          "now",
          now(
            move |_: &Market, price: &Price, _: &(), _| match price.cents {
              2 => Err(torn()),
              cents => Ok(cents),
            },
          ),
        ),
        (
          "level",
          level(move |_: &Market, prices: Level<'_, Price>, _: &(), _| {
            pin(async move {
              Ok::<_, Failure>(prices.try_map(|price| match price.cents {
                2 => Err(torn()),
                cents => Ok(Some(Price { cents })),
              }))
            })
          }),
        ),
      ],
    ),
  ];
  let sdl = "type Query { one: Int }
             type Subscription { cut: Int! shut: Int! prices: [Price!]! }
             type Price { now: Int level: Price }";
  let table = answers.into_iter().collect::<Answers<Market, K>>();
  let program = Program::new(table.check(&schema(sdl)).unwrap(), Market::default());
  let told = |text: &str| -> Vec<String> {
    let document = program.prepare(text).unwrap();
    let responses = document.call(View::default()).responses().run();
    responses.map(Response::into_string).collect()
  };
  let torn = r#"{"errors":[{"message":"internal error","extensions":{"code":"TORN"}}]}"#;
  assert_eq!(told("subscription { shut }"), [torn]);
  assert_eq!(
    told("subscription { cut }"),
    [r#"{"data":{"cut":1}}"#, torn]
  );
  let prices = told("subscription { prices { now level { now } } }");
  assert_eq!(prices.len(), 2, "{prices:?}");
  assert_eq!(prices[0].matches(r#""code":"TORN""#).count(), 2);
  assert!(
    prices[0]
      .ends_with(r#""data":{"prices":[{"now":1,"level":{"now":1}},{"now":null,"level":null}]}}"#),
    "{}",
    prices[0]
  );
  assert_eq!(
    prices[1],
    r#"{"data":{"prices":[{"now":5,"level":{"now":5}},{"now":6,"level":{"now":6}}]}}"#
  );
}
