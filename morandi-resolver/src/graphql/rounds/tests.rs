use std::{collections::BTreeSet, sync::Arc};

use morandi_proto::{Executor, Leaf, Limits, Owned, Values, coerce::Coerced};
use morandi_compiler::schema::Schema;
use morandi_parser::{graphql::Syntactic, lexer::tokora::utils::IntoComponents as _};

use super::Positions;
use crate::{
  Answers, Failure, Resolver, Shared, Utf8Bytes, Value,
  graphql::{Program, value::Datum},
  object, read,
};

struct Nobody;

impl Resolver for Nobody {
  type Context = ();
  type Error = Failure;
}

/// A list of an `A` and a `B`, of which `first` comes first.
struct Hits {
  first: &'static str,
}

impl Values for Hits {
  type Value = Datum<Shared>;

  fn is_null(&self, _: &Self::Value) -> bool {
    false
  }

  fn as_bool(&self, _: &Self::Value) -> Option<bool> {
    None
  }

  fn as_str<'a>(&'a self, _: &'a Self::Value) -> Option<&'a str> {
    None
  }

  fn list_len(&self, _: &Self::Value) -> Option<usize> {
    Some(2)
  }

  fn list_item(&mut self, _: &Self::Value, index: usize) -> Self::Value {
    let name = match (index, self.first) {
      (0, name) => name,
      (_, "A") => "B",
      (_, _) => "A",
    };
    Datum::Answered(Value::Enum(name))
  }

  fn type_name<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str> {
    match value {
      Datum::Answered(Value::Enum(name)) => Some(name),
      _ => None,
    }
  }

  fn coerce_leaf(&mut self, value: Self::Value, _: Leaf<'_>) -> Option<Self::Value> {
    Some(value)
  }

  fn variable(&mut self, _: &str) -> Option<Self::Value> {
    None
  }
}

fn schema(sdl: &str) -> Arc<Schema> {
  let parsed = Syntactic::new().type_system_document(sdl, &mut ());
  Arc::new(Schema::build(parsed.unwrap().document()).unwrap())
}

/// Each start of an executor is an execution, as each event of a subscription is, and it numbers the
/// fields as their objects come. So a number can be another field's in the next one, and a field
/// keeps its position all the same.
#[test]
fn a_number_is_looked_up_in_its_own_execution() {
  let sdl = "type Query { hits: [Hit!]! } union Hit = A | B type A { a: Int } type B { b: Int }";
  let text = Utf8Bytes::from_static("{ hits { ... on A { a } ... on B { b } } }");
  let parsed = Syntactic::new().executable_document(&text, &mut ());
  let document = Arc::new(parsed.unwrap().into_components().document);
  let holder = Owned::new(schema(sdl), document, text).unwrap();
  let mut executor = Executor::from_holder(holder, Limits::new());

  // Nothing of it is asked, for no field here has an argument to read.
  let answers = [object("Query", [("x", read(|_: &crate::Root| 1))])];
  let answers = answers.into_iter().collect::<Answers<Nobody>>();
  let table = answers.check(&schema("type Query { x: Int }")).unwrap();
  let program = Program::new(table, Nobody);

  let mut positions = Positions::<Shared>::default();
  let mut seen = BTreeSet::new();
  for first in ["A", "B"] {
    let mut hits = Hits { first };
    executor.start(&mut hits, None, Datum::Root).unwrap();
    while let Some(field) = executor.poll_resolve(&mut hits) {
      let known = positions.known.len() as u64;
      let position = positions.of(program.parts(), &Coerced::new(), &field);
      // The first one to come by leaves its mark.
      let (mark, _) = position.unwrap().level.get_or_insert((known, 0));
      seen.insert((field.name().to_owned(), *mark));
      let id = field.id();
      executor.handle_resolved(&mut hits, id, Datum::Root);
    }
  }
  let seen: Vec<_> = seen.iter().map(|(name, mark)| (&**name, *mark)).collect();
  assert_eq!(seen, [("a", 1), ("b", 2), ("hits", 0)]);
}
