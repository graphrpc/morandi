use std::string::ToString;

use morandi_lexer::SyntaxErrorKind;
use tokora::{
  SimpleSpan,
  diagnostic::{Diagnose, Severity},
  span::{AsSpan, IntoSpan},
};

use super::{SchemaCoordinate, SchemaCoordinateError, parse_schema_coordinate};

fn names_a_position(text: &str) -> bool {
  let bytes = text.as_bytes();
  let range = bytes.windows(2).enumerate().any(|(i, pair)| {
    pair == b".."
      && i > 0
      && bytes[i - 1].is_ascii_digit()
      && bytes.get(i + 2).is_some_and(u8::is_ascii_digit)
  });
  range
    || ["byte", "offset", "position", " at "]
      .iter()
      .any(|word| text.contains(word))
}

fn assert_diagnose_contract(error: SchemaCoordinateError, expected_kind: SyntaxErrorKind) {
  let rendered = error.to_string();
  assert_eq!(error.kind(), expected_kind, "rendered: {rendered:?}");
  assert_eq!(error.code(), expected_kind.code(), "rendered: {rendered:?}");
  assert!(error.code().as_str().starts_with("morandi::syntax::"));
  assert_eq!(error.severity(), Severity::Error);
  assert!(!error.primary().is_entire());
  assert_eq!(error.primary().source(), 0);
  assert_eq!(error.primary().span(), Some(error.span()));
  assert_eq!(error.primary_label(), Some(expected_kind.message()));
  assert_eq!(error.help(), expected_kind.help());
  assert_eq!(error.labels(), 0);
  assert!(error.label(0).is_none());
  assert_eq!(error.path_segments(), 0);
  assert!(error.path_segment(0).is_none());
  assert!(!rendered.is_empty());
  assert!(!rendered.ends_with('.'), "trailing period in {rendered:?}");
  assert!(
    !names_a_position(&rendered),
    "message names a position: {rendered:?}"
  );
  assert_eq!(*error.as_span(), error.span());
  assert_eq!(error.into_span(), error.span());
}

#[test]
fn parses_all_five_forms_and_round_trips_display() {
  let ty = parse_schema_coordinate("Business").expect("type coordinate");
  assert!(ty.is_type());
  assert_eq!(ty.span(), SimpleSpan::new(0, 8));
  assert_eq!(*ty.as_span(), SimpleSpan::new(0, 8));
  assert_eq!(ty.into_span(), SimpleSpan::new(0, 8));
  let inner = ty.as_type().expect("type");
  assert_eq!(inner.name().as_str(), "Business");
  assert_eq!(inner.name().span(), SimpleSpan::new(0, 8));
  assert_eq!(ty.type_name().unwrap().as_str(), "Business");
  assert!(ty.directive_name().is_none());
  assert!(ty.argument_name().is_none());
  assert_eq!(ty.to_string(), "Business");
  assert_eq!(inner.to_string(), "Business");

  let member = parse_schema_coordinate("Business.name").expect("member coordinate");
  assert!(member.is_member());
  assert_eq!(member.span(), SimpleSpan::new(0, 13));
  let inner = member.as_member().expect("member");
  assert_eq!(inner.type_name().as_str(), "Business");
  assert_eq!(inner.type_name().span(), SimpleSpan::new(0, 8));
  assert_eq!(inner.member_name().as_str(), "name");
  assert_eq!(inner.member_name().span(), SimpleSpan::new(9, 13));
  assert_eq!(member.to_string(), "Business.name");
  assert_eq!(inner.to_string(), "Business.name");

  let arg =
    parse_schema_coordinate("Query.searchBusiness(criteria:)").expect("argument coordinate");
  assert!(arg.is_argument());
  assert_eq!(arg.span(), SimpleSpan::new(0, 31));
  let inner = arg.as_argument().expect("argument");
  assert_eq!(inner.type_name().as_str(), "Query");
  assert_eq!(inner.type_name().span(), SimpleSpan::new(0, 5));
  assert_eq!(inner.field_name().as_str(), "searchBusiness");
  assert_eq!(inner.field_name().span(), SimpleSpan::new(6, 20));
  assert_eq!(inner.argument_name().as_str(), "criteria");
  assert_eq!(inner.argument_name().span(), SimpleSpan::new(21, 29));
  assert_eq!(arg.argument_name().unwrap().as_str(), "criteria");
  assert_eq!(arg.to_string(), "Query.searchBusiness(criteria:)");
  assert_eq!(inner.to_string(), "Query.searchBusiness(criteria:)");

  let directive = parse_schema_coordinate("@private").expect("directive coordinate");
  assert!(directive.is_directive());
  assert_eq!(directive.span(), SimpleSpan::new(0, 8));
  let inner = directive.as_directive().expect("directive");
  assert_eq!(inner.name().as_str(), "private");
  assert_eq!(inner.name().span(), SimpleSpan::new(1, 8));
  assert_eq!(directive.directive_name().unwrap().as_str(), "private");
  assert!(directive.type_name().is_none());
  assert_eq!(directive.to_string(), "@private");
  assert_eq!(inner.to_string(), "@private");

  let directive_arg =
    parse_schema_coordinate("@private(scope:)").expect("directive argument coordinate");
  assert!(directive_arg.is_directive_argument());
  assert_eq!(directive_arg.span(), SimpleSpan::new(0, 16));
  let inner = directive_arg
    .as_directive_argument()
    .expect("directive argument");
  assert_eq!(inner.directive_name().as_str(), "private");
  assert_eq!(inner.directive_name().span(), SimpleSpan::new(1, 8));
  assert_eq!(inner.argument_name().as_str(), "scope");
  assert_eq!(inner.argument_name().span(), SimpleSpan::new(9, 14));
  assert_eq!(directive_arg.directive_name().unwrap().as_str(), "private");
  assert_eq!(directive_arg.argument_name().unwrap().as_str(), "scope");
  assert_eq!(directive_arg.to_string(), "@private(scope:)");
  assert_eq!(inner.to_string(), "@private(scope:)");
}

