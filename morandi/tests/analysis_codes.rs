//! The `morandi::schema` codes the GraphQLx analyzer shares with GraphQL's own validator, the
//! registry `graphqlx::schema`: each public constant is the schema builder's code of the kind it
//! names, and `schema::ALL` lists each once, in declaration order, as a kebab-case code of the
//! family; every shared code an analysis of the schema corpus reports, and every one a rule of
//! morandi's lists, has its constant; and every constant is reported on a fixture of that corpus or
//! listed by a rule. Together, every shared code the analysis reports is public and in `ALL`, and
//! nothing else is.
//!
//! The registry golden holds no row for a constant: each constant IS a `SchemaErrorKind`'s code,
//! whose row the golden has, and two rows with one code are what `diagnostic_codes.rs` refuses.
//!
//! `graphqlx::validation` is the same for the rules over operations and fragments, whose codes are
//! those of GraphQL's `Rule`s.
#![cfg(all(
  any(feature = "std", feature = "alloc"),
  feature = "analysis",
  feature = "validator"
))]

use morandi::{
  analysis::graphqlx::{
    Analysis, DiagnosticKind, Layout, Limits, Options, Package, SourceFile, Tier, analyze, schema,
    test_support::RULES, validation,
  },
  diagnostic::{Code, Diagnose},
  validator::{Rule, SchemaErrorKind},
};

// The draft §3 corpus: an SDL for each kind of the schema builder's that a parsed document reaches.
// The module also carries what this file does not read, which would be a `dead_code` denial under
// CI's `-Dwarnings`; allowed at the include, as its other readers do.
#[allow(dead_code)]
#[path = "support/validator_corpus.rs"]
mod corpus;

use corpus::SCHEMA_FIXTURES;

/// The analysis of the SDL `sdl`, a fixture of the draft §3 corpus, as the one file of a `Flat`
/// root package.
fn analyzed(sdl: &str) -> Analysis {
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("schema.graphqlx", sdl)]);
  analyze(&root, &[], &Limits::new(), &Options::new())
}

