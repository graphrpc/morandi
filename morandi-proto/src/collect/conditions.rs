//! What the variables were that conditions have read.
//!
//! A driver is asked for the variable of a condition once for a position:
//! [`Values::variable`] says so, and one that gives a value away on its first read lives by it. And
//! a position has its selection collected once, but for one case: where that was done ahead of its
//! turn, together with others, and then something of it had no room, it is done again in turn. A
//! condition has to be what it was then.
//!
//! So what is read ahead is noted, by the argument in the document that read it. If all of it had
//! room, it is forgotten. If not, it is what every condition is looked up in from there on.

use core::ptr;
use std::vec::Vec;

use crate::Values;

/// What a variable is to the condition of a `@skip` or an `@include`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Supplied {
  /// The request has supplied none.
  Nothing,
  Null,
  Boolean(bool),
  /// A value that is no boolean.
  Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
  /// No selection is collected twice.
  #[default]
  Passing,
  /// What is read is noted.
  Noting,
  /// What was noted is looked up.
  Known,
}

#[derive(Debug, Default)]
pub(crate) struct Conditions {
  /// The address of an argument of the document, and what the variable was that is its value. In the
  /// order of the addresses once it is looked up.
  noted: Vec<(usize, Supplied)>,
  phase: Phase,
}

impl Conditions {
  /// From here on a selection may have to be collected again.
  #[inline]
  pub(crate) fn note(&mut self) {
    self.phase = Phase::Noting;
  }

  /// None of them has to be, of all that were collected.
  #[inline]
  pub(crate) fn forget(&mut self) {
    self.noted.clear();
    self.phase = Phase::Passing;
  }

  /// Those that were collected since [`note`](Self::note) have to be.
  pub(crate) fn keep(&mut self) {
    // A fragment is collected for each place that spreads it, so an argument can stand here more
    // than once. The variable has one answer.
    self.noted.sort_unstable_by_key(|&(argument, _)| argument);
    self.noted.dedup_by_key(|&mut (argument, _)| argument);
    self.phase = Phase::Known;
  }

  #[cfg(test)]
  pub(crate) fn capacity(&self) -> usize {
    self.noted.capacity()
  }

  /// What the variable `name` is, which is the value of `argument`.
  pub(super) fn read<V: Values, A>(&mut self, ctx: &mut V, name: &str, argument: &A) -> Supplied {
    let argument = ptr::from_ref(argument).addr();
    if self.phase == Phase::Known
      && let Ok(at) = self.noted.binary_search_by_key(&argument, |&(one, _)| one)
    {
      return self.noted[at].1;
    }
    let supplied = match ctx.variable(name) {
      None => Supplied::Nothing,
      Some(value) if ctx.is_null(&value) => Supplied::Null,
      Some(value) => ctx
        .as_bool(&value)
        .map_or(Supplied::Other, Supplied::Boolean),
    };
    if self.phase == Phase::Noting {
      self.noted.push((argument, supplied));
    }
    supplied
  }
}

/// Whom a condition asks for its variable.
pub(crate) struct Asks<'a, V> {
  pub(crate) driver: &'a mut V,
  pub(crate) conditions: &'a mut Conditions,
}
