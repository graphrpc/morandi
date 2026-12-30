//! What a query does over a table, in a program whose values stay on one thread.

/// The kind of every program here.
pub(crate) type K = morandi_resolver::Local;

mod graphql;

/// Arguments that cannot leave their thread are lent to each parent, as one value.
#[test]
fn arguments_may_hold_what_stays_on_its_thread() {
  use std::{cell::Cell, rc::Rc};

  use futures_util::FutureExt as _;
  use graphql::shop::schema;
  use morandi_resolver::{
    Answers, Arguments, Failure, Fields, Member, Resolver, Root, graphql::Program, now, object,
  };

  struct Clerk;
  impl Resolver for Clerk {
    type Context = ();
    type Error = Failure;
  }

  struct Row;
  object!(Row = "Row");

  struct Tally {
    from: i32,
    lent: Rc<Cell<i32>>,
  }
  impl Arguments<K> for Tally {
    fn describe() -> Vec<Member<K>> {
      vec![Member::of::<i32>("from")]
    }

    fn read(written: &Fields<K>) -> Result<Self, Failure> {
      let from = written.get("from")?;
      Ok(Self {
        from,
        lent: Rc::default(),
      })
    }
  }

  let schema = schema("type Query { rows: [Row!]! } type Row { tally(from: Int!): Int! }");
  let rows = now(|_: &Clerk, _: &Root, _: &(), _| Ok::<_, Failure>(vec![Row, Row, Row]));
  let tally = now(|_: &Clerk, _: &Row, args: &Tally, _| {
    args.lent.set(args.lent.get() + 1);
    Ok::<_, Failure>(args.from + args.lent.get())
  });
  let answers = [
    object("Query", [("rows", rows)]),
    object("Row", [("tally", tally)]),
  ];
  let table = answers.into_iter().collect::<Answers<Clerk, K>>();
  let program = Program::new(table.check(&schema).unwrap(), Clerk);
  let document = program.prepare("{ rows { tally(from: 5) } }").unwrap();
  let response = document.call(()).now_or_never().unwrap();
  assert_eq!(
    response.as_str(),
    r#"{"data":{"rows":[{"tally":6},{"tally":7},{"tally":8}]}}"#
  );
}

/// Nothing in a local program is asked for `Send` or `Sync`: a shop, its context, its error, the
/// closures of its table, its futures and its sources each have an `Rc`. It blocks, so it runs
/// without a runtime.
#[test]
fn everything_may_stay_on_its_thread() {
  use std::{
    cell::{Cell, RefCell},
    fmt,
    rc::Rc,
  };

  use futures_util::{StreamExt as _, stream};
  use graphql::shop::schema;
  use morandi_resolver::{
    Answers, Cx, Failure, Level, Resolver, Root, Source, blocking, graphql::Program, lend, level,
    now, object, pin, read, root, source,
  };

  #[derive(Debug)]
  struct Torn(Rc<str>);
  impl fmt::Display for Torn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      write!(f, "{} is torn", self.0)
    }
  }
  impl std::error::Error for Torn {}
  impl From<Torn> for Failure {
    fn from(torn: Torn) -> Self {
      Self::internal_text(&torn)
    }
  }

  struct Shop {
    told: RefCell<Vec<String>>,
  }
  impl Resolver for Shop {
    type Context = Rc<str>;
    type Error = Torn;

    fn report(&self, _: &Rc<str>, field: &str, error: &(dyn std::error::Error + 'static)) {
      self.told.borrow_mut().push(format!("{field}: {error}"));
    }
  }

  struct Row {
    name: Rc<str>,
    length: i32,
  }
  object!(Row = "Row");

  impl Shop {
    async fn row(&self, cx: Cx<'_, Self>) -> Result<Row, Torn> {
      let name = Rc::clone(cx.context());
      std::future::ready(()).await;
      let length = i32::try_from(name.len()).unwrap();
      Ok(Row { name, length })
    }

    async fn rows(&self, cx: Cx<'_, Self>) -> Result<Source<Row, Torn, K>, Torn> {
      let name = Rc::clone(cx.context());
      let row = move |length| {
        Ok(Row {
          name: Rc::clone(&name),
          length,
        })
      };
      Ok(stream::iter(1..3).map(row).boxed_local())
    }
  }

  let asked = Rc::new(Cell::new(0));
  let count = || {
    let asked = Rc::clone(&asked);
    move || {
      asked.set(asked.get() + 1);
      asked.get()
    }
  };
  let schema = schema(
    "type Query { row: Row! torn: Int }
     type Subscription { rows: Row! }
     type Row { name: String! length: Int! asked: Int! level: Int! blocking: Int! }",
  );
  let (one, two, three, four, five, six) = (count(), count(), count(), count(), count(), count());
  let answers = [
    object(
      "Query",
      [
        (
          "row",
          root(move |shop: &Shop, _: &(), cx| {
            one();
            pin(shop.row(cx))
          }),
        ),
        (
          "torn",
          now(|_: &Shop, _: &Root, _: &(), _| Err::<i32, _>(Torn("the disk".into()))),
        ),
      ],
    ),
    object(
      "Subscription",
      [(
        "rows",
        source(move |shop: &Shop, _: &(), cx| {
          six();
          pin(shop.rows(cx))
        }),
      )],
    ),
    object(
      "Row",
      [
        (
          "name",
          read(move |row: &Row| {
            two();
            row.name.to_string()
          }),
        ),
        (
          "length",
          lend(move |row: &Row| {
            three();
            &row.length
          }),
        ),
        (
          "asked",
          now(move |_: &Shop, _: &Row, _: &(), _| Ok::<_, Torn>(four().min(1))),
        ),
        (
          "level",
          level(move |_: &Shop, rows: Level<'_, Row>, _: &(), _| {
            let kept = Rc::new(five());
            pin(async move {
              std::future::ready(()).await;
              Ok::<_, Torn>(rows.map(|row| row.length.min(*kept)))
            })
          }),
        ),
        (
          "blocking",
          blocking(|_: &Shop, rows: Level<'_, Row>, _: &(), _| {
            Ok::<_, Torn>(rows.map(|row| row.length))
          }),
        ),
      ],
    ),
  ];
  let table = answers.into_iter().collect::<Answers<Shop, K>>();
  let shop = Shop {
    told: RefCell::default(),
  };
  let program = Program::new(table.check(&schema).unwrap(), shop);
  let ada: Rc<str> = "ada".into();
  let query = program
    .prepare("{ row { name length asked level blocking } torn }")
    .unwrap();
  let response = query.call(Rc::clone(&ada)).run();
  assert!(
    response.as_str().ends_with(
      r#""data":{"row":{"name":"ada","length":3,"asked":1,"level":3,"blocking":3},"torn":null}}"#
    ),
    "{response}"
  );
  assert!(!response.as_str().contains("disk"), "{response}");
  let events = program
    .prepare("subscription { rows { name length } }")
    .unwrap();
  let events = events.call(ada).responses().run();
  let events: Vec<_> = events.map(|response| response.to_string()).collect();
  assert_eq!(
    events,
    [
      r#"{"data":{"rows":{"name":"ada","length":1}}}"#,
      r#"{"data":{"rows":{"name":"ada","length":2}}}"#,
    ]
  );
  assert_eq!(asked.get(), 10);
}
