//! What is `@deprecated` in a schema is no warning in the file that the build writes: whoever includes that
//! can write nothing into it.

#![deny(warnings)]

use futures_util::{StreamExt as _, stream};
use morandi_resolver::{Cx, Failure, Resolver, Source};

morandi_resolver::schema!(mod generated = "deprecated.rs");
use generated::*;

struct Shop;

impl Resolver for Shop {
  type Context = ();
  type Error = Failure;
}

impl QueryResolver for Shop {
  async fn plain(&self, args: &QueryPlainArgs, _: Cx<'_, Self>) -> Result<Option<i32>, Failure> {
    Ok(args.now())
  }

  async fn file(&self, _: &QueryFileArgs, _: Cx<'_, Self>) -> Result<Option<i32>, Failure> {
    Ok(None)
  }

  async fn given(&self, args: &QueryGivenArgs, _: Cx<'_, Self>) -> Result<Option<i32>, Failure> {
    Ok(args.by().and_then(Given::now))
  }

  async fn root(&self, _: Cx<'_, Self>) -> Result<Option<i32>, Failure> {
    Ok(Some(1))
  }

  async fn thing(&self, _: ThingCx<'_, Self>) -> Result<Option<Thing>, Failure> {
    Ok(Some(Thing::new("t")))
  }

  async fn node(&self, _: NodeCx<'_, Self>) -> Result<Option<NodeValue>, Failure> {
    Ok(Some(NodeValue::Thing(Thing::new("n"))))
  }
}

impl SubscriptionResolver for Shop {
  async fn event(
    &self,
    _: &SubscriptionEventArgs,
    _: Cx<'_, Self>,
  ) -> Result<Source<Option<i32>>, Failure> {
    Ok(stream::iter([Ok(Some(1))]).boxed())
  }
}

impl ThingResolver for Shop {
  fn asked(&self, _: &Thing, _: Cx<'_, Self>) -> Result<Option<i32>, Failure> {
    Ok(Some(2))
  }
}

/// The file compiles with every warning an error, and what is deprecated is answered as all else is.
#[test]
fn what_is_deprecated_is_no_warning() {
  let program = generated::graphql(Shop).unwrap_or_else(|refused| panic!("{refused:?}"));
  let told = |query: &str| {
    let query = program.prepare(query).expect("the query is valid");
    let responses = query.call(()).responses().run();
    responses
      .map(|response| response.into_string())
      .collect::<String>()
  };
  assert_eq!(
    told(
      "{ plain(now: 4, old: 5) given(by: { now: 6, old: 7 }) root thing { id old asked shade } node { old } }"
    ),
    r#"{"data":{"plain":4,"given":6,"root":1,"thing":{"id":"t","old":null,"asked":2,"shade":null},"node":{"old":null}}}"#
  );
  assert_eq!(
    told("subscription { event(old: 1) }"),
    r#"{"data":{"event":1}}"#
  );
}
