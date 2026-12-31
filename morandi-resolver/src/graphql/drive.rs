//! What the driver of another crate needs to run a program's operations: a server's loop, over
//! whichever runtime, on one thread or on many.
//!
//! **Not public API.** The drivers of this repository use it, and it changes with them.
//!
//! A driver has a session of `morandi-proto`, or a machine that has one, whose values are [`Datum`]s
//! and whose space answers as [`Space`] does. For each operation it holds one [`Rounds`], and owes
//! it what the docs there say. What a call is run by is the driver's: a task, a thread that may
//! block, or a set of futures.

use core::num::NonZeroU32;

use morandi_compiler::graphql::Budget;

use super::{CostPolicy, Limits, Program};
pub use super::{
  rounds::{CallId, Opening, Rounds, Sent},
  value::{Datum, Files, Space},
};
use crate::{Held, Kind, Resolver};
pub use crate::{
  resolver::Parts,
  table::{Done, Events, Opened},
};

/// The resolver of `program`, for whoever asks it more than its fields.
pub fn resolver<R: Resolver, K: Kind>(program: &Program<R, K>) -> Held<R, K> {
  program.parts().resolver.clone()
}

/// What a program lets an operation cost, for whoever checks its documents.
#[derive(Clone, Debug)]
pub struct Bounds {
  /// How a document is validated.
  pub budget: Budget,
  /// How an operation runs.
  pub limits: Limits,
  /// Which operations are admitted.
  pub cost: CostPolicy,
  /// How many operations a WebSocket runs at once, if the program says so.
  pub per_socket: Option<NonZeroU32>,
}

/// The bounds of `program`.
pub fn bounds<R: Resolver, K: Kind>(program: &Program<R, K>) -> Bounds {
  let parts = program.parts();
  Bounds {
    budget: parts.budget,
    limits: parts.limits,
    cost: parts.cost.policy().clone(),
    per_socket: parts.per_socket,
  }
}
