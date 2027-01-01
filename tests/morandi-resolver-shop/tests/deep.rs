//! A schema whose default nests deeper than a schema's text may by itself, in each kind of program.

use morandi_resolver::{Cx, Failure, Resolver, graphql::schema};

morandi_resolver::schema!(mod shared = "deep_shared.rs");
morandi_resolver::schema!(mod local = "deep_local.rs");
morandi_resolver::schema!(mod blocking = "deep_blocking.rs");

struct Shop;

impl Resolver for Shop {
  type Context = ();
  type Error = Failure;
}

/// How many nodes the argument that is printed as `args` holds.
fn nodes(args: &impl core::fmt::Debug) -> Result<i32, Failure> {
  let found = format!("{args:?}").matches("Node {").count();
  Ok(i32::try_from(found).unwrap_or(-1))
}

impl shared::QueryResolver for Shop {
  async fn depth(&self, args: &shared::QueryDepthArgs, _: Cx<'_, Self>) -> Result<i32, Failure> {
    nodes(args)
  }
}

impl local::QueryResolver for Shop {
  async fn depth(&self, args: &local::QueryDepthArgs, _: Cx<'_, Self>) -> Result<i32, Failure> {
    nodes(args)
  }
}

impl blocking::QueryResolver for Shop {
  fn depth(&self, args: &blocking::QueryDepthArgs, _: Cx<'_, Self>) -> Result<i32, Failure> {
    nodes(args)
  }
}

#[test]
fn a_deep_default_is_served_in_each_kind_of_program() {
  macro_rules! each {
    ($($kind:ident)+) => {$(
      let program = $kind::graphql(Shop).expect(stringify!($kind));
      let query = program.prepare("{ depth }").expect("the query is valid");
      let told = query.call(()).run();
      assert_eq!(told.as_str(), r#"{"data":{"depth":24}}"#, stringify!($kind));
      // A text from elsewhere is held to the limit as before.
      assert!(schema($kind::SDL).is_err(), stringify!($kind));
    )+};
  }
  each!(shared local blocking);
}
