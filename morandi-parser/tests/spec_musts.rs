//! GraphQL September 2025 syntactic requirement tests covering ExecutableDocument refusing type
//! system definitions and extensions (§2.3, §5.1.1), brace-less definition/extension lookahead
//! before `{` (§3.3.2), and non-null type nesting refusal (§3.12).

#![cfg(all(any(feature = "std", feature = "alloc"), feature = "graphql"))]
#![allow(missing_docs)]

use morandi_parser::graphql::syntactic::{
  self, document, executable_document, type_system_document,
};

/// §2.3 & §5.1.1: an ExecutableDocument must contain only executable definitions (operations and
/// fragments) and must refuse every kind of type-system definition or extension.
#[test]
fn executable_document_refuses_type_system_definitions_and_extensions() {
  let cases: &[(&str, &str)] = &[
    ("schema definition alone", "schema { query: Query }"),
    ("object definition alone", "type Query { ok: Int }"),
    ("interface definition alone", "interface Node { id: ID! }"),
    ("union definition alone", "union Search = A | B"),
    ("enum definition alone", "enum Color { RED }"),
    (
      "input object definition alone",
      "input Filter { q: String }",
    ),
    ("scalar definition alone", "scalar DateTime"),
    ("directive definition alone", "directive @tag on FIELD"),
    ("schema extension alone", "extend schema @tag"),
    ("object extension alone", "extend type Query { extra: Int }"),
    (
      "interface extension alone",
      "extend interface Node { name: String }",
    ),
    ("union extension alone", "extend union Search = C"),
    ("enum extension alone", "extend enum Color { BLUE }"),
    (
      "input extension alone",
      "extend input Filter { limit: Int }",
    ),
    ("scalar extension alone", "extend scalar DateTime @tag"),
    (
      "mixed operation then object definition",
      "query Q { ok } type Extra { x: Int }",
    ),
    (
      "mixed operation then object extension",
      "query Q { ok } extend type Query { x: Int }",
    ),
    (
      "mixed operation then schema definition",
      "query Q { ok } schema { query: Query }",
    ),
    (
      "mixed operation then directive definition",
      "query Q { ok } directive @d on FIELD",
    ),
  ];

  for &(label, source) in cases {
    assert!(
      syntactic::parse::<str, _>(executable_document, source).is_err(),
      "executable_document accepted {label}: `{source}`"
    );
    assert!(
      syntactic::parse::<[u8], _>(executable_document, source.as_bytes()).is_err(),
      "byte executable_document accepted {label}: `{source}`"
    );
  }
}

/// §3.3.2 note (and the nine `[lookahead != `{`]` productions across §3.3.2–§3.10.2): a
/// brace-less schema, object, interface, enum, or input-object definition/extension must not be
/// followed immediately by a bare `{` (such as a shorthand query operation).
#[test]
fn braceless_definition_or_extension_before_shorthand_brace_is_refused() {
  let refused_cases: &[(&str, &str)] = &[
    (
      "extend schema @dir followed by shorthand query",
      "extend schema @d { ok }",
    ),
    ("bare object followed by shorthand query", "type Foo { ok }"),
    (
      "extend object @dir followed by shorthand query",
      "extend type Foo @d { ok }",
    ),
    (
      "extend object implements followed by shorthand query",
      "extend type Foo implements I { ok }",
    ),
    (
      "bare interface followed by shorthand query",
      "interface I { ok }",
    ),
    (
      "extend interface @dir followed by shorthand query",
      "extend interface I @d { ok }",
    ),
    (
      "extend interface implements followed by shorthand query",
      "extend interface I implements J { ok }",
    ),
    (
      "bare enum followed by shorthand query with subselection",
      "enum E { ok { sub } }",
    ),
    (
      "extend enum @dir followed by shorthand query with subselection",
      "extend enum E @d { ok { sub } }",
    ),
    (
      "bare input object followed by shorthand query",
      "input In { ok }",
    ),
    (
      "extend input @dir followed by shorthand query",
      "extend input In @d { ok }",
    ),
  ];

  for &(label, source) in refused_cases {
    assert!(
      syntactic::parse::<str, _>(document, source).is_err(),
      "document accepted {label} as valid: `{source}`"
    );
  }

  // Scalar and union definitions/extensions never take a brace body and carry no `[lookahead != `{`]`
  // restriction, so a following `{ ok }` parses as a second definition in a mixed Document.
  for valid_mixed in [
    "scalar S { ok }",
    "extend scalar S @d { ok }",
    "union U = A { ok }",
    "extend union U = B { ok }",
  ] {
    let doc = syntactic::parse::<str, _>(document, valid_mixed)
      .unwrap_or_else(|errs| panic!("mixed document `{valid_mixed}` should parse: {errs:?}"));
    assert_eq!(doc.definitions().len(), 2, "`{valid_mixed}`");
  }
}

/// §3.12: a Non-Null type must not wrap another Non-Null type.
#[test]
fn non_null_must_not_wrap_non_null() {
  for bad_type in ["Int!!", "[Int]!!", "[Int!!]", "[Int!!]!", "[[Int!!]]"] {
    let sdl = format!("type Query {{ f: {bad_type} }}");
    assert!(
      syntactic::parse::<str, _>(type_system_document, &sdl).is_err(),
      "type_system_document accepted nested Non-Null `{bad_type}`"
    );

    let exec = format!("query Q($v: {bad_type}) {{ f }}");
    assert!(
      syntactic::parse::<str, _>(executable_document, &exec).is_err(),
      "executable_document accepted nested Non-Null `{bad_type}`"
    );
  }
}
