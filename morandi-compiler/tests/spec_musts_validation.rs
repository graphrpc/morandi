//! GraphQL September 2025 executable document validation tests (§5) covering missing composite
//! subselections, union direct fields, `@skip`/`@include` on subscription root selections and
//! fragments, `SameResponseShape` list/nested-composite merging, all four fragment spread
//! overlap combinations, and `AreTypesCompatible` list/nullability variable checks.

#![cfg(all(any(feature = "std", feature = "alloc"), feature = "graphql"))]
#![allow(missing_docs)]

use morandi_compiler::{
  graphql::{Budget, Collect, Rule, Scratch, validate_executable},
  schema::Schema,
};
use morandi_parser::graphql::syntactic::{self, executable_document, type_system_document};

const SCHEMA_SDL: &str = r#"
type Query {
  dog: Dog
  cat: Cat
  pet: Pet
  human: Human
  catOrDog: CatOrDog
  humanOrAlien: HumanOrAlien
  scalarInt: Int
  intList: [Int]
  intMatrix: [[Int]]
  takeInt(x: Int): Boolean
  takeIntList(x: [Int]): Boolean
  takeNonNullIntList(x: [Int!]): Boolean
  takeNonNullListOfNonNullInt(x: [Int!]!): Boolean
  takeNestedNonNullIntList(x: [[Int!]]): Boolean
  takeNonNullIntListWithDefault(x: [Int!]! = [1]): Boolean
}

type Subscription {
  newMessage: Message
  otherEvent: Message
}

type Message {
  body: String
}

interface Pet {
  name: String!
}

interface Sentient {
  name: String!
}

interface Intelligent {
  iq: Int
}

type Dog implements Pet {
  name: String!
  barkVolume: Int
  bestFriend: DogFriend
  values: [Int]
}

type Cat implements Pet {
  name: String!
  meowVolume: Int
  bestFriend: CatFriend
  values: Int
}

type DogFriend {
  label: String
}

type CatFriend {
  label: Int
}

type Human implements Sentient & Intelligent {
  name: String!
  iq: Int
  pets: [Pet]
}

type Alien implements Sentient & Intelligent {
  name: String!
  iq: Int
}

union CatOrDog = Cat | Dog
union HumanOrAlien = Human | Alien
"#;

fn schema() -> Schema {
  let doc =
    syntactic::parse::<str, _>(type_system_document, SCHEMA_SDL).expect("validation schema parses");
  Schema::build(&doc).expect("validation schema builds")
}

fn fired_rules(schema: &Schema, source: &str) -> Vec<Rule> {
  let doc = syntactic::parse::<str, _>(executable_document, source)
    .unwrap_or_else(|errs| panic!("document failed to parse:\n{source}\nerrors: {errs:?}"));
  let mut scratch = Scratch::default();
  let mut diagnostics = Vec::new();
  let mut collect = Collect::new(&mut diagnostics);
  let _ = validate_executable(schema, &doc, &mut scratch, &Budget::default(), &mut collect);
  let mut rules: Vec<Rule> = diagnostics.into_iter().map(|d| d.rule()).collect();
  rules.sort_unstable();
  rules.dedup();
  rules
}

/// §2.6, §3.6, §5.3.3: fields returning Object, Interface, Union, or wrapped composite types
/// must supply a non-empty subselection set.
#[test]
fn composite_fields_without_subselection_are_refused() {
  let schema = schema();
  let cases: &[(&str, &str)] = &[
    ("bare object field", "{ dog }"),
    ("bare interface field", "{ pet }"),
    ("bare union field", "{ catOrDog }"),
    ("bare list-of-interface field", "{ human { pets } }"),
    ("nested object field", "{ dog { bestFriend } }"),
  ];
  for &(label, query) in cases {
    assert_eq!(
      fired_rules(&schema, query),
      vec![Rule::LeafFieldSelections],
      "expected LeafFieldSelections for {label}: `{query}`"
    );
  }
}

/// §3.8 & §5.3.1: no field other than `__typename` may be queried directly on a Union type.
#[test]
fn direct_non_typename_field_on_union_is_refused() {
  let schema = schema();
  assert!(fired_rules(&schema, "{ catOrDog { __typename } }").is_empty());
  assert_eq!(
    fired_rules(&schema, "{ catOrDog { name } }"),
    vec![Rule::FieldSelections]
  );
  assert_eq!(
    fired_rules(&schema, "{ catOrDog { barkVolume } }"),
    vec![Rule::FieldSelections]
  );
}

