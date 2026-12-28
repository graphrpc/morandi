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
