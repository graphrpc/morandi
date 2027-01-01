//! The half for GraphQL: a program answers operations over its table, in process.
//!
//! ```
//! use std::sync::Arc;
//!
//! use futures_util::FutureExt as _;
//! use morandi_parser::graphql::Syntactic;
//! use morandi_resolver::{
//!   Answers, Failure, Resolver, arguments,
//!   graphql::{Program, Schema},
//!   object, pin, read, root,
//! };
//!
//! struct Product {
//!   id: String,
//! }
//! object!(Product = "Product");
//!
//! struct ById {
//!   id: String,
//! }
//! arguments!(ById { id: "id" });
//!
//! struct Shop;
//!
//! impl Resolver for Shop {
//!   type Context = ();
//!   type Error = Failure;
//! }
//!
//! impl Shop {
//!   async fn product(&self, args: &ById) -> Result<Option<Product>, Failure> {
//!     Ok((args.id != "none").then(|| Product { id: args.id.clone() }))
//!   }
//! }
//!
//! let answers: Answers<Shop> = [
//!   object("Query", [("product", root(|shop: &Shop, args: &ById, _| pin(shop.product(args))))]),
//!   object("Product", [("id", read(|product: &Product| product.id.clone()))]),
//! ]
//! .into_iter()
//! .collect();
//!
//! let text = "type Query { product(id: ID!): Product } type Product { id: ID! }";
//! let parsed = Syntactic::new().type_system_document(text, &mut ()).unwrap();
//! let schema = Arc::new(Schema::build(parsed.document()).unwrap());
//! let shop = Program::new(answers.check(&schema).unwrap(), Shop);
//!
//! // Once, where the program starts: the query is parsed and validated.
//! let product = shop.prepare("query($id: ID!) { product(id: $id) { id } }").unwrap();
//!
//! // At each call its variables are values. An operation is a future, for any runtime. Nothing
//! // waits here, so one poll is all it takes.
//! let operation = product.call(()).with("id", "tea");
//! let response = operation.now_or_never().unwrap();
//! assert_eq!(response.as_str(), r#"{"data":{"product":{"id":"tea"}}}"#);
//! ```

use core::{error::Error, fmt, num::NonZeroU32, ops::Range};
use std::{sync::Arc, vec::Vec};

use morandi_compiler::schema::RootOperation;
use morandi_parser::lexer::limits::SyntacticLimits;
use morandi_proto::cost::PreparedCost;

use crate::{
  Answers, Fields, Held, Holds, Kind, Mismatches, Object, ObjectAnswers, Resolver, Root, Shared,
  resolver::{Everything, Parts as Transport},
  table::{Call, Table as Rows, check::Served},
};

pub use document::{Document, PrepareError, SchemaError, schema};
pub use morandi_compiler::{graphql::Budget, schema::Schema};
pub use morandi_proto::{Limits, cost::CostPolicy, json};
pub use operation::{Operation, Response, Responses};
pub use variables::Variable;

mod document;
#[doc(hidden)]
pub mod drive;
mod operation;
mod rounds;
mod run;
mod served;
#[cfg(test)]
mod tests;
mod value;
mod variables;
mod written;

/// The answers of a program and the schema that they agree with, as one value.
///
/// A field is found by its number in that schema, so the two never part. A clone is a count. The
/// table of a [`Shared`] program goes to every thread. That of a [`Local`](crate::Local) one stays on
/// its own, since an answer in it may hold an `Rc`: a server with a program on each core makes a
/// table on each, and the cores share the schema.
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
  /// What introspection reads needs no answer.
  ///
  /// Each field of a subscription's root is answered by a [`source`](crate::source), and no other
  /// field is. So a schema in which a field can give that root, as `type Query { sub: Subscription }`
  /// has one, is refused: nothing below that field could be answered. A field that gives an interface
  /// or a union with the root among its objects can give it too.
  ///
  /// A variable of a custom scalar is checked by every type that reads that scalar, whereas a literal
  /// is checked only by the one given it, so all readers of one scalar should accept the same values.
  pub fn check(self, schema: &Arc<Schema>) -> Result<Table<R, K>, Mismatches> {
    let rows = self.against(&Served::from(&**schema))?;
    Ok(Table {
      schema: Arc::clone(schema),
      rows: Arc::new(rows),
    })
  }
}