/// §5.2.4.1: `@skip` and `@include` are forbidden on subscription root fields, inline fragments,
/// and fragment spreads (including inside root fragments).
#[test]
fn subscription_root_forbids_skip_and_include_on_all_selection_kinds() {
  let schema = schema();
  let cases: &[(&str, &str)] = &[
    (
      "skip literal on root field",
      "subscription { newMessage @skip(if: false) { body } }",
    ),
    (
      "skip variable on root field",
      "subscription S($b: Boolean!) { newMessage @skip(if: $b) { body } }",
    ),
    (
      "skip on root inline fragment",
      "subscription { ... on Subscription @skip(if: false) { newMessage { body } } }",
    ),
    (
      "include on root inline fragment",
      "subscription { ... on Subscription @include(if: true) { newMessage { body } } }",
    ),
    (
      "skip on root fragment spread",
      "subscription { ...F @skip(if: false) } fragment F on Subscription { newMessage { body } }",
    ),
    (
      "include on root fragment spread",
      "subscription { ...F @include(if: true) } fragment F on Subscription { newMessage { body } }",
    ),
    (
      "skip on field inside root fragment",
      "subscription { ...F } fragment F on Subscription { newMessage @skip(if: false) { body } }",
    ),
    (
      "include on field inside root fragment",
      "subscription { ...F } fragment F on Subscription { newMessage @include(if: true) { body } }",
    ),
  ];

  for &(label, query) in cases {
    assert_eq!(
      fired_rules(&schema, query),
      vec![Rule::SingleRootField],
      "expected SingleRootField for {label}: `{query}`"
    );
  }

  // Nested `@skip` / `@include` below the root field remains valid.
  assert!(
    fired_rules(
      &schema,
      "subscription { newMessage { body @skip(if: false) } }"
    )
    .is_empty()
  );
}

/// §5.3.2 (`SameResponseShape`): merging a List return type with a non-List return type, or
/// merging composite fields on disjoint concrete Objects whose subfields have incompatible leaf
/// shapes, must be refused.
#[test]
fn same_response_shape_refuses_list_mismatch_and_disjoint_composite_subfield_conflicts() {
  let schema = schema();
  let cases: &[(&str, &str)] = &[
    (
      "list vs non-list on same object",
      "{ x: intList x: scalarInt }",
    ),
    (
      "nested list vs flat list on same object",
      "{ x: intMatrix x: intList }",
    ),
    (
      "list vs non-list across disjoint concrete objects",
      "{ pet { ... on Dog { values } ... on Cat { values } } }",
    ),
    (
      "disjoint concrete objects whose merged composite subfield has conflicting leaf types",
      "{ pet { ... on Dog { bestFriend { label } } ... on Cat { bestFriend { label } } } }",
    ),
    (
      "disjoint concrete objects with aliased conflicting nested leaf shapes",
      "{ catOrDog { ... on Dog { f: bestFriend { k: label } } ... on Cat { f: bestFriend { k: label } } } }",
    ),
  ];
  for &(label, query) in cases {
    assert_eq!(
      fired_rules(&schema, query),
      vec![Rule::FieldSelectionMerging],
      "expected FieldSelectionMerging for {label}: `{query}`"
    );
  }
}

/// §5.5.2.3: fragment spread possibility across all four object/abstract combinations (both
/// named and inline fragments).
#[test]
fn fragment_spread_possibility_across_all_four_combinations() {
  let schema = schema();
  let invalid_cases: &[(&str, &str)] = &[
    (
      "object in different object (inline)",
      "{ dog { ... on Cat { meowVolume } } }",
    ),
    (
      "object in different object (named)",
      "{ dog { ...CatFrag } } fragment CatFrag on Cat { meowVolume }",
    ),
    (
      "object not implementing enclosing interface",
      "{ pet { ... on Human { name } } }",
    ),
    (
      "object not in enclosing union",
      "{ catOrDog { ... on Human { name } } }",
    ),
    (
      "interface not implemented by enclosing object",
      "{ dog { ... on Sentient { name } } }",
    ),
    (
      "union not containing enclosing object",
      "{ dog { ... on HumanOrAlien { __typename } } }",
    ),
    (
      "disjoint interface inside interface",
      "{ pet { ... on Sentient { name } } }",
    ),
    (
      "disjoint union inside interface",
      "{ pet { ... on HumanOrAlien { __typename } } }",
    ),
    (
      "disjoint interface inside union",
      "{ catOrDog { ... on Sentient { name } } }",
    ),
    (
      "disjoint union inside union",
      "{ catOrDog { ... on HumanOrAlien { __typename } } }",
    ),
  ];
  for &(label, query) in invalid_cases {
    assert_eq!(
      fired_rules(&schema, query),
      vec![Rule::FragmentSpreadIsPossible],
      "expected FragmentSpreadIsPossible for {label}: `{query}`"
    );
  }

  let valid_cases: &[(&str, &str)] = &[
    ("same object", "{ dog { ... on Dog { name } } }"),
    (
      "object in implemented interface",
      "{ pet { ... on Dog { barkVolume } } }",
    ),
    (
      "object in containing union",
      "{ catOrDog { ... on Dog { barkVolume } } }",
    ),
    (
      "implemented interface in object",
      "{ dog { ... on Pet { name } } }",
    ),
    (
      "containing union in object",
      "{ dog { ... on CatOrDog { __typename } } }",
    ),
    (
      "overlapping interfaces",
      "{ human { ... on Sentient { ... on Intelligent { iq } } } }",
    ),
    (
      "overlapping union and interface",
      "{ humanOrAlien { ... on Sentient { name } } }",
    ),
  ];
  for &(label, query) in valid_cases {
    assert!(
      fired_rules(&schema, query).is_empty(),
      "valid fragment spread `{label}` was refused: `{query}`"
    );
  }
}

