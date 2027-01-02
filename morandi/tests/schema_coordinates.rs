//! Integration tests for GraphQL September 2025 §2.14 schema coordinates: parsing, display
//! round-tripping, compiled-schema lookup, and zero-allocation guarantees.

#![cfg(all(
  any(feature = "std", feature = "alloc"),
  feature = "parser",
  feature = "graphql",
  feature = "validator"
))]
#![allow(missing_docs)]

#[path = "support/counting.rs"]
mod counting;

use std::{fmt::Write as _, string::String, vec::Vec};

use counting::allocations;
use morandi::{
  diagnostic::{Diagnose, Severity},
  lexer::{SyntaxErrorKind, tokora::SimpleSpan},
  parser::graphql::{SchemaCoordinate, parse_schema_coordinate},
  validator::{CoordinateError, Schema, SchemaElement, schema::TypeKind},
};

const SPEC_EXAMPLE_SDL: &str = r#"
  type Query {
    searchBusiness(criteria: SearchCriteria!): [Business]
    lookup(id: ID!): Node
    anyResult: AnyResult
  }

  interface Node {
    id: ID!
    tag(prefix: String = "v1"): String
  }

  input SearchCriteria {
    name: String
    filter: SearchFilter
  }

  enum SearchFilter {
    OPEN_NOW
    DELIVERS_TAKEOUT
    VEGETARIAN_MENU
  }

  type Business implements Node {
    id: ID!
    tag(prefix: String = "v1"): String
    name: String
    email: String @private(scope: "loggedIn")
  }

  union AnyResult = Business

  scalar Timestamp

  directive @private(scope: String!) on FIELD_DEFINITION
"#;

fn build_schema(sdl: &str) -> Schema {
  let doc = morandi::parser::graphql::syntactic::parse(
    morandi::parser::graphql::syntactic::type_system_document,
    sdl,
  )
  .expect("SDL parses");
  Schema::build(&doc).expect("SDL builds")
}

/// Discrimination check for the counting global allocator.
#[test]
fn the_gate_counts() {
  let _ = allocations(|| {});
  let counted = allocations(|| {
    let buffer: Vec<u8> = Vec::with_capacity(4096);
    std::hint::black_box(&buffer);
  });
  assert!(counted >= 1, "counting allocator observed zero allocations");
}

/// §2.14: A SchemaCoordinate source text must consist solely of valid SourceCharacter code
/// points (well-formed UTF-8) and valid SchemaCoordinate tokens.
#[test]
fn source_character_enforcement() {
  // Ill-formed UTF-8 sequences at every position fail with InvalidUtf8 and exact spans.
  for (bytes, span) in [
    (&b"\x80"[..], SimpleSpan::new(0, 1)),
    (&b"Business\xff"[..], SimpleSpan::new(8, 9)),
    (&b"Business.\xc0\xaf"[..], SimpleSpan::new(9, 10)),
    (&b"@private(scope:\xf0\x9f)"[..], SimpleSpan::new(15, 17)),
    (&b"Business # \xff"[..], SimpleSpan::new(11, 12)),
  ] {
    let err = parse_schema_coordinate(bytes).expect_err("non-UTF-8 bytes must be refused");
    assert_eq!(err.kind(), SyntaxErrorKind::InvalidUtf8);
    assert_eq!(err.code(), SyntaxErrorKind::InvalidUtf8.code());
    assert_eq!(err.span(), span);
    assert_eq!(err.primary().span(), Some(span));
  }

  // Non-coordinate characters (control chars, non-ASCII scalars, stray punctuators) are refused.
  for (input, span) in [
    ("Business\0", SimpleSpan::new(8, 9)),
    ("Business\x1b", SimpleSpan::new(8, 9)),
    ("Business\u{00a0}name", SimpleSpan::new(8, 10)),
    ("Café", SimpleSpan::new(3, 5)),
  ] {
    let err = parse_schema_coordinate(input).expect_err("invalid char must be refused");
    assert_eq!(err.kind(), SyntaxErrorKind::UnknownCharacter);
    assert_eq!(err.span(), span);
  }
}

