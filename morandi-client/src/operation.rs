//! An operation of a document, as a type.

use core::fmt;

/// An operation of a document: the type of its answer, with what is sent for it.
///
/// `morandi-codegen` implements it for the struct of each operation's answer.
pub trait Operation {
  /// Its variables; `()` where it has none.
  type Variables;

  /// Its name in the document.
  const NAME: &'static str;

  /// Whether it is a query, a mutation or a subscription.
  const KIND: OperationKind;

  /// The operation in standard GraphQL, its fragments written into it.
  const TEXT: &'static str;
}

/// Whether an operation is a query, a mutation or a subscription.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OperationKind {
  /// It reads.
  Query,
  /// It changes something, and then reads.
  Mutation,
  /// It is told of what happens, until it is given up.
  Subscription,
}

impl OperationKind {
  /// GraphQL's word for it.
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Query => "query",
      Self::Mutation => "mutation",
      Self::Subscription => "subscription",
    }
  }
}

impl fmt::Display for OperationKind {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}
