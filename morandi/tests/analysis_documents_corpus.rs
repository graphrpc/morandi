//! GraphQL documents as files of a package, held against GraphQL's own validator: what the
//! validator refuses the analysis refuses, under the code that it has for the same rule, and what
//! the validator takes it takes.
//!
//! The documents are those of the validator's own corpus, one that breaks each rule and one beside
//! it that breaks none, over the schema that the specification draws its examples from. An
//! operation without a name is given one, since each operation of a package has a name.
#![cfg(all(
  any(feature = "std", feature = "alloc"),
  feature = "analysis",
  feature = "validator"
))]

use std::collections::BTreeSet;

use morandi::{
  analysis::graphqlx::{
    Analysis, Diagnostic, Layout, Limits, Options, Package, SourceFile, Tier, analyze, validation,
  },
  diagnostic::{Code, Diagnose},
  validator::Rule,
};

#[allow(dead_code)]
#[path = "support/validator_corpus.rs"]
mod corpus;

use corpus::{FIXTURES, Fixture, SCHEMA};

/// Each rule of the validator that the analysis holds a document to, with the code that it has
/// here: the validator's, but where the rule is one over types as well.
const HELD: &[(Rule, Code)] = &[
  (
    Rule::OperationTypeExistence,
    validation::OPERATION_TYPE_EXISTENCE,
  ),
  (
    Rule::OperationNameUniqueness,
    validation::OPERATION_NAME_UNIQUENESS,
  ),
  (Rule::FieldSelections, validation::FIELD_SELECTIONS),
  (Rule::LeafFieldSelections, validation::LEAF_FIELD_SELECTIONS),
  (Rule::ArgumentNames, validation::ARGUMENT_NAMES),
  (Rule::ArgumentUniqueness, validation::ARGUMENT_UNIQUENESS),
  (Rule::RequiredArguments, validation::REQUIRED_ARGUMENTS),
  (
    Rule::FragmentNameUniqueness,
    validation::FRAGMENT_NAME_UNIQUENESS,
  ),
  (
    Rule::FragmentSpreadTypeExistence,
    validation::FRAGMENT_SPREAD_TYPE_EXISTENCE,
  ),
  (
    Rule::FragmentsOnCompositeTypes,
    validation::FRAGMENTS_ON_COMPOSITE_TYPES,
  ),
  (
    Rule::FragmentSpreadTargetDefined,
    validation::FRAGMENT_SPREAD_TARGET_DEFINED,
  ),
  (
    Rule::FragmentSpreadsMustNotFormCycles,
    validation::FRAGMENT_SPREADS_MUST_NOT_FORM_CYCLES,
  ),
  (
    Rule::FragmentSpreadIsPossible,
    validation::FRAGMENT_SPREAD_IS_POSSIBLE,
  ),
  (
    Rule::ValuesOfCorrectType,
    validation::VALUES_OF_CORRECT_TYPE,
  ),
  (
    Rule::InputObjectFieldNames,
    validation::INPUT_OBJECT_FIELD_NAMES,
  ),
  (
    Rule::InputObjectRequiredFields,
    validation::INPUT_OBJECT_REQUIRED_FIELDS,
  ),
  (
    Rule::InputObjectFieldUniqueness,
    validation::INPUT_OBJECT_FIELD_UNIQUENESS,
  ),
  (
    Rule::DirectivesAreDefined,
    validation::DIRECTIVES_ARE_DEFINED,
  ),
  (
    Rule::DirectivesAreInValidLocations,
    validation::DIRECTIVES_ARE_IN_VALID_LOCATIONS,
  ),
  (
    Rule::DirectivesAreUniquePerLocation,
    validation::DIRECTIVES_ARE_UNIQUE_PER_LOCATION,
  ),
  (Rule::VariableUniqueness, validation::VARIABLE_UNIQUENESS),
  (
    Rule::VariablesAreInputTypes,
    validation::VARIABLES_ARE_INPUT_TYPES,
  ),
  (Rule::AllVariablesUsed, validation::ALL_VARIABLES_USED),
  (
    Rule::AllVariableUsagesAreAllowed,
    validation::ALL_VARIABLE_USAGES_ARE_ALLOWED,
  ),
  (
    Rule::NoSchemaIntrospection,
    validation::NO_SCHEMA_INTROSPECTION,
  ),
];

/// Each rule that has no meaning for the documents of a package, with why.
const FALLS_AWAY: &[(Rule, &str)] = &[
  (Rule::LoneAnonymousOperation, "each operation has a name"),
  (
    Rule::FragmentsMustBeUsed,
    "a program uses a fragment, and so do other packages",
  ),
  (Rule::MergeDepthBudget, "the analysis has limits of its own"),
  (Rule::MergeWorkBudget, "the analysis has limits of its own"),
  (
    Rule::ValidationWorkBudget,
    "the analysis has limits of its own",
  ),
];

/// Each rule that the analysis does not hold a document to yet.
const TO_COME: &[Rule] = &[
  Rule::SingleRootField,
  Rule::FieldSelectionMerging,
  Rule::AllVariableUsesDefined,
];

/// `document`, whose first operation has a name.
fn named(document: &str) -> String {
  if document.starts_with('{') {
    format!("query Unnamed {document}")
  } else {
    String::from(document)
  }
}

/// The analysis of `document`, a file of the package that has the schema `sdl`.
fn analyzed(sdl: &str, document: &str) -> Analysis {
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std).with_files([
    SourceFile::new("schema.graphql", sdl),
    SourceFile::new("z.graphql", document),
  ]);
  analyze(&root, &[], &Limits::new(), &Options::new())
}

/// The codes that the analysis reports, each once.
fn codes(analysis: &Analysis) -> BTreeSet<&'static str> {
  analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| report.code().as_str())
    .collect()
}

/// Every rule of the validator is held, falls away, or is still to come, and is one of the three.
#[test]
fn each_rule_is_accounted_for() {
  let mut listed: Vec<Rule> = HELD.iter().map(|row| row.0).collect();
  listed.extend(FALLS_AWAY.iter().map(|row| row.0));
  listed.extend(TO_COME);
  for rule in Rule::ALL {
    let times = listed.iter().filter(|one| *one == rule).count();
    assert_eq!(times, 1, "{rule:?}");
  }
  assert_eq!(listed.len(), Rule::ALL.len());
  for (_, code) in HELD {
    assert!(validation::ALL.contains(code), "{code}");
  }
}

/// What the validator says of each document of its corpus the analysis says, as far as it holds the
/// rule.
#[test]
fn the_validators_documents_are_judged_alike() {
  let mut seen: BTreeSet<&str> = BTreeSet::new();
  for Fixture {
    rule,
    schema,
    invalid,
    fires,
    valid,
    ..
  } in FIXTURES
  {
    let sdl = schema.unwrap_or(SCHEMA);
    let analysis = analyzed(sdl, &named(valid));
    assert!(
      analysis.is_ok(),
      "{rule:?}: {valid}: {:#?}",
      analysis.diagnostics()
    );
    let expected: BTreeSet<&str> = HELD
      .iter()
      .filter(|(held, _)| fires.contains(held))
      .map(|(_, code)| code.as_str())
      .collect();
    let found = codes(&analyzed(sdl, &named(invalid)));
    assert_eq!(found, expected, "{rule:?}: {invalid}");
    seen.extend(found);
  }
  for (rule, code) in HELD {
    assert!(seen.contains(code.as_str()), "no document breaks {rule:?}");
  }
}
