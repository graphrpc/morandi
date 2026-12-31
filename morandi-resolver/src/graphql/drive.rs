//! What the driver of another crate needs to run a program's operations: a server's loop, over
//! whichever runtime, on one thread or on many.
//!
//! **Not public API.** The drivers of this repository use it, and it changes with them.
//!
//! A driver has a session of `morandi-proto`, or a machine that has one, whose values are [`Datum`]s
//! and whose space answers as [`Space`] does. For each operation it holds one [`Rounds`], and owes
//! it what the docs there say. What a call is run by is the driver's: a task, a thread that may
//! block, or a set of futures.

use morandi_compiler::graphql::Budget;

use super::{CostPolicy, Limits, Program};
pub use super::{
  rounds::{CallId, Opening, Rounds, Sent},
  value::{Datum, Space, write_leaf},
};
pub use crate::table::{Done, Events, Opened};
use crate::{Kind, Resolver};

/// What a program lets an operation cost, for whoever checks its documents.
#[derive(Clone, Debug)]
pub struct Bounds {
  /// How a document is validated.
  pub budget: Budget,
  /// How an operation runs.
  pub limits: Limits,
  /// Which operations are admitted.
  pub cost: CostPolicy,
}

/// The bounds of `program`.
pub fn bounds<R: Resolver, K: Kind>(program: &Program<R, K>) -> Bounds {
  let parts = program.parts();
  Bounds {
    budget: parts.budget,
    limits: parts.limits,
    cost: parts.cost.policy().clone(),
  }
}
