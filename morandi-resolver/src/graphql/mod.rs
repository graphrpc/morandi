//! The half for GraphQL: answers are compared with a [`Schema`].
//!
//! [`Answers::check`] is where it begins. It makes a [`Table`], or says where the answers and the
//! schema do not agree.

use core::fmt;
use std::{format, sync::Arc};

use morandi_compiler::schema::{RootOperation, TypeId, is_reserved};

use crate::{
  Answers, Kind, Mismatches, Resolver, Shared,
  table::{Table as Rows, check::Served},
};

pub use morandi_compiler::schema::Schema;

mod served;
#[cfg(test)]
mod tests;
#[cfg_attr(
  not(test),
  expect(dead_code, reason = "a program asks for them, once there is one")
)]
mod value;
#[cfg_attr(
  not(test),
  expect(dead_code, reason = "a program asks for them, once there is one")
)]
mod written;

/// The answers of a program and the schema that they agree with, as one value.
///
/// A field is found by its number in that schema, so the two never part. A clone is a count. A table
/// goes to every thread in either kind of program, so the cores of a server can share one.
///
/// ```
/// use std::sync::Arc;
///
/// use morandi_parser::graphql::Syntactic;
/// use morandi_resolver::{Answers, Failure, Resolver, Root, graphql::Schema, object, read};
///
/// struct Clock;
///
/// impl Resolver for Clock {
///   type Context = ();
///   type Error = Failure;
/// }
///
/// let text = "type Query { hour: Int! minute: Int! }";
/// let parsed = Syntactic::new().type_system_document(text, &mut ()).unwrap();
/// let schema = Arc::new(Schema::build(parsed.document()).unwrap());
///
/// let hour = || object("Query", [("hour", read(|_: &Root| 7))]);
/// let answers: Answers<Clock> = [hour()].into_iter().collect();
/// let wrong = answers.check(&schema).unwrap_err();
/// assert_eq!(wrong.to_string(), "nothing answers `Query.minute`");
///
/// let minute = object("Query", [("minute", read(|_: &Root| 30))]);
/// let answers: Answers<Clock> = [hour(), minute].into_iter().collect();
/// let table = answers.check(&schema).unwrap();
/// assert_eq!(format!("{table:?}"), "[Query.hour, Query.minute]");
/// ```
pub struct Table<R: Resolver, K: Kind = Shared> {
  schema: Arc<Schema>,
  rows: Arc<Rows<R, K>>,
}

impl<R: Resolver, K: Kind> Clone for Table<R, K> {
  fn clone(&self) -> Self {
    Self {
      schema: Arc::clone(&self.schema),
      rows: Arc::clone(&self.rows),
    }
  }
}

/// Prints the fields that it answers.
impl<R: Resolver, K: Kind> fmt::Debug for Table<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Debug::fmt(&self.rows, f)
  }
}

impl<R: Resolver, K: Kind> Answers<R, K> {
  /// The table that these are for `schema`, or the disagreements between the two.
  ///
  /// What introspection reads needs no answer. A schema with a subscription is refused: no answer
  /// gives a source of events yet.
  pub fn check(self, schema: &Arc<Schema>) -> Result<Table<R, K>, Mismatches> {
    if let Some(events) = schema.root(RootOperation::Subscription) {
      return Err(no_source(schema, events));
    }
    let rows = self.against(&Served::from(&**schema))?;
    Ok(Table {
      schema: Arc::clone(schema),
      rows: Arc::new(rows),
    })
  }
}

/// A mismatch for each field of `events`, the type of a subscription's root.
fn no_source(schema: &Schema, events: TypeId) -> Mismatches {
  let of = schema.name(schema.type_def(events).name());
  let fields = schema.field_rows(events);
  let fields = fields.map(|(_, field)| schema.name(field.name()));
  let fields = fields.filter(|name| !is_reserved(name.as_bytes()));
  let line = |name| format!("`{of}.{name}` is a source of events, and no answer gives one");
  Mismatches(fields.map(line).collect())
}