#[test]
fn borrows_directly_from_source_and_accepts_multiple_source_types() {
  let owned = std::string::String::from("__Type.fields(includeDeprecated:)");
  let from_str = SchemaCoordinate::parse(owned.as_str()).expect("from &str");
  let from_string = parse_schema_coordinate(&owned).expect("from &String");
  let from_bytes = parse_schema_coordinate(owned.as_bytes()).expect("from &[u8]");
  let from_try_str = SchemaCoordinate::try_from(owned.as_str()).expect("TryFrom<&str>");
  let from_try_bytes = SchemaCoordinate::try_from(owned.as_bytes()).expect("TryFrom<&[u8]>");

  assert_eq!(from_str, from_string);
  assert_eq!(from_str, from_bytes);
  assert_eq!(from_str, from_try_str);
  assert_eq!(from_str, from_try_bytes);

  let inner = from_str.as_argument().expect("argument");
  assert_eq!(inner.type_name().as_str().as_ptr(), owned.as_ptr());
  assert_eq!(inner.field_name().as_str().as_ptr(), owned[7..].as_ptr());
  assert_eq!(
    inner.argument_name().as_str().as_ptr(),
    owned[14..].as_ptr()
  );

  // Underscores and non-leading digits are valid Name tokens.
  for valid in [
    "_",
    "_0",
    "__Schema",
    "A_1.b_2",
    "A_1.b_2(c_3:)",
    "@d_4",
    "@d_4(e_5:)",
  ] {
    let parsed = parse_schema_coordinate(valid).unwrap_or_else(|e| panic!("{valid:?}: {e}"));
    assert_eq!(parsed.to_string(), valid);
  }
}