/// §2.14: A SchemaCoordinate must not contain whitespace or other ignored lexical tokens, nor
/// trailing content.
#[test]
fn rejects_whitespace_ignored_tokens_and_trailing_input() {
  for (input, span) in [
    (" Business", SimpleSpan::new(0, 1)),
    ("Business ", SimpleSpan::new(8, 9)),
    ("Business\t", SimpleSpan::new(8, 9)),
    ("Business\n", SimpleSpan::new(8, 9)),
    ("Business\r\n", SimpleSpan::new(8, 10)),
    ("Business .name", SimpleSpan::new(8, 9)),
    ("Business. name", SimpleSpan::new(9, 10)),
    ("Query.searchBusiness (criteria:)", SimpleSpan::new(20, 21)),
    ("Query.searchBusiness( criteria:)", SimpleSpan::new(21, 22)),
    ("Query.searchBusiness(criteria :)", SimpleSpan::new(29, 30)),
    ("Query.searchBusiness(criteria: )", SimpleSpan::new(30, 31)),
    ("@ private", SimpleSpan::new(1, 2)),
    ("@private (scope:)", SimpleSpan::new(8, 9)),
    ("Business,name", SimpleSpan::new(8, 9)),
    ("Business#comment", SimpleSpan::new(8, 16)),
    ("\u{feff}Business", SimpleSpan::new(0, 3)),
    ("Business.name.extra", SimpleSpan::new(13, 14)),
    (
      "Query.searchBusiness(criteria:)extra",
      SimpleSpan::new(31, 36),
    ),
    ("@private(scope:)extra", SimpleSpan::new(16, 21)),
  ] {
    let err = parse_schema_coordinate(input)
      .expect_err(&std::format!("{input:?} must be refused under §2.14"));
    assert_eq!(err.kind(), SyntaxErrorKind::UnexpectedToken, "{input:?}");
    assert_eq!(err.span(), span, "{input:?}");
    assert_eq!(err.severity(), Severity::Error);
  }
}