/// A [`Table`], the resolver that answers what it asks, and what an operation may cost.
///
/// A clone is a count. In a [`Shared`] program it goes to every thread.
pub struct Program<R: Resolver, K: Kind = Shared>(Arc<Parts<R, K>>);

/// What a [`Program`] is made of.
struct Parts<R: Resolver, K: Kind> {
  table: Table<R, K>,
  resolver: Held<R, K>,
  budget: Budget,
  limits: Limits,
  cost: Arc<PreparedCost>,
  /// How many operations a WebSocket runs at once, where the program says so.
  per_socket: Option<NonZeroU32>,
  /// The rows of the fields that a mutation begins with.
  writes: Range<u32>,
  /// What stands for the object of a root.
  root: Object<K>,
  /// What was written for a field that takes nothing.
  none: Fields<K>,
  everything: Arc<Everything>,
}

/// Why there is no program: its text is no schema, or its answers do not agree with that.
///
/// It prints which of the two, and its [`source`](Error::source) says what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgramError {
  /// The text is no schema.
  Schema(SchemaError),
  /// The answers are not those of the schema.
  Answers(Mismatches),
}

impl From<SchemaError> for ProgramError {
  fn from(error: SchemaError) -> Self {
    Self::Schema(error)
  }
}

impl From<Mismatches> for ProgramError {
  fn from(error: Mismatches) -> Self {
    Self::Answers(error)
  }
}

impl fmt::Display for ProgramError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Schema(_) => "the text of the program is no schema",
      Self::Answers(_) => "the answers of the program do not agree with its schema",
    })
  }
}

impl Error for ProgramError {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    Some(match self {
      Self::Schema(error) => error,
      Self::Answers(error) => error,
    })
  }
}

impl<R: Resolver, K: Holds<R> + Holds<Root>> Program<R, K> {
  /// The program in which `resolver` gives `answers` to the schema that `text` states: [`schema`],
  /// [`Answers::check`] and [`new`](Self::new) in one.
  ///
  /// # Errors
  ///
  /// Theirs: `text` is no schema, or `answers` are not its.
  pub fn of(
    text: &str,
    answers: impl IntoIterator<Item = ObjectAnswers<R, K>>,
    resolver: R,
  ) -> Result<Self, ProgramError> {
    Self::of_schema(&schema(text)?, answers, resolver)
  }

  /// [`of`](Self::of) for a text whose brackets nest up to `max_nesting_depth` deep, where [`schema`]
  /// takes 24 levels. It is for a text of one's own, as a build writes one of which a default nests
  /// deeper: a parser may need stack for each level.
  ///
  /// # Errors
  ///
  /// As [`of`](Self::of) says.
  pub fn of_depth(
    text: &str,
    max_nesting_depth: usize,
    answers: impl IntoIterator<Item = ObjectAnswers<R, K>>,
    resolver: R,
  ) -> Result<Self, ProgramError> {
    let limits = SyntacticLimits::with_max_nesting_depth(max_nesting_depth);
    Self::of_schema(&document::parsed(text, limits)?, answers, resolver)
  }

  fn of_schema(
    schema: &Arc<Schema>,
    answers: impl IntoIterator<Item = ObjectAnswers<R, K>>,
    resolver: R,
  ) -> Result<Self, ProgramError> {
    let answers: Answers<R, K> = answers.into_iter().collect();
    Ok(Self::new(answers.check(schema)?, resolver))
  }