/// Each shared code, with the kind of the schema builder's it is, in the module's declaration
/// order.
const SHARED: &[(Code, SchemaErrorKind)] = &[
  (
    schema::DUPLICATE_TYPE_NAME,
    SchemaErrorKind::DuplicateTypeName,
  ),
  (
    schema::DUPLICATE_DIRECTIVE_DEFINITION,
    SchemaErrorKind::DuplicateDirectiveDefinition,
  ),
  (
    schema::RESERVED_TYPE_NAME,
    SchemaErrorKind::ReservedTypeName,
  ),
  (
    schema::REDEFINED_BUILT_IN_TYPE,
    SchemaErrorKind::RedefinedBuiltInType,
  ),
  (
    schema::RESERVED_DIRECTIVE_NAME,
    SchemaErrorKind::ReservedDirectiveName,
  ),
  (schema::UNDEFINED_TYPE, SchemaErrorKind::UndefinedType),
  (
    schema::UNDEFINED_DIRECTIVE,
    SchemaErrorKind::UndefinedDirective,
  ),
  (
    schema::UNDEFINED_EXTENSION_TARGET,
    SchemaErrorKind::UndefinedExtensionTarget,
  ),
  (
    schema::UNDEFINED_IMPLEMENTS_INTERFACE,
    SchemaErrorKind::UndefinedImplementsInterface,
  ),
  (
    schema::UNDEFINED_UNION_MEMBER,
    SchemaErrorKind::UndefinedUnionMember,
  ),
  (
    schema::UNDEFINED_ROOT_OPERATION_TYPE,
    SchemaErrorKind::UndefinedRootOperationType,
  ),
  (
    schema::EXTENSION_KIND_MISMATCH,
    SchemaErrorKind::ExtensionKindMismatch,
  ),
  (
    schema::UNDEFINED_DIRECTIVE_ARGUMENT,
    SchemaErrorKind::UndefinedDirectiveArgument,
  ),
  (
    schema::DUPLICATE_ROOT_OPERATION_TYPE,
    SchemaErrorKind::DuplicateRootOperationType,
  ),
  (
    schema::DUPLICATE_SCHEMA_DEFINITION,
    SchemaErrorKind::DuplicateSchemaDefinition,
  ),
  (
    schema::INTROSPECTION_TYPE_EXTENSION,
    SchemaErrorKind::IntrospectionTypeExtension,
  ),
  (
    schema::RESERVED_FIELD_NAME,
    SchemaErrorKind::ReservedFieldName,
  ),
  (
    schema::RESERVED_ARGUMENT_NAME,
    SchemaErrorKind::ReservedArgumentName,
  ),
  (
    schema::RESERVED_ENUM_VALUE_NAME,
    SchemaErrorKind::ReservedEnumValueName,
  ),
  (
    schema::RESERVED_INPUT_FIELD_NAME,
    SchemaErrorKind::ReservedInputFieldName,
  ),
  (
    schema::RESERVED_DIRECTIVE_ARGUMENT_NAME,
    SchemaErrorKind::ReservedDirectiveArgumentName,
  ),
  (
    schema::DUPLICATE_FIELD_NAME,
    SchemaErrorKind::DuplicateFieldName,
  ),
  (
    schema::DUPLICATE_ARGUMENT_NAME,
    SchemaErrorKind::DuplicateArgumentName,
  ),
  (
    schema::DUPLICATE_ENUM_VALUE,
    SchemaErrorKind::DuplicateEnumValue,
  ),
  (
    schema::DUPLICATE_INPUT_FIELD_NAME,
    SchemaErrorKind::DuplicateInputFieldName,
  ),
  (
    schema::DUPLICATE_DIRECTIVE_ARGUMENT_NAME,
    SchemaErrorKind::DuplicateDirectiveArgumentName,
  ),
  (
    schema::EMPTY_FIELDS_DEFINITION,
    SchemaErrorKind::EmptyFieldsDefinition,
  ),
  (
    schema::EMPTY_UNION_MEMBERS,
    SchemaErrorKind::EmptyUnionMembers,
  ),
  (schema::EMPTY_ENUM_VALUES, SchemaErrorKind::EmptyEnumValues),
  (
    schema::EMPTY_INPUT_FIELDS,
    SchemaErrorKind::EmptyInputFields,
  ),
  (
    schema::FIELD_TYPE_NOT_OUTPUT_TYPE,
    SchemaErrorKind::FieldTypeNotOutputType,
  ),
  (
    schema::ARGUMENT_TYPE_NOT_INPUT_TYPE,
    SchemaErrorKind::ArgumentTypeNotInputType,
  ),
  (
    schema::INPUT_FIELD_TYPE_NOT_INPUT_TYPE,
    SchemaErrorKind::InputFieldTypeNotInputType,
  ),
  (
    schema::DIRECTIVE_ARGUMENT_TYPE_NOT_INPUT_TYPE,
    SchemaErrorKind::DirectiveArgumentTypeNotInputType,
  ),
  (
    schema::IMPLEMENTS_NON_INTERFACE,
    SchemaErrorKind::ImplementsNonInterface,
  ),
  (
    schema::SELF_IMPLEMENTING_INTERFACE,
    SchemaErrorKind::SelfImplementingInterface,
  ),
  (
    schema::DEPRECATED_REQUIRED_ARGUMENT,
    SchemaErrorKind::DeprecatedRequiredArgument,
  ),
  (
    schema::DEPRECATED_REQUIRED_INPUT_FIELD,
    SchemaErrorKind::DeprecatedRequiredInputField,
  ),
  (
    schema::ONE_OF_FIELD_NOT_NULLABLE,
    SchemaErrorKind::OneOfFieldNotNullable,
  ),
  (
    schema::ONE_OF_FIELD_HAS_DEFAULT,
    SchemaErrorKind::OneOfFieldHasDefault,
  ),
  (
    schema::ONE_OF_ON_INPUT_OBJECT_EXTENSION,
    SchemaErrorKind::OneOfOnInputObjectExtension,
  ),
  (
    schema::UNSUPPORTED_DIRECTIVE_LOCATION,
    SchemaErrorKind::UnsupportedDirectiveLocation,
  ),
  (
    schema::DUPLICATE_DIRECTIVE_USE,
    SchemaErrorKind::DuplicateDirectiveUse,
  ),
  (
    schema::DUPLICATE_DIRECTIVE_ARGUMENT_USE,
    SchemaErrorKind::DuplicateDirectiveArgumentUse,
  ),
  (
    schema::SELF_REFERENTIAL_DIRECTIVE,
    SchemaErrorKind::SelfReferentialDirective,
  ),
  (
    schema::SPECIFIED_BY_ON_BUILT_IN_SCALAR,
    SchemaErrorKind::SpecifiedByOnBuiltInScalar,
  ),
  (
    schema::ROOT_OPERATION_TYPE_NOT_OBJECT,
    SchemaErrorKind::RootOperationTypeNotObject,
  ),
  (
    schema::SHARED_ROOT_OPERATION_TYPE,
    SchemaErrorKind::SharedRootOperationType,
  ),
  (
    schema::SCHEMA_EXTENSION_WITHOUT_SCHEMA,
    SchemaErrorKind::SchemaExtensionWithoutSchema,
  ),
  (
    schema::MISSING_QUERY_ROOT_OPERATION_TYPE,
    SchemaErrorKind::MissingQueryRootOperationType,
  ),
  (
    schema::INVALID_DEFAULT_VALUE,
    SchemaErrorKind::InvalidDefaultValue,
  ),
  (
    schema::INVALID_DIRECTIVE_ARGUMENT_VALUE,
    SchemaErrorKind::InvalidDirectiveArgumentValue,
  ),
  (
    schema::MISSING_REQUIRED_DIRECTIVE_ARGUMENT,
    SchemaErrorKind::MissingRequiredDirectiveArgument,
  ),
  (
    schema::UNDEFINED_INPUT_OBJECT_FIELD,
    SchemaErrorKind::UndefinedInputObjectField,
  ),
  (
    schema::MISSING_REQUIRED_INPUT_OBJECT_FIELD,
    SchemaErrorKind::MissingRequiredInputObjectField,
  ),
  (
    schema::DUPLICATE_IMPLEMENTS_INTERFACE,
    SchemaErrorKind::DuplicateImplementsInterface,
  ),
  (
    schema::MISSING_TRANSITIVE_INTERFACE,
    SchemaErrorKind::MissingTransitiveInterface,
  ),
  (
    schema::MISSING_INTERFACE_FIELD,
    SchemaErrorKind::MissingInterfaceField,
  ),
  (
    schema::INVALID_INTERFACE_FIELD_TYPE,
    SchemaErrorKind::InvalidInterfaceFieldType,
  ),
  (
    schema::MISSING_INTERFACE_FIELD_ARGUMENT,
    SchemaErrorKind::MissingInterfaceFieldArgument,
  ),
  (
    schema::INVALID_INTERFACE_FIELD_ARGUMENT_TYPE,
    SchemaErrorKind::InvalidInterfaceFieldArgumentType,
  ),
  (
    schema::UNEXPECTED_REQUIRED_ARGUMENT,
    SchemaErrorKind::UnexpectedRequiredArgument,
  ),
  (
    schema::INTERFACE_FIELD_NOT_DEPRECATED,
    SchemaErrorKind::InterfaceFieldNotDeprecated,
  ),
  (
    schema::DUPLICATE_UNION_MEMBER,
    SchemaErrorKind::DuplicateUnionMember,
  ),
  (
    schema::CIRCULAR_NON_NULL_INPUT_FIELD,
    SchemaErrorKind::CircularNonNullInputField,
  ),
  (
    schema::CIRCULAR_ONE_OF_INPUT_FIELD,
    SchemaErrorKind::CircularOneOfInputField,
  ),
  (
    schema::INPUT_OBJECT_DEFAULT_VALUE_CYCLE,
    SchemaErrorKind::InputObjectDefaultValueCycle,
  ),
];