#[test]
fn rejects_non_source_character_bytes_and_unknown_characters() {
  // Invalid UTF-8 sequences violate §2.14 SourceCharacter with exact byte spans.
  let bad_utf8: &[(&[u8], SimpleSpan)] = &[
    (b"\xff", SimpleSpan::new(0, 1)),
    (b"Type\xff", SimpleSpan::new(4, 5)),
    (b"Type.\xc3\x28", SimpleSpan::new(5, 6)),
    (b"Type.\xe0\xa4", SimpleSpan::new(5, 7)),
    (b"\xed\xa0\x80", SimpleSpan::new(0, 1)),
    (b"Type # \xff", SimpleSpan::new(7, 8)),
  ];
  for &(bytes, expected_span) in bad_utf8 {
    let error = parse_schema_coordinate(bytes).expect_err("invalid UTF-8 must fail");
    assert_eq!(error.span(), expected_span, "bytes: {bytes:?}");
    assert_diagnose_contract(error, SyntaxErrorKind::InvalidUtf8);
  }

  // Characters outside the schema coordinate lexical grammar fail as UnknownCharacter.
  let unknown_chars: &[(&str, SimpleSpan)] = &[
    ("0Type", SimpleSpan::new(0, 1)),
    ("Type.0field", SimpleSpan::new(5, 6)),
    ("Type.field(0arg:)", SimpleSpan::new(11, 12)),
    ("@0dir", SimpleSpan::new(1, 2)),
    ("Type?", SimpleSpan::new(4, 5)),
    ("Type$a", SimpleSpan::new(4, 5)),
    ("Type\0", SimpleSpan::new(4, 5)),
    ("Type\x07", SimpleSpan::new(4, 5)),
    ("Type\x7f", SimpleSpan::new(4, 5)),
    ("Typé", SimpleSpan::new(3, 5)),
    ("Type\u{00a0}", SimpleSpan::new(4, 6)),
    ("Type😀", SimpleSpan::new(4, 8)),
  ];
  for &(input, expected_span) in unknown_chars {
    let error = parse_schema_coordinate(input).expect_err("unknown char must fail");
    assert_eq!(error.span(), expected_span, "input: {input:?}");
    assert_diagnose_contract(error, SyntaxErrorKind::UnknownCharacter);
  }
}

#[test]
fn rejects_whitespace_and_all_ignored_tokens_everywhere() {
  let ignored: &[(&str, SimpleSpan, &str)] = &[
    (" Type", SimpleSpan::new(0, 1), "whitespace"),
    ("Type ", SimpleSpan::new(4, 5), "whitespace"),
    ("\tType", SimpleSpan::new(0, 1), "whitespace"),
    ("Type .member", SimpleSpan::new(4, 5), "whitespace"),
    ("Type. member", SimpleSpan::new(5, 6), "whitespace"),
    ("Type.field (arg:)", SimpleSpan::new(10, 11), "whitespace"),
    ("Type.field( arg:)", SimpleSpan::new(11, 12), "whitespace"),
    ("Type.field(arg :)", SimpleSpan::new(14, 15), "whitespace"),
    ("Type.field(arg: )", SimpleSpan::new(15, 16), "whitespace"),
    ("Type.field(arg:) ", SimpleSpan::new(16, 17), "whitespace"),
    ("@ dir", SimpleSpan::new(1, 2), "whitespace"),
    ("@dir (arg:)", SimpleSpan::new(4, 5), "whitespace"),
    ("@dir( arg:)", SimpleSpan::new(5, 6), "whitespace"),
    ("@dir(arg :)", SimpleSpan::new(8, 9), "whitespace"),
    ("@dir(arg: )", SimpleSpan::new(9, 10), "whitespace"),
    ("Type\n", SimpleSpan::new(4, 5), "line terminator"),
    ("Type\r", SimpleSpan::new(4, 5), "line terminator"),
    ("Type\r\n", SimpleSpan::new(4, 6), "line terminator"),
    ("Type.\nfield", SimpleSpan::new(5, 6), "line terminator"),
    (",Type", SimpleSpan::new(0, 1), "comma"),
    ("Type,", SimpleSpan::new(4, 5), "comma"),
    ("Type.field(a:,b:)", SimpleSpan::new(13, 14), "comma"),
    ("#comment", SimpleSpan::new(0, 8), "comment"),
    ("Type#comment", SimpleSpan::new(4, 12), "comment"),
    ("Type.#comment\nfield", SimpleSpan::new(5, 13), "comment"),
    ("Type.field(arg:)#tail", SimpleSpan::new(16, 21), "comment"),
    ("\u{feff}Type", SimpleSpan::new(0, 3), "Unicode BOM"),
    ("Type\u{feff}", SimpleSpan::new(4, 7), "Unicode BOM"),
    ("Type.\u{feff}field", SimpleSpan::new(5, 8), "Unicode BOM"),
  ];

  for &(input, expected_span, expected_substr) in ignored {
    let error = parse_schema_coordinate(input)
      .expect_err(&std::format!("ignored token in {input:?} must fail"));
    assert_eq!(error.span(), expected_span, "input: {input:?}");
    assert_diagnose_contract(error, SyntaxErrorKind::UnexpectedToken);
    assert!(
      error.to_string().contains(expected_substr),
      "input {input:?}: expected {expected_substr:?} in {:?}",
      error.to_string()
    );
  }
}

