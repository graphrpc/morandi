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

/// `run` sleeps until another thread has the answer. A stream of events goes to another thread too.
#[test]
fn a_thread_waits_for_what_another_one_answers() {
  use std::{thread, time::Duration};

  use futures_util::StreamExt as _;
  use graphql::shop::{asked, open};

  let (shop, program) = open();
  shop.shut("slow");
  let there = shop.clone();
  let opener = thread::spawn(move || {
    // It comes behind the first poll in nearly every run, and both orders are right.
    thread::sleep(Duration::from_millis(20));
    there.open("slow");
  });
  assert_eq!(
    asked(&program, "{ slow }").run().as_str(),
    r#"{"data":{"slow":1}}"#
  );
  opener.join().unwrap();
  let mut responses = asked(&program, "{ slow }").responses();
  let next = thread::spawn(move || responses.next_now()).join().unwrap();
  assert_eq!(next.as_deref(), Some(r#"{"data":{"slow":1}}"#));

  trait NextNow {
    fn next_now(&mut self) -> Option<String>;
  }
  impl<S: futures_util::Stream<Item = morandi_resolver::graphql::Response> + Unpin> NextNow for S {
    fn next_now(&mut self) -> Option<String> {
      let next = futures_util::FutureExt::now_or_never(self.next())?;
      next.map(morandi_resolver::graphql::Response::into_string)
    }
  }
}

/// The lines that a build writes for a subscription, over any shop that has its trait.
#[test]
fn a_source_is_answered_by_a_trait() {
  use futures_util::{StreamExt as _, TryStreamExt as _, stream};
  use graphql::shop::schema;
  use morandi_resolver::{
    Answers, Cx, Failure, ObjectAnswers, Resolver, Root, Source, arguments, graphql::Program,
    object, pin, read, source,
  };

  struct Upto {
    to: i32,
  }
  arguments!(Upto { to: "to" });

  trait SubscriptionResolver: Resolver {
    fn count(
      &self,
      args: &Upto,
      cx: Cx<'_, Self>,
    ) -> impl Future<Output = Result<Source<i32, Self::Error>, Self::Error>> + Send;
  }

  fn subscription<R>() -> ObjectAnswers<R>
  where
    R: SubscriptionResolver + Send + Sync,
    R::Context: Send + Sync,
  {
    object(
      "Subscription",
      [(
        "count",
        source(|shop: &R, args: &Upto, cx| {
          pin(SubscriptionResolver::count(shop, args, cx.wanting()))
        }),
      )],
    )
  }

  struct Shop;
  struct Problem(&'static str);
  impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
      Self::new(problem.0)
    }
  }
  impl Resolver for Shop {
    type Context = ();
    type Error = Problem;
  }
  impl SubscriptionResolver for Shop {
    async fn count(&self, args: &Upto, _: Cx<'_, Self>) -> Result<Source<i32, Problem>, Problem> {
      let numbers = stream::iter(1..=args.to).map(Ok::<_, &'static str>);
      Ok(numbers.map_err(Problem).boxed())
    }
  }

  let answers = [
    object("Query", [("one", read(|_: &Root| 1))]),
    subscription(),
  ];
  let schema = schema("type Query { one: Int } type Subscription { count(to: Int!): Int! }");
  let table = answers.into_iter().collect::<Answers<Shop>>();
  let program = Program::new(table.check(&schema).unwrap(), Shop);
  let document = program.prepare("subscription { count(to: 3) }").unwrap();
  let responses = document.call(()).responses().run();
  let responses: Vec<_> = responses.map(|response| response.to_string()).collect();
  assert_eq!(
    responses,
    [
      r#"{"data":{"count":1}}"#,
      r#"{"data":{"count":2}}"#,
      r#"{"data":{"count":3}}"#
    ]
  );
}

/// Whoever has the responses is woken, and not the thread that has begun them.
#[test]
fn an_iterator_of_responses_goes_to_another_thread() {
  use std::{
    pin::Pin,
    task::{Context, Poll},
    thread,
    time::Duration,
  };

  use futures_util::Stream;
  use graphql::{events::in_time, shop::schema};
  use morandi_resolver::{
    Answers, Failure, Resolver, Root, graphql::Program, object, pin, read, source,
  };

  struct Clerk;
  impl Resolver for Clerk {
    type Context = ();
    type Error = Failure;
  }

  /// It is ready each second time that it is asked, and a while before that it wakes who waits.
  struct Slow {
    left: i32,
    is_ready: bool,
  }

  impl Stream for Slow {
    type Item = Result<i32, Failure>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
      self.is_ready = !self.is_ready;
      if self.is_ready {
        let waker = cx.waker().clone();
        thread::spawn(move || {
          thread::sleep(Duration::from_millis(20));
          waker.wake();
        });
        return Poll::Pending;
      }
      self.left -= 1;
      Poll::Ready((self.left >= 0).then_some(Ok(self.left)))
    }
  }

  let slow = source(|_: &Clerk, _: &(), _| {
    let slow = Slow {
      left: 3,
      is_ready: false,
    };
    pin(async { Ok::<_, Failure>(slow) })
  });
  let answers = [
    object("Query", [("one", read(|_: &Root| 1))]),
    object("Subscription", [("n", slow)]),
  ];
  let schema = schema("type Query { one: Int } type Subscription { n: Int! }");
  let table = answers.into_iter().collect::<Answers<Clerk>>();
  let program = Program::new(table.check(&schema).unwrap(), Clerk);
  let document = program.prepare("subscription { n }").unwrap();
  let mut responses = document.call(()).responses().run();
  assert!(responses.next().is_some());
  in_time(move || assert_eq!(responses.count(), 2));
}
