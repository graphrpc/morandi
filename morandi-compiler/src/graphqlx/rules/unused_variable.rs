//! Each variable that an operation declares is used, by the operation or by a fragment that it
//! reaches.
//!
//! One that nothing uses asks whoever calls the operation for a value that goes nowhere, so it is
//! refused where it is declared, as `morandi::validation::all-variables-used`.
//!
//! Which variables those are the phase that holds the selections against types finds, and it
//! answers none of an operation in which a use may be hidden: where a spread on the way names no
//! fragment, or something was refused before it was read. Whatever else is wrong in the operation
//! has nothing to do with it. This rule says it, so that it keeps no other rule from what it says of
//! the same operation.

use std::{format, vec::Vec};

use crate::graphqlx::{Cx, Diagnostic, MemberId, Visitor, code::validation, diagnostic::Excerpt};

/// Reports each variable that nothing uses.
///
/// It reads each member in the `enter_member` hook, and costs one binary search there where any
/// variable is unused. Its message quotes a name as an excerpt, so it is bounded whatever its
/// length.
#[derive(Default)]
pub(super) struct UnusedVariable {
  /// The variables that nothing uses, in id order: what the phase found, which `begin` leaves
  /// alone.
  pub(super) unused: Vec<MemberId>,
}

impl Visitor for UnusedVariable {
  fn enter_member(&mut self, cx: &mut Cx<'_>, member: MemberId) {
    if self.unused.binary_search(&member).is_err() {
      return;
    }
    let variable = cx.model().member(member);
    let name = Excerpt(variable.name().as_bytes());
    cx.report(
      Diagnostic::builder(validation::ALL_VARIABLES_USED, variable.location())
        .message(format!("`${name}` is declared, and nothing uses it"))
        .primary_label("never used")
        .help("give it to an argument, or take it out: a call would ask for it")
        .build(),
    );
  }
}
