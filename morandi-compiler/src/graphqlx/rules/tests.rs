//! The rule-set macro, over the set morandi ships and over a set of two rules that only these tests
//! declare.

use core::cell::RefCell;
use std::{format, rc::Rc, vec::Vec};

use tokora::diagnostic::{Code, Diagnose, Location};

use super::Rules;
use crate::graphqlx::{
  Cx, Diagnostic, Layout, Limits, ModuleId, Options, Package, Packages, Tier, Visitor, analyze,
  visit,
};

/// The first rule's code.
const FIRST: Code = Code::new("morandi::graphqlx::test-first");
/// The second rule's code.
const SECOND: Code = Code::new("morandi::graphqlx::test-second");
/// A code the second rule lists and does not report.
const AGAIN: Code = Code::new("morandi::graphqlx::test-again");

/// What the rules saw, in the order they saw it: which rule, and which hook.
type Log = Rc<RefCell<Vec<(&'static str, &'static str)>>>;

/// Writes down `begin`, `enter_module` and `end`, and reports its code at each module.
#[derive(Default)]
struct First {
  log: Log,
}

impl Visitor for First {
  fn begin(&mut self, _cx: &mut Cx<'_>) {
    self.log.borrow_mut().push(("First", "begin"));
  }

  fn enter_module(&mut self, cx: &mut Cx<'_>, _module: ModuleId) {
    self.log.borrow_mut().push(("First", "enter_module"));
    cx.report(Diagnostic::builder(FIRST, Location::entire(0)).build());
  }

  fn end(&mut self, _cx: &mut Cx<'_>) {
    self.log.borrow_mut().push(("First", "end"));
  }
}

/// Writes down `begin`, `enter_module` and `end`, and reports its code at each module.
#[derive(Default)]
struct Second {
  log: Log,
}

impl Visitor for Second {
  fn begin(&mut self, _cx: &mut Cx<'_>) {
    self.log.borrow_mut().push(("Second", "begin"));
  }

  fn enter_module(&mut self, cx: &mut Cx<'_>, _module: ModuleId) {
    self.log.borrow_mut().push(("Second", "enter_module"));
    cx.report(Diagnostic::builder(SECOND, Location::entire(0)).build());
  }

  fn end(&mut self, _cx: &mut Cx<'_>) {
    self.log.borrow_mut().push(("Second", "end"));
  }
}

rule_set! {
  /// Two rules, the first before the second.
  struct Pair {
    first: First => [FIRST],
    second: Second => [SECOND, AGAIN],
  }
}