/// Each constant is the code the schema builder reports for the kind it names, and `schema::ALL`
/// holds them all, in the module's order: a constant whose string drifted, and an `ALL` that leaves
/// one out or reorders them, each fail here.
#[test]
fn each_shared_code_is_the_schema_builders() {
  assert_eq!(
    schema::ALL.len(),
    SHARED.len(),
    "`schema::ALL` holds {} codes, and the module {}",
    schema::ALL.len(),
    SHARED.len()
  );
  for ((constant, kind), listed) in SHARED.iter().zip(schema::ALL) {
    assert_eq!(
      listed, constant,
      "`schema::ALL` lists `{listed}` where the module declares `{constant}`"
    );
    assert_eq!(
      *constant,
      kind.code(),
      "the constant for `{kind:?}` is not the schema builder's code"
    );
  }
}

/// No shared code is listed twice, and each is `morandi::schema::` and a kebab-case rule.
#[test]
fn each_shared_code_is_listed_once_and_well_formed() {
  let mut codes: Vec<&str> = schema::ALL
    .iter()
    .map(|code: &Code| code.as_str())
    .collect();
  for code in &codes {
    let rule = code
      .strip_prefix("morandi::schema::")
      .unwrap_or_else(|| panic!("{code} is not in the `morandi::schema` family"));
    assert!(
      !rule.is_empty()
        && !rule.starts_with('-')
        && !rule.ends_with('-')
        && !rule.contains("--")
        && rule
          .bytes()
          .all(|byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'),
      "{code} is not kebab-case"
    );
  }
  let count = codes.len();
  codes.sort_unstable();
  codes.dedup();
  assert_eq!(codes.len(), count, "`schema::ALL` lists a code twice");
}

/// Each SDL of the draft §3 corpus, analysed as the one file of a `Flat` root package: every
/// `morandi::schema` code the analysis reports is in `schema::ALL`, so a shared code reported under a
/// string no constant names fails here. At least one row reports one, so that the test is not
/// empty.
#[test]
fn every_shared_code_an_analysis_reports_has_its_constant() {
  let mut shared = 0usize;
  for (kind, sdl, _) in SCHEMA_FIXTURES {
    let analysis = analyzed(sdl);
    for diagnostic in analysis.diagnostics() {
      let code = diagnostic.code();
      if !code.as_str().starts_with("morandi::schema::") {
        continue;
      }
      shared += 1;
      assert!(
        schema::ALL.contains(&code),
        "the fixture of `{kind:?}` reports `{code}`, which no constant of `graphqlx::schema` names"
      );
    }
  }
  assert!(
    shared > 0,
    "no fixture of the corpus made the analysis report a shared code"
  );
}

/// Each `morandi::schema` code a rule of morandi's lists is in `schema::ALL`: a rule's constant left out
/// of the registry fails here, whatever the fixtures fire.
#[test]
fn every_shared_code_a_rule_lists_is_registered() {
  let mut shared = 0usize;
  for (rule, codes) in RULES {
    for code in *codes {
      if !code.as_str().starts_with("morandi::schema::") {
        continue;
      }
      shared += 1;
      assert!(
        schema::ALL.contains(code),
        "`{rule}` lists `{code}`, which `schema::ALL` does not hold"
      );
    }
  }
  assert!(shared > 0, "no rule of morandi's lists a shared code");
}

/// Each code of `schema::ALL` is reported by the analysis of a fixture of the draft §3 corpus, or
/// listed by a rule of morandi's: a constant that names a code nothing reports fails here. Each
/// constant's kind has its fixture there, so each is reported on its own, and a rule's list is the
/// fallback.
#[test]
fn every_registered_code_is_reported_or_listed() {
  let mut seen: Vec<Code> = Vec::new();
  for (_, codes) in RULES {
    seen.extend_from_slice(codes);
  }
  for (_, sdl, _) in SCHEMA_FIXTURES {
    for diagnostic in analyzed(sdl).diagnostics() {
      seen.push(diagnostic.code());
    }
  }
  for code in schema::ALL {
    assert!(
      seen.contains(code),
      "`schema::ALL` holds `{code}`, which no fixture's analysis reports and no rule lists"
    );
  }
}

/// Each code that the analysis shares with GraphQL's validator of documents, with the validator's
/// rule it is, and a document that makes the analysis report it.
const SHARED_VALIDATION: &[(Code, Rule, &str)] = &[
  (
    validation::OPERATION_TYPE_EXISTENCE,
    Rule::OperationTypeExistence,
    "mutation M { a }",
  ),
  (
    validation::OPERATION_NAME_UNIQUENESS,
    Rule::OperationNameUniqueness,
    "query Q { a } query Q { a }",
  ),
  (
    validation::SINGLE_ROOT_FIELD,
    Rule::SingleRootField,
    "type Subscription { a: Int b: Int } subscription S { a b }",
  ),
  (
    validation::FIELD_SELECTIONS,
    Rule::FieldSelections,
    "query Q { b }",
  ),
  (
    validation::FIELD_SELECTION_MERGING,
    Rule::FieldSelectionMerging,
    "extend type Query { b: Int } query Q { a a: b }",
  ),
  (
    validation::LEAF_FIELD_SELECTIONS,
    Rule::LeafFieldSelections,
    "query Q { a { b } }",
  ),
  (
    validation::ARGUMENT_NAMES,
    Rule::ArgumentNames,
    "query Q { a(b: 1) }",
  ),
  (
    validation::ARGUMENT_UNIQUENESS,
    Rule::ArgumentUniqueness,
    "type A { a(b: Int): Int } fragment F on A { a(b: 1, b: 2) }",
  ),
  (
    validation::REQUIRED_ARGUMENTS,
    Rule::RequiredArguments,
    "type A { a(b: Int!): Int } fragment F on A { a }",
  ),
  (
    validation::FRAGMENT_NAME_UNIQUENESS,
    Rule::FragmentNameUniqueness,
    "fragment F on Query { a } fragment F on Query { a }",
  ),
  (
    validation::FRAGMENT_SPREAD_TYPE_EXISTENCE,
    Rule::FragmentSpreadTypeExistence,
    "fragment F on Nowhere { a }",
  ),
  (
    validation::FRAGMENTS_ON_COMPOSITE_TYPES,
    Rule::FragmentsOnCompositeTypes,
    "fragment F on Int { a }",
  ),
  (
    validation::FRAGMENT_SPREAD_TARGET_DEFINED,
    Rule::FragmentSpreadTargetDefined,
    "query Q { ...F }",
  ),
  (
    validation::FRAGMENT_SPREADS_MUST_NOT_FORM_CYCLES,
    Rule::FragmentSpreadsMustNotFormCycles,
    "fragment F on Query { ...F }",
  ),
  (
    validation::FRAGMENT_SPREAD_IS_POSSIBLE,
    Rule::FragmentSpreadIsPossible,
    "type A { a: Int } query Q { ... on A { a } }",
  ),
  (
    validation::VALUES_OF_CORRECT_TYPE,
    Rule::ValuesOfCorrectType,
    "extend type Query { b(c: Int): Int } query Q { b(c: true) }",
  ),
  (
    validation::INPUT_OBJECT_FIELD_NAMES,
    Rule::InputObjectFieldNames,
    "input I { a: Int } extend type Query { b(c: I): Int } query Q { b(c: { d: 1 }) }",
  ),
  (
    validation::INPUT_OBJECT_FIELD_UNIQUENESS,
    Rule::InputObjectFieldUniqueness,
    "input I { a: Int } extend type Query { b(c: I): Int } query Q { b(c: {a: 1, a: 2}) }",
  ),
  (
    validation::INPUT_OBJECT_REQUIRED_FIELDS,
    Rule::InputObjectRequiredFields,
    "input I { a: Int! } extend type Query { b(c: I): Int } query Q { b(c: {}) }",
  ),
  (
    validation::DIRECTIVES_ARE_DEFINED,
    Rule::DirectivesAreDefined,
    "query Q { a @b }",
  ),
  (
    validation::DIRECTIVES_ARE_IN_VALID_LOCATIONS,
    Rule::DirectivesAreInValidLocations,
    "query Q @skip(if: true) { a }",
  ),
  (
    validation::DIRECTIVES_ARE_UNIQUE_PER_LOCATION,
    Rule::DirectivesAreUniquePerLocation,
    "query Q { a @skip(if: true) @skip(if: false) }",
  ),
  (
    validation::VARIABLE_UNIQUENESS,
    Rule::VariableUniqueness,
    "extend type Query { b(c: Int): Int } query Q($a: Int, $a: Int) { b(c: $a) }",
  ),
  (
    validation::VARIABLES_ARE_INPUT_TYPES,
    Rule::VariablesAreInputTypes,
    "extend type Query { b(c: Int): Int } query Q($a: Query) { b(c: $a) }",
  ),
  (
    validation::ALL_VARIABLE_USES_DEFINED,
    Rule::AllVariableUsesDefined,
    "extend type Query { b(c: Int): Int } query Q { b(c: $d) }",
  ),
  (
    validation::ALL_VARIABLES_USED,
    Rule::AllVariablesUsed,
    "query Q($a: Int) { a }",
  ),
  (
    validation::ALL_VARIABLE_USAGES_ARE_ALLOWED,
    Rule::AllVariableUsagesAreAllowed,
    "extend type Query { b(c: Int!): Int } query Q($a: Int) { b(c: $a) }",
  ),
  (
    validation::NO_SCHEMA_INTROSPECTION,
    Rule::NoSchemaIntrospection,
    "query Q { __schema { a } }",
  ),
];

/// `validation::ALL` lists each shared code of a document once, each is the validator's own, and
/// the analysis reports each.
#[test]
fn each_code_of_a_document_is_the_validators_and_is_reported() {
  let listed: Vec<Code> = SHARED_VALIDATION.iter().map(|row| row.0).collect();
  assert_eq!(validation::ALL, listed);
  for (code, rule, document) in SHARED_VALIDATION {
    assert_eq!(*code, rule.code(), "{rule:?}");
    let text = format!("type Query {{ a: Int }} {document}");
    let found: Vec<Code> = analyzed(&text)
      .diagnostics()
      .iter()
      .map(|report| report.code())
      .collect();
    assert_eq!(found, [*code], "{document}");
  }
  for (rule, codes) in RULES {
    for code in *codes {
      assert!(
        !code.as_str().starts_with("morandi::validation::") || validation::ALL.contains(code),
        "`{rule}` lists `{code}`, which `validation::ALL` does not hold"
      );
    }
  }
}

/// The sentence of the README that says how many codes there are says how many the three lists
/// hold.
#[test]
fn the_readme_counts_the_codes() {
  let readme = include_str!("../README.md");
  for sentence in [
    format!(
      "feature: {} codes of the analyzer's own family",
      DiagnosticKind::ALL.len()
    ),
    format!("and {} of GraphQL's, `morandi::schema`", schema::ALL.len()),
    format!("and {} of its validator's", validation::ALL.len()),
  ] {
    assert!(readme.contains(&sentence), "the README says: {sentence}");
  }
}
