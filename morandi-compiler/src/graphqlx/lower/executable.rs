//! The operations and the fragments of a document: what each writes before its braces, and in them.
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
//! # What stands in the braces
//!
//! Each selection is one row of the model, in written order, before those in its own braces and
//! with where they end: a field with its key, its name and the names of its arguments; a spread,
//! whose path is resolved to its fragment; and an inline fragment, whose type condition is an
//! occurrence like any other. No other name is looked up here: which field a name is turns on the
//! type whose braces it stands in, which the phase that holds the selections against types knows. A
//! spread that writes type arguments is `generic-executable`, at the list, since a fragment has no
//! type parameters.
//!
//! The selections of a definition are counted before any of them is a row, against
//! `Limits::max_selections`: one with more than the bound has left is `resource-limit`, at its
//! name, and has none. Neither has one in which the name arena takes no name more: what a
//! definition selects is in the model whole, or not at all.
//!
//! What an argument is given is read into a tree for coercion, as a default is, and what stands in
//! it as a variable is kept with its name: which type it has to fit turns on the place, which
//! coercion knows. The applications on the definition and on each selection are lowered as those on
//! a type are, their arguments' values read so too.

use std::{format, vec, vec::Vec};

use morandi_parser::graphqlx::ast::{
  self, DescribedVariableDefinition, Directives, ExecutableDefinition, OperationDefinition,
  Selection, SelectionSet, TypePath, WhereClause,
};
use tokora::{SimpleSpan, diagnostic::Location, span::AsSpan};

use crate::graphqlx::{
  code::DiagnosticKind,
  diagnostic::{Diagnostic, Excerpt},
  id::{DefId, SelectionId, dense},
  model::{MemberKind, ModelBuilder, PathRoot, RootOperation, SelectionKind},
  raw::RawSelected,
  resolve::{Position, Request, Resolved, Wanted},
};

use super::{AppliedOn, Lowering, Site, Writer};