  /// The program in which `resolver` answers what `table` asks.
  pub fn new(table: Table<R, K>, resolver: R) -> Self {
    let cost = PreparedCost::new(&table.schema, CostPolicy::new());
    let writes = writes(&table.schema);
    Self(Arc::new(Parts {
      table,
      resolver: Held::new(resolver),
      budget: Budget::default(),
      limits: Limits::new().with_max_in_flight(LEVEL),
      cost: Arc::new(cost),
      per_socket: None,
      writes,
      root: Object::named(Held::new(Root), "the root"),
      none: Fields::from_iter([]),
      everything: Arc::new(Everything),
    }))
  }
}

impl<R: Resolver, K: Kind> Parts<R, K> {
  /// What one call owns.
  fn call(
    &self,
    context: Held<R::Context, K>,
    parts: Lends,
    parents: Vec<Object<K>>,
    written: Fields<K>,
  ) -> Call<R, K> {
    Call {
      resolver: self.resolver.clone(),
      context,
      parents,
      written,
      want: self.everything.clone(),
      parts,
    }
  }
}

/// What a transport has beside the calls of one operation.
type Lends = Arc<dyn Transport + Send + Sync>;

/// How many parents a call has at most, where a program says nothing.
const LEVEL: NonZeroU32 = NonZeroU32::MIN.saturating_add(4_095);

/// The rows of the fields of `schema`'s mutation root, which stand one behind the other.
fn writes(schema: &Schema) -> Range<u32> {
  let Some(root) = schema.root(RootOperation::Mutation) else {
    return 0..0;
  };
  let mut rows = schema.field_rows(root).map(|(row, _)| row.get());
  let fields = u32::try_from(rows.len()).unwrap_or(u32::MAX);
  let first = rows.next().unwrap_or(0);
  first..first.saturating_add(fields)
}

impl<R: Resolver, K: Kind> Program<R, K> {
  /// The same with documents validated within `budget`.
  #[must_use]
  pub fn with_budget(self, budget: Budget) -> Self {
    self.changed(|parts| parts.budget = budget)
  }

  /// The same with operations run within `limits`.
  ///
  /// [`Limits::max_in_flight`] is how many fields may wait at a time, and so how many parents a call
  /// has at most. A program begins with 4,096 of them, and [`Limits::new`] has 256.
  #[must_use]
  pub fn with_limits(self, limits: Limits) -> Self {
    self.changed(|parts| parts.limits = limits)
  }

  /// The same with operations admitted by `policy`.
  #[must_use]
  pub fn with_cost(self, policy: CostPolicy) -> Self {
    let cost = PreparedCost::new(&self.0.table.schema, policy);
    self.changed(|parts| parts.cost = Arc::new(cost))
  }

  /// The same with at most `max` operations at once on one WebSocket, where a server serves it. Without
  /// this it is the server's own number, 32. An operation in process is on none.
  #[must_use]
  pub fn with_subscriptions_per_socket(self, max: NonZeroU32) -> Self {
    self.changed(|parts| parts.per_socket = Some(max))
  }

  /// The schema that its table agrees with.
  pub fn schema(&self) -> &Arc<Schema> {
    &self.0.table.schema
  }

  /// The same after `change`. A clone that was made before has what it had.
  fn changed(mut self, change: impl FnOnce(&mut Parts<R, K>)) -> Self {
    change(Arc::make_mut(&mut self.0));
    self
  }

  fn parts(&self) -> &Parts<R, K> {
    &self.0
  }
}

impl<R: Resolver, K: Kind> Clone for Program<R, K> {
  fn clone(&self) -> Self {
    Self(Arc::clone(&self.0))
  }
}

impl<R: Resolver, K: Kind> Clone for Parts<R, K> {
  fn clone(&self) -> Self {
    Self {
      table: self.table.clone(),
      resolver: self.resolver.clone(),
      budget: self.budget,
      limits: self.limits,
      cost: Arc::clone(&self.cost),
      per_socket: self.per_socket,
      writes: self.writes.clone(),
      root: self.root.clone(),
      none: self.none.clone(),
      everything: Arc::clone(&self.everything),
    }
  }
}

/// Prints the fields that it answers.
impl<R: Resolver, K: Kind> fmt::Debug for Program<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Program")
      .field("table", &self.0.table)
      .finish_non_exhaustive()
  }
}