#[test]
fn rejects_incomplete_and_malformed_coordinates() {
  let cases: &[(&str, SyntaxErrorKind, SimpleSpan)] = &[
    (
      "",
      SyntaxErrorKind::UnexpectedEndOfInput,
      SimpleSpan::new(0, 0),
    ),
    (".", SyntaxErrorKind::UnexpectedToken, SimpleSpan::new(0, 1)),
    (
      ".field",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(0, 1),
    ),
    (
      "(arg:)",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(0, 1),
    ),
    (
      ":arg",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(0, 1),
    ),
    (")", SyntaxErrorKind::UnexpectedToken, SimpleSpan::new(0, 1)),
    (
      "Type.",
      SyntaxErrorKind::UnexpectedEndOfInput,
      SimpleSpan::new(5, 5),
    ),
    (
      "Type..",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(5, 6),
    ),
    (
      "Type.@",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(5, 6),
    ),
    (
      "Type(arg:)",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(4, 5),
    ),
    (
      "Type:field",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(4, 5),
    ),
    (
      "Type@dir",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(4, 5),
    ),
    (
      "Type.member.extra",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(11, 12),
    ),
    (
      "Type.member:extra",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(11, 12),
    ),
    (
      "Type.field(",
      SyntaxErrorKind::UnexpectedEndOfInput,
      SimpleSpan::new(11, 11),
    ),
    (
      "Type.field()",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(11, 12),
    ),
    (
      "Type.field(arg",
      SyntaxErrorKind::UnexpectedEndOfInput,
      SimpleSpan::new(14, 14),
    ),
    (
      "Type.field(arg)",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(14, 15),
    ),
    (
      "Type.field(arg:",
      SyntaxErrorKind::UnclosedDelimiter,
      SimpleSpan::new(10, 11),
    ),
    (
      "Type.field(arg:String)",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(15, 21),
    ),
    (
      "Type.field(arg:)extra",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(16, 21),
    ),
    (
      "Type.field(arg:)(b:)",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(16, 17),
    ),
    (
      "@",
      SyntaxErrorKind::UnexpectedEndOfInput,
      SimpleSpan::new(1, 1),
    ),
    (
      "@@dir",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(1, 2),
    ),
    (
      "@dir.field",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(4, 5),
    ),
    (
      "@dir(",
      SyntaxErrorKind::UnexpectedEndOfInput,
      SimpleSpan::new(5, 5),
    ),
    (
      "@dir()",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(5, 6),
    ),
    (
      "@dir(arg",
      SyntaxErrorKind::UnexpectedEndOfInput,
      SimpleSpan::new(8, 8),
    ),
    (
      "@dir(arg)",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(8, 9),
    ),
    (
      "@dir(arg:",
      SyntaxErrorKind::UnclosedDelimiter,
      SimpleSpan::new(4, 5),
    ),
    (
      "@dir(arg:Int)",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(9, 12),
    ),
    (
      "@dir(arg:)extra",
      SyntaxErrorKind::UnexpectedToken,
      SimpleSpan::new(10, 15),
    ),
  ];

  for &(input, expected_kind, expected_span) in cases {
    let error =
      parse_schema_coordinate(input).expect_err(&std::format!("malformed {input:?} must fail"));
    assert_eq!(error.span(), expected_span, "input: {input:?}");
    assert_diagnose_contract(error, expected_kind);
  }
}