/// §2.14: Resolving every schema coordinate form against a compiled GraphQL Schema.
#[test]
fn resolves_spec_examples_and_built_ins() {
  let schema = build_schema(SPEC_EXAMPLE_SDL);

  type ElementCheck = fn(&SchemaElement<'_>) -> bool;
  let cases: &[(&str, ElementCheck)] = &[
    ("Business", |e| e.is_type()),
    ("String", |e| e.is_type()),
    ("Float", |e| e.is_type()),
    ("Business.name", |e| e.is_field()),
    ("Node.tag", |e| e.is_field()),
    ("SearchCriteria.filter", |e| e.is_input_field()),
    ("SearchFilter.OPEN_NOW", |e| e.is_enum_value()),
    ("Query.searchBusiness(criteria:)", |e| e.is_field_argument()),
    ("Node.tag(prefix:)", |e| e.is_field_argument()),
    ("@private", |e| e.is_directive()),
    ("@deprecated", |e| e.is_directive()),
    ("@private(scope:)", |e| e.is_directive_argument()),
    ("@deprecated(reason:)", |e| e.is_directive_argument()),
  ];

  for &(text, check) in cases {
    let coord = parse_schema_coordinate(text).expect("valid coordinate");
    assert_eq!(coord.to_string(), text);
    let elem = schema
      .resolve_coordinate(&coord)
      .unwrap_or_else(|e| panic!("{text:?} failed to resolve: {e}"));
    assert!(check(&elem), "{text:?} resolved to unexpected {elem:?}");
  }

  // Missing leaves report the missing leaf without being container errors.
  for text in [
    "Unknown",
    "Business.missing",
    "SearchCriteria.missing",
    "SearchFilter.MISSING",
    "Query.searchBusiness(missing:)",
    "@missing",
    "@private(missing:)",
  ] {
    let coord = parse_schema_coordinate(text).expect("valid coordinate");
    let err = schema
      .resolve_coordinate(&coord)
      .expect_err(&std::format!("{text:?} should not resolve"));
    assert!(err.is_missing_leaf(), "{text:?}: {err:?}");
    assert!(!err.is_missing_container(), "{text:?}: {err:?}");
  }
}

/// §2.14: MemberCoordinate requires the named type to exist and be Enum, InputObject, Object,
/// or Interface.
#[test]
fn member_coordinate_container_checks() {
  let schema = build_schema(SPEC_EXAMPLE_SDL);

  let err = schema
    .resolve_coordinate(&parse_schema_coordinate("Unknown.member").unwrap())
    .unwrap_err();
  assert!(matches!(
    err,
    CoordinateError::UnknownType {
      is_container: true,
      ..
    }
  ));
  assert!(err.is_missing_container());
  assert_eq!(err.span(), SimpleSpan::new(0, 7));

  for (text, expected_kind) in [
    ("String.member", TypeKind::Scalar),
    ("Timestamp.member", TypeKind::Scalar),
    ("AnyResult.Business", TypeKind::Union),
    ("AnyResult.__typename", TypeKind::Union),
  ] {
    let err = schema
      .resolve_coordinate(&parse_schema_coordinate(text).unwrap())
      .unwrap_err();
    assert!(
      matches!(err, CoordinateError::TypeHasNoMembers { kind, .. } if kind == expected_kind),
      "{text}: {err:?}"
    );
    assert!(err.is_missing_container());
  }
}

/// §2.14: ArgumentCoordinate requires the named type to exist and be Object or Interface.
#[test]
fn argument_coordinate_type_container_checks() {
  let schema = build_schema(SPEC_EXAMPLE_SDL);

  let err = schema
    .resolve_coordinate(&parse_schema_coordinate("Unknown.field(arg:)").unwrap())
    .unwrap_err();
  assert!(matches!(
    err,
    CoordinateError::UnknownType {
      is_container: true,
      ..
    }
  ));
  assert!(err.is_missing_container());

  for (text, expected_kind) in [
    ("String.x(a:)", TypeKind::Scalar),
    ("Timestamp.x(a:)", TypeKind::Scalar),
    ("AnyResult.__typename(a:)", TypeKind::Union),
    ("SearchFilter.OPEN_NOW(a:)", TypeKind::Enum),
    ("SearchCriteria.name(a:)", TypeKind::InputObject),
  ] {
    let err = schema
      .resolve_coordinate(&parse_schema_coordinate(text).unwrap())
      .unwrap_err();
    assert!(
      matches!(err, CoordinateError::TypeHasNoFields { kind, .. } if kind == expected_kind),
      "{text}: {err:?}"
    );
    assert!(err.is_missing_container());
  }
}

/// §2.14: ArgumentCoordinate requires the named field to exist on that Object or Interface.
#[test]
fn argument_coordinate_field_container_checks() {
  let schema = build_schema(SPEC_EXAMPLE_SDL);

  for (text, span) in [
    ("Business.unknown(arg:)", SimpleSpan::new(9, 16)),
    ("Node.unknown(arg:)", SimpleSpan::new(5, 12)),
  ] {
    let err = schema
      .resolve_coordinate(&parse_schema_coordinate(text).unwrap())
      .unwrap_err();
    assert!(
      matches!(
        err,
        CoordinateError::UnknownField {
          is_container: true,
          ..
        }
      ),
      "{text}: {err:?}"
    );
    assert!(err.is_missing_container());
    assert_eq!(err.span(), span);
  }
}

/// §2.14: DirectiveArgumentCoordinate requires the named directive to exist in the schema.
#[test]
fn directive_argument_coordinate_container_checks() {
  let schema = build_schema(SPEC_EXAMPLE_SDL);

  let err = schema
    .resolve_coordinate(&parse_schema_coordinate("@unknown(arg:)").unwrap())
    .unwrap_err();
  assert!(matches!(
    err,
    CoordinateError::UnknownDirective {
      is_container: true,
      ..
    }
  ));
  assert!(err.is_missing_container());
  assert_eq!(err.span(), SimpleSpan::new(1, 8));
}

struct StackBuf<const N: usize> {
  buf: [u8; N],
  len: usize,
}

impl<const N: usize> StackBuf<N> {
  const fn new() -> Self {
    Self {
      buf: [0; N],
      len: 0,
    }
  }

  fn clear(&mut self) {
    self.len = 0;
  }

  fn as_str(&self) -> &str {
    core::str::from_utf8(&self.buf[..self.len]).expect("UTF-8")
  }
}

impl<const N: usize> core::fmt::Write for StackBuf<N> {
  fn write_str(&mut self, s: &str) -> core::fmt::Result {
    let end = self.len + s.len();
    if end > N {
      return Err(core::fmt::Error);
    }
    self.buf[self.len..end].copy_from_slice(s.as_bytes());
    self.len = end;
    Ok(())
  }
}

/// Both parsing and resolving schema coordinates (plus formatting and reading `&dyn Diagnose`)
/// perform zero heap allocations.
#[test]
fn parse_display_diagnose_and_resolve_allocate_nothing() {
  let schema = build_schema(SPEC_EXAMPLE_SDL);
  let valid_inputs = [
    "Business",
    "Business.name",
    "Node.tag",
    "SearchCriteria.filter",
    "SearchFilter.OPEN_NOW",
    "Query.searchBusiness(criteria:)",
    "@private",
    "@private(scope:)",
    "@deprecated(reason:)",
  ];
  let invalid_inputs: &[&[u8]] = &[
    b"",
    b"Business ",
    b"Business#comment",
    b"Business.name(arg:",
    b"Business\xff",
    b"0Invalid",
  ];
  let miss_inputs = [
    "Unknown",
    "Unknown.field",
    "String.field",
    "AnyResult.__typename",
    "SearchCriteria.name(arg:)",
    "Business.unknown",
    "Business.unknown(arg:)",
    "SearchCriteria.unknown",
    "SearchFilter.UNKNOWN",
    "Query.searchBusiness(missing:)",
    "@unknown",
    "@unknown(arg:)",
    "@private(missing:)",
  ];

  // Warm the thread-local counter outside the measurement window.
  let _ = allocations(|| {});
  let mut buf = StackBuf::<256>::new();

  let counted = allocations(|| {
    for input in valid_inputs {
      let coord = parse_schema_coordinate(input).expect("valid");
      buf.clear();
      write!(buf, "{coord}").expect("fits");
      assert_eq!(buf.as_str(), input);
      let elem = schema.resolve_coordinate(&coord).expect("resolves");
      std::hint::black_box(elem);
    }

    for bytes in invalid_inputs {
      let err = parse_schema_coordinate(*bytes).expect_err("invalid");
      let diag: &dyn Diagnose = &err;
      std::hint::black_box(diag.code());
      std::hint::black_box(diag.severity());
      std::hint::black_box(diag.primary());
      std::hint::black_box(diag.primary_label());
      std::hint::black_box(diag.help());
      buf.clear();
      write!(buf, "{diag}").expect("fits");
      std::hint::black_box(buf.as_str());
    }

    for input in miss_inputs {
      let coord = parse_schema_coordinate(input).expect("syntactically valid");
      let err = schema.resolve_coordinate(&coord).expect_err("miss");
      buf.clear();
      write!(buf, "{err}").expect("fits");
      std::hint::black_box(buf.as_str());
    }
  });

  assert_eq!(
    counted, 0,
    "schema coordinate parse/display/diagnose/resolve allocated {counted} times"
  );
}

/// Resolution over a wide schema (many types, fields, input fields, enum values, directives)
/// works accurately through Schema's indexed tables.
#[test]
fn resolves_accurately_in_wide_schema() {
  let mut sdl = String::from("type Query {\n");
  for i in 0..200 {
    let _ = writeln!(sdl, "  f{i}(a{i}: Int, b{i}: String): T{i}");
  }
  sdl.push_str("}\n");
  for i in 0..200 {
    let _ = writeln!(sdl, "type T{i} {{ id: ID! v{i}: Int }}");
  }
  sdl.push_str("enum BigEnum {\n");
  for i in 0..200 {
    let _ = writeln!(sdl, "  V{i}");
  }
  sdl.push_str("}\ninput BigInput {\n");
  for i in 0..200 {
    let _ = writeln!(sdl, "  k{i}: Int");
  }
  sdl.push_str("}\n");
  for i in 0..50 {
    let _ = writeln!(sdl, "directive @d{i}(p{i}: String) on FIELD_DEFINITION");
  }

  let schema = build_schema(&sdl);

  for i in [0, 1, 73, 199] {
    let c1 = std::format!("T{i}");
    let c2 = std::format!("T{i}.v{i}");
    let c3 = std::format!("Query.f{i}(b{i}:)");
    let c4 = std::format!("BigEnum.V{i}");
    let c5 = std::format!("BigInput.k{i}");
    assert!(
      schema
        .resolve_coordinate(&SchemaCoordinate::parse(&c1).unwrap())
        .unwrap()
        .is_type()
    );
    assert!(
      schema
        .resolve_coordinate(&SchemaCoordinate::parse(&c2).unwrap())
        .unwrap()
        .is_field()
    );
    assert!(
      schema
        .resolve_coordinate(&SchemaCoordinate::parse(&c3).unwrap())
        .unwrap()
        .is_field_argument()
    );
    assert!(
      schema
        .resolve_coordinate(&SchemaCoordinate::parse(&c4).unwrap())
        .unwrap()
        .is_enum_value()
    );
    assert!(
      schema
        .resolve_coordinate(&SchemaCoordinate::parse(&c5).unwrap())
        .unwrap()
        .is_input_field()
    );
  }

  for i in [0, 24, 49] {
    let c = std::format!("@d{i}(p{i}:)");
    assert!(
      schema
        .resolve_coordinate(&SchemaCoordinate::parse(&c).unwrap())
        .unwrap()
        .is_directive_argument()
    );
  }

  assert!(
    schema
      .resolve_coordinate(&parse_schema_coordinate("BigEnum.V200").unwrap())
      .unwrap_err()
      .is_unknown_enum_value()
  );
  assert!(
    schema
      .resolve_coordinate(&parse_schema_coordinate("BigInput.k200").unwrap())
      .unwrap_err()
      .is_unknown_input_field()
  );
  assert!(
    schema
      .resolve_coordinate(&parse_schema_coordinate("@d50(p50:)").unwrap())
      .unwrap_err()
      .is_unknown_directive()
  );
}

/// `parse_schema_coordinate` accepts every source representation implementing `AsRef<[u8]>`.
#[test]
fn accepts_all_source_backings() {
  const RAW: &str = "Query.searchBusiness(criteria:)";
  let expected = parse_schema_coordinate(RAW).unwrap();

  let owned = String::from(RAW);
  assert_eq!(parse_schema_coordinate(&owned).unwrap(), expected);

  let vec_bytes = RAW.as_bytes().to_vec();
  assert_eq!(parse_schema_coordinate(&vec_bytes).unwrap(), expected);

  #[cfg(feature = "bytes_1")]
  {
    let b = bytes_1::Bytes::from_static(RAW.as_bytes());
    assert_eq!(parse_schema_coordinate(&b).unwrap(), expected);
  }

  #[cfg(feature = "bstr_1")]
  {
    let b = bstr_1::BStr::new(RAW.as_bytes());
    assert_eq!(parse_schema_coordinate(b).unwrap(), expected);
  }

  #[cfg(feature = "hipstr_0_8")]
  {
    let h = hipstr_0_8::HipStr::borrowed(RAW);
    assert_eq!(parse_schema_coordinate(&h).unwrap(), expected);
  }

  #[cfg(feature = "packvec_0_3")]
  {
    let p = packvec_0_3::Utf8Vec::<packvec_0_3::typenum::U0>::copy_from_str(RAW);
    assert_eq!(parse_schema_coordinate(&p).unwrap(), expected);
  }
}
