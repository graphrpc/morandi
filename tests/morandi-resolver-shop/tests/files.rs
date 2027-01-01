//! A schema whose scalar of a file is not called `Upload`, and whose types are called as crates are.

// What the build adds to a name of the schema keeps its case.
#![allow(non_camel_case_types)]

use morandi_resolver::{Cx, Each, Failure, IntoText as _, Level, Presence, Resolver};

morandi_resolver::schema!(mod generated = "files.rs");

struct Shop;

impl Resolver for Shop {
  type Context = ();
  type Error = Failure;
}

impl generated::QueryResolver for Shop {
  async fn size(&self, _: &generated::QuerySizeArgs, _: Cx<'_, Self>) -> Result<i32, Failure> {
    Ok(1)
  }

  async fn sizes(&self, _: &generated::QuerySizesArgs, _: Cx<'_, Self>) -> Result<i32, Failure> {
    Ok(2)
  }

  async fn core(&self, _: generated::coreCx<'_, Self>) -> Result<Option<generated::core>, Failure> {
    Ok(Some(generated::core::new("c")))
  }

  async fn resolver(
    &self,
    _: generated::morandi_resolverCx<'_, Self>,
  ) -> Result<Option<generated::morandi_resolver>, Failure> {
    Ok(Some(generated::morandi_resolver::new()))
  }
}

impl generated::morandi_resolverResolver for Shop {
  async fn of(
    &self,
    parents: Level<'_, generated::morandi_resolver>,
    args: &generated::morandi_resolverOfArgs,
    _: generated::morandi_reactorCx<'_, Self>,
  ) -> Result<Each<Option<generated::morandi_reactor>>, Failure> {
    Ok(parents.map(|_| Some(generated::morandi_reactor::new(args.id()))))
  }
}

/// The answers agree with the schema, and one of its files is still refused what is none.
#[test]
fn a_file_has_the_name_that_its_schema_gives_it() {
  let program = generated::graphql(Shop).unwrap_or_else(|refused| panic!("{refused:?}"));
  let told = |query: &str| {
    let query = program.prepare(query).expect("the query is valid");
    let responses = query.call(()).responses().run();
    responses
      .map(|response| response.into_string())
      .collect::<String>()
  };
  assert_eq!(
    told(r#"{ core { id } resolver { of(id: "r") { id } std { id } } }"#),
    r#"{"data":{"core":{"id":"c"},"resolver":{"of":{"id":"r"},"std":null}}}"#
  );
  let refused = told(r#"{ size(file: "a text") }"#);
  assert!(refused.contains("expected a file"), "{refused}");
}

/// A text that may be absent is given as any other.
#[test]
fn a_text_that_is_present() {
  assert_eq!(
    "a note".into_present(),
    Presence::Value("a note".into_text())
  );
}