/// §5.8.5 (`AreTypesCompatible`): nested list item non-nullability and list cardinality
/// mismatches must be refused, even when outer defaults are present.
#[test]
fn variable_usage_refuses_nested_list_nullability_and_cardinality_mismatches() {
  let schema = schema();
  let invalid_cases: &[(&str, &str)] = &[
    (
      "nullable item list into non-null item list",
      "query Q($v: [Int]) { takeNonNullIntList(x: $v) }",
    ),
    (
      "non-null list of nullable items into non-null list of non-null items",
      "query Q($v: [Int]!) { takeNonNullListOfNonNullInt(x: $v) }",
    ),
    (
      "nullable item list into non-null list with location default",
      "query Q($v: [Int]) { takeNonNullIntListWithDefault(x: $v) }",
    ),
    (
      "nullable item list with variable default into non-null item list",
      "query Q($v: [Int] = [1]) { takeNonNullIntList(x: $v) }",
    ),
    (
      "nested list nullable inner item into non-null inner item",
      "query Q($v: [[Int]]) { takeNestedNonNullIntList(x: $v) }",
    ),
    (
      "scalar variable into list argument",
      "query Q($v: Int) { takeIntList(x: $v) }",
    ),
    (
      "non-null scalar variable into list argument",
      "query Q($v: Int!) { takeIntList(x: $v) }",
    ),
    (
      "list variable into scalar argument",
      "query Q($v: [Int]) { takeInt(x: $v) }",
    ),
    (
      "nested list variable into flat list argument",
      "query Q($v: [[Int]]) { takeIntList(x: $v) }",
    ),
    (
      "flat list variable into nested list argument",
      "query Q($v: [Int]) { takeNestedNonNullIntList(x: $v) }",
    ),
  ];

  for &(label, query) in invalid_cases {
    assert_eq!(
      fired_rules(&schema, query),
      vec![Rule::AllVariableUsagesAreAllowed],
      "expected AllVariableUsagesAreAllowed for {label}: `{query}`"
    );
  }
}

/// §5.4.3, §5.5.1.2, §5.5.1.3, §5.6.1, §5.7.2, §5.7.3: additional executable edge cases covering
/// inline fragment type existence/kind, required directive arguments with omission or `null`,
/// variable default coercion, and directive location/uniqueness across executable positions.
#[test]
fn inline_fragments_directives_and_variable_defaults_enforce_spec_rules() {
  let schema = schema();
  let cases: &[(&str, &str, &[Rule])] = &[
    (
      "inline fragment on unknown type",
      "{ dog { ... on MissingType { name } } }",
      &[Rule::FragmentSpreadTypeExistence],
    ),
    (
      "inline fragment on scalar type",
      "{ dog { ... on Int { name } } }",
      &[Rule::FragmentsOnCompositeTypes],
    ),
    (
      "missing required directive argument",
      "{ dog { name @skip } }",
      &[Rule::RequiredArguments],
    ),
    (
      "explicit null for required directive argument",
      "{ dog { name @include(if: null) } }",
      &[Rule::RequiredArguments],
    ),
    (
      "wrong type in variable default value",
      "query Q($v: Int = \"nope\") { takeInt(x: $v) }",
      &[Rule::ValuesOfCorrectType],
    ),
    (
      "directive used on fragment definition outside declared locations",
      "{ dog { ...F } } fragment F on Dog @skip(if: false) { name }",
      &[Rule::DirectivesAreInValidLocations],
    ),
    (
      "directive used on variable definition outside declared locations",
      "query Q($v: Int @skip(if: false)) { takeInt(x: $v) }",
      &[Rule::DirectivesAreInValidLocations],
    ),
    (
      "duplicate non-repeatable directive on inline fragment",
      "{ dog { ... on Dog @include(if: true) @include(if: true) { name } } }",
      &[Rule::DirectivesAreUniquePerLocation],
    ),
    (
      "two anonymous operations",
      "{ scalarInt } { scalarInt }",
      &[Rule::LoneAnonymousOperation],
    ),
  ];

  for &(label, query, expected) in cases {
    assert_eq!(
      fired_rules(&schema, query),
      expected.to_vec(),
      "unexpected rules for {label}: `{query}`"
    );
  }
}