/// The set morandi ships lists each of its rules by its type's name, in field order, with the codes
/// it reports.
#[test]
fn the_set_morandi_ships_lists_each_rule_with_its_codes() {
  let table: &[(&str, &[Code])] = Rules::TABLE;
  assert_eq!(table.len(), 36);
  assert_eq!(table[0].0, "DuplicateSchemaDefinition");
  assert_eq!(
    table[0].1,
    &[Code::new("morandi::schema::duplicate-schema-definition")]
  );
  assert_eq!(table[1].0, "SchemaOutsideRoot");
  assert_eq!(
    table[1].1,
    &[Code::new("morandi::graphqlx::schema-outside-root")]
  );
  assert_eq!(table[2].0, "OrphanExtension");
  assert_eq!(
    table[2].1,
    &[
      Code::new("morandi::graphqlx::orphan-extension"),
      Code::new("morandi::schema::introspection-type-extension"),
    ]
  );
  assert_eq!(table[3].0, "GenericEnum");
  assert_eq!(table[3].1, &[Code::new("morandi::graphqlx::generic-enum")]);
  assert_eq!(table[4].0, "MarkerMisuse");
  assert_eq!(table[4].1, &[Code::new("morandi::graphqlx::marker-misuse")]);
  assert_eq!(table[5].0, "CollectionArity");
  assert_eq!(
    table[5].1,
    &[Code::new("morandi::graphqlx::collection-arity")]
  );
  assert_eq!(table[6].0, "TypeRefMisuse");
  assert_eq!(
    table[6].1,
    &[Code::new("morandi::graphqlx::typeref-misuse")]
  );
  assert_eq!(table[7].0, "NonZeroArgument");
  assert_eq!(
    table[7].1,
    &[Code::new("morandi::graphqlx::nonzero-argument")]
  );
  assert_eq!(table[8].0, "DuplicateTypeParameter");
  assert_eq!(
    table[8].1,
    &[Code::new("morandi::graphqlx::duplicate-type-parameter")]
  );
  assert_eq!(table[9].0, "ReservedName");
  assert_eq!(
    table[9].1,
    &[
      Code::new("morandi::schema::reserved-field-name"),
      Code::new("morandi::schema::reserved-argument-name"),
      Code::new("morandi::schema::reserved-enum-value-name"),
      Code::new("morandi::schema::reserved-input-field-name"),
      Code::new("morandi::schema::reserved-directive-argument-name"),
    ]
  );
  assert_eq!(table[10].0, "DuplicateMember");
  assert_eq!(
    table[10].1,
    &[
      Code::new("morandi::schema::duplicate-field-name"),
      Code::new("morandi::schema::duplicate-argument-name"),
      Code::new("morandi::schema::duplicate-enum-value"),
      Code::new("morandi::schema::duplicate-input-field-name"),
      Code::new("morandi::schema::duplicate-directive-argument-name"),
      Code::new("morandi::validation::variable-uniqueness"),
    ]
  );
  assert_eq!(table[11].0, "EmptyDefinition");
  assert_eq!(
    table[11].1,
    &[
      Code::new("morandi::schema::empty-fields-definition"),
      Code::new("morandi::schema::empty-union-members"),
      Code::new("morandi::schema::empty-enum-values"),
      Code::new("morandi::schema::empty-input-fields"),
    ]
  );
  assert_eq!(table[12].0, "MemberTypeKind");
  assert_eq!(
    table[12].1,
    &[
      Code::new("morandi::schema::field-type-not-output-type"),
      Code::new("morandi::schema::argument-type-not-input-type"),
      Code::new("morandi::schema::input-field-type-not-input-type"),
      Code::new("morandi::schema::directive-argument-type-not-input-type"),
      Code::new("morandi::validation::variables-are-input-types"),
      Code::new("morandi::graphqlx::constant-type-not-input-type"),
    ]
  );
  assert_eq!(table[13].0, "ImplementsNonInterface");
  assert_eq!(
    table[13].1,
    &[Code::new("morandi::schema::implements-non-interface")]
  );
  assert_eq!(table[14].0, "SelfImplementingInterface");
  assert_eq!(
    table[14].1,
    &[Code::new("morandi::schema::self-implementing-interface")]
  );
  assert_eq!(table[15].0, "UnionMembers");
  assert_eq!(
    table[15].1,
    &[
      Code::new("morandi::graphqlx::union-member-non-null"),
      Code::new("morandi::graphqlx::union-cycle"),
      Code::new("morandi::graphqlx::mixed-union"),
    ]
  );
  assert_eq!(table[16].0, "DeprecatedRequired");
  assert_eq!(
    table[16].1,
    &[
      Code::new("morandi::schema::deprecated-required-argument"),
      Code::new("morandi::schema::deprecated-required-input-field"),
    ]
  );
  assert_eq!(table[17].0, "OneOfFieldNotNullable");
  assert_eq!(
    table[17].1,
    &[Code::new("morandi::schema::one-of-field-not-nullable")]
  );
  assert_eq!(table[18].0, "OneOfFieldHasDefault");
  assert_eq!(
    table[18].1,
    &[Code::new("morandi::schema::one-of-field-has-default")]
  );
  assert_eq!(table[19].0, "OneOfOnInputObjectExtension");
  assert_eq!(
    table[19].1,
    &[Code::new(
      "morandi::schema::one-of-on-input-object-extension"
    )]
  );
  assert_eq!(table[20].0, "UnsupportedDirectiveLocation");
  assert_eq!(
    table[20].1,
    &[
      Code::new("morandi::schema::unsupported-directive-location"),
      Code::new("morandi::validation::directives-are-in-valid-locations"),
    ]
  );
  assert_eq!(table[21].0, "DuplicateDirectiveUse");
  assert_eq!(
    table[21].1,
    &[
      Code::new("morandi::schema::duplicate-directive-use"),
      Code::new("morandi::validation::directives-are-unique-per-location"),
    ]
  );
  assert_eq!(table[22].0, "DuplicateDirectiveArgumentUse");
  assert_eq!(
    table[22].1,
    &[
      Code::new("morandi::schema::duplicate-directive-argument-use"),
      Code::new("morandi::validation::argument-uniqueness"),
    ]
  );
  assert_eq!(table[23].0, "SelfReferentialDirective");
  assert_eq!(
    table[23].1,
    &[Code::new("morandi::schema::self-referential-directive")]
  );
  assert_eq!(table[24].0, "SpecifiedByOnBuiltInScalar");
  assert_eq!(
    table[24].1,
    &[Code::new(
      "morandi::schema::specified-by-on-built-in-scalar"
    )]
  );
  assert_eq!(table[25].0, "RootOperationTypeNotObject");
  assert_eq!(
    table[25].1,
    &[Code::new("morandi::schema::root-operation-type-not-object")]
  );
  assert_eq!(table[26].0, "SharedRootOperationType");
  assert_eq!(
    table[26].1,
    &[Code::new("morandi::schema::shared-root-operation-type")]
  );
  assert_eq!(table[27].0, "SchemaExtensionWithoutSchema");
  assert_eq!(
    table[27].1,
    &[Code::new(
      "morandi::schema::schema-extension-without-schema"
    )]
  );
  assert_eq!(table[28].0, "MissingQueryRootOperationType");
  assert_eq!(
    table[28].1,
    &[Code::new(
      "morandi::schema::missing-query-root-operation-type"
    )]
  );
  assert_eq!(table[29].0, "ExternMisuse");
  assert_eq!(
    table[29].1,
    &[Code::new("morandi::graphqlx::extern-misuse")]
  );
  assert_eq!(table[30].0, "ReprMisuse");
  assert_eq!(table[30].1, &[Code::new("morandi::graphqlx::repr-misuse")]);
  assert_eq!(table[31].0, "TierViolation");
  assert_eq!(table[31].1, &[Code::new("morandi::graphqlx::tier")]);
  assert_eq!(table[32].0, "CircularInputField");
  assert_eq!(
    table[32].1,
    &[
      Code::new("morandi::schema::circular-non-null-input-field"),
      Code::new("morandi::schema::circular-one-of-input-field"),
    ]
  );
  assert_eq!(table[33].0, "AliasMisuse");
  assert_eq!(table[33].1, &[Code::new("morandi::graphqlx::alias-misuse")]);
  assert_eq!(table[34].0, "OperationOutsideRoot");
  assert_eq!(
    table[34].1,
    &[Code::new("morandi::graphqlx::operation-outside-root")]
  );
  assert_eq!(table[35].0, "UnusedVariable");
  assert_eq!(
    table[35].1,
    &[Code::new("morandi::validation::all-variables-used")]
  );
}

