//! Operations are the root package's: only the root package defines one.
//!
//! An operation asks the roots of the schema, and the schema is the root package's: in a
//! dependency an operation would mean something else in each program that has the dependency. So
//! an operation written in any other package is reported, at its name, as
//! `morandi::graphqlx::operation-outside-root`. A fragment is of a type, which means the same
//! everywhere, and may stand in any package.
//!
//! The rule reads the public model and nothing else.

use std::format;

use crate::graphqlx::{Cx, DefId, Diagnostic, DiagnosticKind, Visitor, diagnostic::Excerpt};

/// Reports each operation of a package other than the root package.
///
/// It reads each definition in the `enter_def` hook. It says nothing about an operation whose
/// `has_errors()` is set: a phase already refused something in it, and a second diagnostic within
/// it would repeat the phase's.
///
/// It costs one look at each definition the walk enters, and keeps nothing between two of them. Its
/// message quotes names as excerpts, so it is bounded whatever their lengths.
#[derive(Default)]
pub(super) struct OperationOutsideRoot;

impl Visitor for OperationOutsideRoot {
  fn enter_def(&mut self, cx: &mut Cx<'_>, def: DefId) {
    let model = cx.model();
    let definition = model.def(def);
    let Some(operation) = definition.operation() else {
      return;
    };
    let package = model.module(definition.module()).package();
    if package == model.root_package() || definition.has_errors() {
      return;
    }
    let kind = DiagnosticKind::OperationOutsideRoot;
    cx.report(
      Diagnostic::builder(kind.code(), definition.location())
        .severity(kind.severity())
        .message(format!(
          "package `{}` defines the {} `{}`, and only the root package defines an operation",
          Excerpt(model.package(package).name().as_bytes()),
          operation.as_str(),
          Excerpt(definition.name().as_bytes())
        ))
        .primary_label(kind.title())
        .help(
          "an operation asks the root package's schema: write it there, and in this package a \
           fragment",
        )
        .build(),
    );
  }
}
