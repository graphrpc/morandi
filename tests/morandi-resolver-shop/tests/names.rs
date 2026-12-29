//! End-to-end compilation and execution of generated resolver code whose schema defines an
//! unimplemented interface and types/fields matching generated parameter and local names.

use std::{
  future::Future,
  pin::pin,
  task::{Context, Poll, Waker},
};

use morandi_resolver::{Answers, Cx, Each, Failure, Level, Resolver, graphql::Program};
use vitrina::Presence;

morandi_resolver::schema!(mod generated = "names.rs");
use generated::*;

const SDL: &str = include_str!(concat!(env!("OUT_DIR"), "/names.graphql"));

#[derive(Default)]
struct NamesShop;

impl Resolver for NamesShop {
  type Context = ();
  type Error = Failure;
}

impl QueryResolver for NamesShop {
  async fn empty(
    &self,
    _: EmptyCx<'_, Self>,
  ) -> ::core::result::Result<::core::option::Option<EmptyValue>, Failure> {
    Ok(None)
  }

  async fn row(
    &self,
    _: RCx<'_, Self>,
  ) -> ::core::result::Result<::core::option::Option<R>, Failure> {
    Ok(Some(R::new(10, 1, 2, 3, 4, 5, 6)))
  }

  async fn lookup(
    &self,
    args: &QueryLookupArgs,
    _: Cx<'_, Self>,
  ) -> ::core::result::Result<i32, Failure> {
    let base = match args.key() {
      K::Id(id) => i32::try_from(id.len()).unwrap_or(0),
      K::Name(name) => i32::try_from(name.len()).unwrap_or(0) * 10,
    };
    let bonus = match args.note() {
      Presence::Absent => 0,
      Presence::Null => 1,
      Presence::Value(text) => i32::try_from(text.len()).unwrap_or(0),
    };
    Ok(base + bonus)
  }

  async fn item(
    &self,
    _: OptionCx<'_, Self>,
  ) -> ::core::result::Result<::core::option::Option<Option>, Failure> {
    Ok(Some(Option::new(42)))
  }

  async fn status(&self, _: ResultCx<'_, Self>) -> ::core::result::Result<Result, Failure> {
    Ok(Result::new(true))
  }
}

impl RResolver for NamesShop {
  fn live(
    &self,
    parent: &R,
    args: &RLiveArgs,
    _: Cx<'_, Self>,
  ) -> ::core::result::Result<i32, Failure> {
    Ok(parent.value() + args.args() + args.cx())
  }

  async fn batch(
    &self,
    parents: Level<'_, R>,
    _: Cx<'_, Self>,
  ) -> ::core::result::Result<Each<i32>, Failure> {
    Ok(parents.map(|p| p.row() + p.shop()))
  }

  fn slow(
    &self,
    parents: Level<'_, R>,
    _: Cx<'_, Self>,
  ) -> ::core::result::Result<Each<i32>, Failure> {
    Ok(parents.map(|p| p.parent() + p.parents()))
  }
}

fn done<F: Future>(future: F) -> F::Output {
  let (mut future, mut cx) = (pin!(future), Context::from_waker(Waker::noop()));
  loop {
    if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
      return output;
    }
  }
}

#[test]
fn colliding_schema_names_and_empty_interface_compile_and_execute() {
  let answers: Answers<NamesShop> = answers::<NamesShop>().collect();
  let table = answers
    .check(&morandi_resolver_shop::schema(SDL))
    .expect("generated schema and table match");
  let program = Program::new(table, NamesShop);
  let query = program
    .prepare(
      r#"{
        empty { id }
        row { value row cx parent parents args shop live(args: 3, cx: 4) batch slow }
        lookup(key: { id: "abc" }, note: "xy")
        item { value }
        status { ok }
      }"#,
    )
    .expect("query is valid");
  let told = done(query.call(())).as_str().to_owned();
  assert_eq!(
    told,
    r#"{"data":{"empty":null,"row":{"value":10,"row":1,"cx":2,"parent":3,"parents":4,"args":5,"shop":6,"live":17,"batch":7,"slow":7},"lookup":5,"item":{"value":42},"status":{"ok":true}}}"#
  );
}
