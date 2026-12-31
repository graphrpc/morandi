//! The operations and the fragments of a document: what each writes before its braces.
//!
//! Both are definitions, whose direct members are their variables. A variable's type, default and
//! directives are lowered as an argument's are, and the type a fragment is on as any type is, in the
//! module the document stands in.
//!
//! An operation is of closed types, and a fragment has no use for a type parameter yet: a list of
//! them is `generic-executable`, at the first list, and nothing the definition holds is lowered, so
//! that no `T` in it is reported as a type nobody defined. A `where` clause without one is
//! `invalid-bound`, at the clause, and the rest is lowered.
//!
//! The directives on an operation and on a fragment, and all that stands in its braces, can hold a
//! variable, which no value of the model is yet: nothing of them is lowered.

use morandi_parser::graphqlx::ast::{
  self, DescribedVariableDefinition, ExecutableDefinition, OperationDefinition, TypePath,
  WhereClause,
};
use tokora::{SimpleSpan, diagnostic::Location};

use crate::graphqlx::{
  code::DiagnosticKind,
  diagnostic::Diagnostic,
  model::{MemberKind, RootOperation},
};

use super::{Lowering, Writer};

/// What an operation or a fragment writes before its braces.
pub(super) struct Heading<'d, S> {
  /// Which operation it is: `None` for a fragment.
  operation: Option<RootOperation>,
  /// The first list of type parameters it writes. The variables and the condition are then left out.
  generics: Option<SimpleSpan>,
  /// Its `where` clause.
  clause: Option<&'d WhereClause<S>>,
  /// Its variables: a fragment has none.
  pub(super) variables: &'d [DescribedVariableDefinition<S>],
  /// The type a fragment is on.
  pub(super) condition: Option<&'d TypePath<S>>,
}

impl<'d, S> Heading<'d, S> {
  /// What `definition` writes before its braces: `None` for a definition, or an operation, of a kind
  /// lowering does not know, which only a parser newer than the analyzer makes.
  pub(super) fn of(definition: &'d ExecutableDefinition<S>) -> Option<Self> {
    let mut heading = match definition {
      ExecutableDefinition::Operation(OperationDefinition::Named(operation)) => Self {
        operation: Some(match operation.operation_type() {
          ast::OperationType::Query(_) => RootOperation::Query,
          ast::OperationType::Mutation(_) => RootOperation::Mutation,
          ast::OperationType::Subscription(_) => RootOperation::Subscription,
          _ => return None,
        }),
        generics: operation
          .name()
          .and_then(|name| name.generics())
          .map(|list| *list.span()),
        clause: operation.selection_set().where_clause(),
        variables: operation
          .variable_definitions()
          .map(|variables| variables.variable_definitions())
          .unwrap_or_default(),
        condition: None,
      },
      ExecutableDefinition::Fragment(fragment) => {
        let header = fragment.name();
        Self {
          operation: None,
          generics: match (header.implementation_generics(), header.name().generics()) {
            (Some(list), _) => Some(*list.span()),
            (None, Some(list)) => Some(*list.span()),
            (None, None) => None,
          },
          clause: fragment.selection_set().where_clause(),
          variables: &[],
          condition: Some(fragment.type_condition().name()),
        }
      }
      _ => return None,
    };
    if heading.generics.is_some() {
      heading.variables = &[];
      heading.condition = None;
    }
    Some(heading)
  }
}

impl Lowering<'_, '_, '_> {
  /// What the operation or the fragment `definition`, which `at` writes, is, and its variables, as
  /// direct members, in written order. Type parameters and a `where` clause are reported.
  pub(super) fn executable<S: AsRef<[u8]>>(
    &mut self,
    at: Writer,
    definition: &ExecutableDefinition<S>,
  ) {
    let Some(heading) = Heading::of(definition) else {
      self.unknown(at.source, *definition.span());
      return;
    };
    self.builder.set_executable(at.def, heading.operation);
    if let Some(list) = heading.generics {
      self.generic_executable(Location::new(at.source, list), heading.operation);
      return;
    }
    if let Some(clause) = heading.clause {
      self.invalid_bound(
        Location::new(at.source, *clause.span()),
        "a `where` clause bounds a definition's type parameters, and neither an operation nor a \
         fragment has one",
        "remove the clause",
      );
    }
    for variable in heading.variables {
      let name = variable.node().variable();
      if self
        .member(
          at,
          MemberKind::Variable,
          name.name(),
          *name.span(),
          *variable.span(),
          variable.description(),
        )
        .is_none()
      {
        return;
      }
    }
  }

  /// Reports the list of type parameters at `at`, which `operation`, or, with none, a fragment
  /// writes.
  fn generic_executable(&mut self, at: Location, operation: Option<RootOperation>) {
    let kind = DiagnosticKind::GenericExecutable;
    let (message, help) = match operation {
      Some(_) => (
        "an operation takes no type parameter: a program that calls it has no type to give",
        "write the types themselves, and an operation for each",
      ),
      None => (
        "a fragment takes no type parameter",
        "write the type it is on with its type arguments, as `on Page<Product>`",
      ),
    };
    self.reporter.report(
      Diagnostic::builder(kind.code(), at)
        .severity(kind.severity())
        .message(message)
        .primary_label(kind.title())
        .help(help)
        .build(),
    );
  }
}