/// A set's table lists each rule by its type's name, in field order, with the codes it lists.
#[test]
fn a_set_lists_each_rule_with_its_codes_in_field_order() {
  let table: &[(&str, &[Code])] = Pair::TABLE;
  assert_eq!(table.len(), 2);
  assert_eq!(table[0].0, "First");
  assert_eq!(table[0].1, &[FIRST]);
  assert_eq!(table[1].0, "Second");
  assert_eq!(table[1].1, &[SECOND, AGAIN]);
}

/// A set's every hook calls each rule's, in field order, and what each reports is kept.
#[test]
fn a_set_calls_each_rule_in_field_order_and_keeps_what_each_reports() {
  let log: Log = Log::default();
  let mut pair = Pair {
    first: First {
      log: Rc::clone(&log),
    },
    second: Second {
      log: Rc::clone(&log),
    },
  };
  let root: Package<&str> = Package::new("app", Layout::Directory, Tier::Std);
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());

  // Over the supplied packages, the walk enters the root package's root module and nothing else.
  let diagnostics = visit(&analysis, Packages::Supplied, &mut pair);
  assert_eq!(
    *log.borrow(),
    [
      ("First", "begin"),
      ("Second", "begin"),
      ("First", "enter_module"),
      ("Second", "enter_module"),
      ("First", "end"),
      ("Second", "end"),
    ]
  );
  let codes: Vec<Code> = diagnostics
    .iter()
    .map(|diagnostic: &Diagnostic| diagnostic.code())
    .collect::<Vec<Code>>();
  assert_eq!(codes, [FIRST, SECOND]);
}