/// What an operation or a fragment writes before its braces.
pub(super) struct Heading<'d, S> {
  /// Which operation it is: `None` for a fragment.
  operation: Option<RootOperation>,
  /// The first list of type parameters it writes. All that it holds is then left out.
  generics: Option<SimpleSpan>,
  /// Its `where` clause.
  clause: Option<&'d WhereClause<S>>,
  /// The directives on it.
  pub(super) directives: Option<&'d Directives<S>>,
  /// Its variables: a fragment has none.
  pub(super) variables: &'d [DescribedVariableDefinition<S>],
  /// The type a fragment is on.
  pub(super) condition: Option<&'d TypePath<S>>,
  /// Its braces.
  pub(super) selections: Option<&'d SelectionSet<S>>,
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
        directives: operation.directives(),
        selections: Some(operation.selection_set().target()),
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
          directives: fragment.directives(),
          selections: Some(fragment.selection_set().target()),
        }
      }
      _ => return None,
    };
    if heading.generics.is_some() {
      heading.variables = &[];
      heading.directives = None;
      heading.condition = None;
      heading.selections = None;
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
      self.values.unread.insert(at.def);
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

  /// Lowers `braces`, the selections of the definition `def`, written where `site` says, when the
  /// analysis may hold them all.
  pub(super) fn selections<S: AsRef<[u8]>>(
    &mut self,
    site: Site<'_>,
    def: DefId,
    braces: &SelectionSet<S>,
  ) {
    let count = counted(braces, self.selections);
    if count > self.selections {
      self.past_selections(def);
      self.values.unread.insert(def);
      return;
    }
    self.selections = self.selections.saturating_sub(count);
    let filled = self.builder.filled();
    let mut open: Vec<Open<'_, S>> = vec![Open {
      left: braces.selections(),
      of: None,
    }];
    while !self.builder.names_refused()
      && let Some(within) = open.last_mut()
    {
      match within.left.split_first() {
        Some((next, left)) => {
          within.left = left;
          self.selection(site, def, next, &mut open);
        }
        None => {
          if let Some(of) = within.of {
            self.builder.end_selection(of);
          }
          open.pop();
        }
      }
    }
    if self.builder.names_refused() {
      self.builder.drop_selections(def, filled);
    }
  }

  /// Lowers `selection`, one of the definition `def`, and opens its braces, when it has some: they
  /// go onto `open`. Where the name arena refuses a name of it the rest is left out.
  fn selection<'d, S: AsRef<[u8]>>(
    &mut self,
    site: Site<'_>,
    def: DefId,
    selection: &'d Selection<S>,
    open: &mut Vec<Open<'d, S>>,
  ) {
    let source = site.source.get();
    match selection {
      Selection::Field(field) => {
        let written = field.name();
        let key = field.alias().map_or(written, |alias| alias.name());
        let (Some(name), Some(key)) = (self.intern(written), self.intern(key)) else {
          return;
        };
        let id = self.builder.push_selection(
          def,
          ModelBuilder::selected(key, name),
          Location::new(source, *written.as_span()),
          Location::new(source, *field.span()),
        );
        let written = field.arguments().map_or(&[][..], |all| all.arguments());
        for (index, argument) in (0..).zip(written) {
          let name = argument.name();
          let Some(sym) = self.intern(name) else {
            return;
          };
          let at = Location::new(source, *name.as_span());
          self.builder.push_selection_argument(id, sym, at);
          let Some(tree) = self.document_value(site, argument.value()) else {
            return;
          };
          self.values.selected.push(RawSelected {
            selection: id,
            index,
            tree,
          });
        }
        if self
          .selection_applications(site, id, field.directives())
          .is_none()
        {
          return;
        }
        if let Some(braces) = field.selection_set() {
          self.open(source, id, braces, open);
        }
      }
      Selection::FragmentSpread(spread) => {
        let name = spread.name();
        if let Some(arguments) = name.type_generics() {
          self.generic_spread(Location::new(source, *arguments.span()));
        }
        let request = Request {
          module: site.module,
          source: site.source,
          wanted: Wanted::Fragment,
          position: Position::Spread,
          params: site.params,
        };
        let resolved = self
          .scopes
          .resolve(&*self.builder, self.reporter, &request, name.path());
        let fragment = match resolved {
          Resolved::Def(fragment) => Some(fragment),
          _ => None,
        };
        let root = self.written_path(name.path());
        if self.builder.names_refused() {
          return;
        }
        let id = self.builder.push_selection(
          def,
          SelectionKind::Spread(fragment),
          Location::new(source, *name.span()),
          Location::new(source, *spread.span()),
        );
        self.builder.set_selection_path(
          id,
          root.unwrap_or(PathRoot::Relative),
          &self.segments,
          Location::new(source, *name.path().span()),
        );
        // Where a limit ends them, nothing of this selection stands behind them.
        let _ = self.selection_applications(site, id, spread.directives());
      }
      Selection::InlineFragment(inline) => {
        let condition = match inline.type_condition() {
          Some(condition) => {
            let Some(ty) = self.type_path(site, condition.name(), Position::Condition) else {
              return;
            };
            Some(ty)
          }
          None => None,
        };
        let span = *inline.span();
        let at = match inline.type_condition() {
          Some(condition) => *condition.name().span(),
          None => SimpleSpan::new(span.start(), span.start().saturating_add(SPREAD)),
        };
        let id = self.builder.push_selection(
          def,
          SelectionKind::Inline(condition),
          Location::new(source, at),
          Location::new(source, span),
        );
        if self
          .selection_applications(site, id, inline.directives())
          .is_none()
        {
          return;
        }
        self.open(source, id, inline.selection_set(), open);
      }
      // `Selection` is `#[non_exhaustive]`: reported as an item of an unknown kind is, and nothing
      // of it is lowered.
      _ => {
        self.unknown(source, *selection.span());
        self.values.unread.insert(def);
      }
    }
  }

  /// Opens `braces`, those of the selection `of`, in the file `source`: they go onto `open`.
  fn open<'d, S>(
    &mut self,
    source: u32,
    of: SelectionId,
    braces: &'d SelectionSet<S>,
    open: &mut Vec<Open<'d, S>>,
  ) {
    self
      .builder
      .set_braces(of, Location::new(source, *braces.span()));
    open.push(Open {
      left: braces.selections(),
      of: Some(of),
    });
  }

  /// The applications `directives` of the selection `id`, written where `site` says: `None` when
  /// the name arena refused a name.
  fn selection_applications<S: AsRef<[u8]>>(
    &mut self,
    site: Site<'_>,
    id: SelectionId,
    directives: Option<&Directives<S>>,
  ) -> Option<()> {
    for directive in directives.map_or(&[][..], |all| all.directives()) {
      let application = self.application(site, directive, AppliedOn::Other)?;
      self.builder.push_selection_application(id, application);
      if self.builder.names_refused() {
        return None;
      }
    }
    Some(())
  }

  /// Reports that the selections of `def` are more than `Limits::max_selections` has left.
  fn past_selections(&mut self, def: DefId) {
    let kind = DiagnosticKind::ResourceLimit;
    let max = self.limits.max_selections();
    let what = super::noun_of(
      self
        .builder
        .def_kind(def)
        .unwrap_or(crate::graphqlx::model::DefKind::Fragment),
    );
    self.reporter.report(
      Diagnostic::builder(kind.code(), self.builder.def_location(def))
        .severity(kind.severity())
        .message(format!(
          "the selections of `{}` would pass the limit of {max} that the documents may write, so {what} \
           with none of them is in the model",
          Excerpt(self.builder.def_name(def))
        ))
        .primary_label(kind.title())
        .help("raise `Limits::max_selections`, or select less")
        .build(),
    );
  }

  /// Reports the list of type parameters at `at`, which `operation`, or, with none, a fragment
  /// writes.
  fn generic_executable(&mut self, at: Location, operation: Option<RootOperation>) {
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
    self.generic(at, message, help);
  }

  /// Reports the type arguments at `at`, which a spread writes.
  fn generic_spread(&mut self, at: Location) {
    self.generic(
      at,
      "a fragment takes no type parameter, so a spread gives it none",
      "write the name alone: the type that the fragment is on is written at the fragment",
    );
  }

  /// Reports a list, at `at`, that means nothing on an operation, a fragment or a spread.
  fn generic(&mut self, at: Location, message: &'static str, help: &'static str) {
    let kind = DiagnosticKind::GenericExecutable;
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

/// A pair of braces that is open.
struct Open<'d, S> {
  /// What is still to do in it.
  left: &'d [Selection<S>],
  /// The selection whose braces they are: `None` for those of the definition.
  of: Option<SelectionId>,
}

/// How many bytes `...` has, with which each inline fragment begins.
const SPREAD: usize = 3;

/// How many selections `braces` hold, at every depth: when they are more than `most`, some number
/// past it.
fn counted<S>(braces: &SelectionSet<S>, most: u32) -> u32 {
  let mut count: u32 = 0;
  let mut open: Vec<&[Selection<S>]> = vec![braces.selections()];
  while let Some(selections) = open.pop() {
    count = count.saturating_add(dense(selections.len()));
    if count > most {
      return count;
    }
    for selection in selections {
      match selection {
        Selection::Field(field) => {
          open.extend(field.selection_set().map(|braces| braces.selections()));
        }
        Selection::InlineFragment(inline) => open.push(inline.selection_set().selections()),
        _ => {}
      }
    }
  }
  count
}
