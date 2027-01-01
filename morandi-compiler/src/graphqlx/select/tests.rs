//! What the phase passes over, once the phases and the rules are through.

use std::vec::Vec;

use tokora::{
  SimpleSpan,
  diagnostic::{Diagnose, Location},
};

use super::{HeldBack, say::no_choice};
use crate::graphqlx::{
  Analysis, Diagnostic, Layout, Limits, Namespace, Options, Package, SourceFile, Tier, TypeExprId,
  analyze, code::validation, diagnostic::Reporter,
};

/// Where the `index`th thing that was passed over is.
fn at(index: usize) -> Location {
  Location::new(0, SimpleSpan::new(index, index.saturating_add(1)))
}

/// What a package of the one file `text` comes to.
fn alone(text: &str) -> Analysis {
  let package =
    Package::new("app", Layout::Flat, Tier::Std).with_files([SourceFile::new("a.graphqlx", text)]);
  analyze(&package, &[], &Limits::new(), &Options::new())
}

/// Where an analysis that has no error yet, or one that has nothing to do with it, says that nothing
/// can be chosen, by what `note` holds back.
fn said(analysis: &Analysis, elsewhere: bool, note: impl FnOnce(&mut HeldBack)) -> Vec<Location> {
  let mut model = analysis.model().clone();
  let errors: Vec<Location> = analysis
    .diagnostics()
    .iter()
    .map(|one| one.primary())
    .collect();
  model.mark(&errors);
  let mut held_back = HeldBack::default();
  note(&mut held_back);
  let mut reporter = Reporter::new(8);
  if elsewhere {
    let error = Diagnostic::builder(validation::FIELD_SELECTIONS, Location::entire(1));
    reporter.report(error.build());
  }
  held_back.tell(&model, &mut reporter);
  let (diagnostics, _) = reporter.finish();
  diagnostics
    .iter()
    .filter(|said| said.code() == validation::FRAGMENTS_ON_COMPOSITE_TYPES)
    .map(|said| said.primary())
    .collect()
}

/// Of all that was passed over in silence the first is said, and only where nothing else is.
#[test]
fn what_was_passed_over_is_said_where_nothing_else_is() {
  let analysis = alone("type Query { x: i32 }");
  let silent = |held_back: &mut HeldBack| {
    held_back.pass_over(at(1));
    held_back.pass_over(at(0));
  };
  assert_eq!(said(&analysis, false, silent), [at(1)]);
  assert_eq!(said(&analysis, true, silent), []);
  assert_eq!(said(&analysis, false, |_: &mut HeldBack| {}), []);
}

/// A value that nothing was made of is refused as a value, where nothing else is said.
#[test]
fn a_value_that_was_passed_over_is_said_as_a_value() {
  let analysis = alone("type Query { x: i32 }");
  let mut held_back = HeldBack::default();
  held_back.pass_over_value(at(1));
  held_back.pass_over(at(0));
  let mut reporter = Reporter::new(8);
  held_back.tell(analysis.model(), &mut reporter);
  let (diagnostics, _) = reporter.finish();
  let said: Vec<_> = diagnostics
    .iter()
    .map(|said| (said.code(), said.primary()))
    .collect();
  assert_eq!(said, [(validation::VALUES_OF_CORRECT_TYPE, at(1))]);
}

/// A condition is refused unless an error stands in what it writes, or in a definition that it
/// names, by way of whatever aliases: what stands elsewhere does not count, and neither does what
/// was passed over in silence.
#[test]
fn a_condition_is_silent_only_for_an_error_in_what_it_names() {
  let schema = "type Out { x: i32 } type Query { \
                right: Right wrong: Wrong far: [HashMap<i32, Far<Wrong>>] near: Near<Right> } \
                union Right = Out type Near<T> = [T] type Wrong = Worse type Worse = [Nope] \
                type Far<T> = [T]";
  let analysis = alone(schema);
  let model = analysis.model();
  let query = model.lookup(Namespace::Type, "^::app::Query");
  let fields: Vec<TypeExprId> = model
    .def(query.expect("it is there"))
    .contributions()
    .flat_map(|part| part.members())
    .map(|member| model.member(member).ty().expect("a field has a type"))
    .collect();
  let rows: [(usize, bool); 4] = [(0, true), (1, false), (2, false), (3, true)];
  for elsewhere in [false, true] {
    for (index, refused) in rows {
      let written = fields[index];
      let at_it = model.type_expr(written).location();
      let silent = (!refused && !elsewhere).then(|| at(0));
      let expected: Vec<Location> = refused.then_some(at_it).into_iter().chain(silent).collect();
      let said = said(&analysis, elsewhere, |held_back: &mut HeldBack| {
        held_back.note(written, no_choice(at_it));
        held_back.pass_over(at(0));
      });
      assert_eq!(said, expected, "{index}");
    }
  }
}