/// Every hook that the trait has is one that a set of rules forwards, and each composition of
/// visitors as often as `begin`: one that is left out is called on nobody.
#[test]
fn each_hook_is_forwarded() {
  let within = |text: &'static str| -> &'static str {
    let start = text.find("pub trait Visitor {").expect("the trait");
    let end = text[start..].find("\n}\n").expect("its end");
    &text[start..start + end]
  };
  let hooks: Vec<&str> = within(include_str!("../visitor/mod.rs"))
    .lines()
    .filter_map(|line| line.strip_prefix("  fn ")?.split('(').next())
    .collect();
  assert!(hooks.contains(&"begin") && hooks.contains(&"selection"));
  let times = |text: &str, hook: &str| text.matches(&format!("fn {hook}(")).count();
  let (set, composed) = (
    include_str!("../rules.rs"),
    include_str!("../visitor/compose.rs"),
  );
  for hook in hooks {
    assert_eq!(times(set, hook), 1, "a set of rules forwards `{hook}`");
    let expected = times(composed, "begin");
    assert_eq!(times(composed, hook), expected, "each forwards `{hook}`");
  }
}

/// A walk with all five position-reading rules constructs the table once, and a walk where no rule
/// asks constructs none.
#[cfg(feature = "std")]
#[test]
fn positions_table_is_built_once_for_all_five_rules_and_not_when_unrequested() {
  use super::{DeprecatedRequired, MemberTypeKind, OneOfFieldNotNullable, UnionMembers};
  use crate::graphqlx::{DiagnosticKind, SourceFile, code::schema, positions};

  let source = "\
type Obj { x: Int }
input In { x: Int }
type Box<T> { v: T }
input Dep<T> { a: T @deprecated }
input Choice<T> @oneOf { a: T }
input Hold<T> { r: T }
union Either<T> = Obj | T
type Query {
  out: Box<In>
  either: Either<Obj!>
  f(a: Dep<Int!>, b: Choice<Int!>, c: Hold<TypeRef>): Int
}
";
  let root = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("schema.graphqlx", source)]);

  let before = positions::constructions();
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
  assert_eq!(positions::constructions() - before, 1);
  assert!(analysis.model().unions().any_generic());

  let reported: Vec<Code> = analysis
    .diagnostics()
    .iter()
    .map(|diagnostic: &Diagnostic| diagnostic.code())
    .collect();
  for expected in [
    schema::FIELD_TYPE_NOT_OUTPUT_TYPE,
    schema::DEPRECATED_REQUIRED_INPUT_FIELD,
    schema::ONE_OF_FIELD_NOT_NULLABLE,
    DiagnosticKind::TypeRefMisuse.code(),
    DiagnosticKind::UnionMemberNonNull.code(),
  ] {
    assert!(
      reported.contains(&expected),
      "expected diagnostic {expected:?}, got {reported:?}"
    );
  }

  // Walking with all five rules through `visit` also builds `Positions` exactly once.
  let before = positions::constructions();
  let _ = visit(
    &analysis,
    Packages::Supplied,
    &mut Rules::of(&Options::new()),
  );
  assert_eq!(positions::constructions() - before, 1);

  // Walking with visitors that never ask for `Positions` builds none.
  let before = positions::constructions();
  let _ = visit(&analysis, Packages::Supplied, &mut Pair::default());
  let _ = visit(&analysis, Packages::Supplied, &mut ());
  assert_eq!(positions::constructions() - before, 0);

  // Over a schema with no type occurrences or applications, the four rules that read `Positions`
  // lazily on first use build none. (`TypeRefMisuse::begin` always builds `Reach::of` over every
  // package's definitions, so a walk that includes `TypeRefMisuse` builds `Positions` once.)
  let unused_root = Package::new("app", Layout::Flat, Tier::Std).with_files([SourceFile::new(
    "schema.graphqlx",
    "scalar S\nenum E { A }\n",
  )]);
  let unused = analyze(&unused_root, &[], &Limits::new(), &Options::new());
  let mut lazy_four = (
    DeprecatedRequired::default(),
    MemberTypeKind::default(),
    OneOfFieldNotNullable::default(),
    UnionMembers::default(),
  );
  let before = positions::constructions();
  let _ = visit(&unused, Packages::Supplied, &mut lazy_four);
  assert_eq!(positions::constructions() - before, 0);
}
