//! Unit tests for `morandi-wasm` UTF-16 span mapping, grammar-aware token colors, and
//! plain-word diagnostics across document and schema panes.

use morandi_wasm::{
  DocumentMode, FLAG_IN_ERROR, FLAG_TRIVIA, Severity, TOKEN_STRIDE, TokenKind, analyze,
  analyze_document, analyze_mixed, analyze_schema, tokenize,
};

/// Decodes a packed token slice into `(text_slice, kind, flags)` using true UTF-16 indexing,
/// asserting 100% contiguous, non-overlapping UTF-16 coverage from `0` to `utf16.len()`.
fn decode_tokens(source: &str, packed: &[u32]) -> Vec<(String, TokenKind, u32)> {
  assert_eq!(
    packed.len() % TOKEN_STRIDE,
    0,
    "packed token buffer length must be a multiple of TOKEN_STRIDE"
  );
  let utf16: Vec<u16> = source.encode_utf16().collect();
  let mut cursor = 0usize;
  let mut out = Vec::with_capacity(packed.len() / TOKEN_STRIDE);

  for chunk in packed.as_chunks::<TOKEN_STRIDE>().0 {
    let start = chunk[0] as usize;
    let end = chunk[1] as usize;
    let raw = chunk[2];
    assert_eq!(
      start, cursor,
      "gap or overlap between tokens: expected {cursor}, got {start}"
    );
    assert!(end > start, "empty token span at {start}..{end}");
    assert!(
      end <= utf16.len(),
      "token span {start}..{end} exceeds UTF-16 length {}",
      utf16.len()
    );
    let kind = TokenKind::from_packed(raw).expect("valid TokenKind discriminant");
    let flags = raw & !0xff;
    let slice = String::from_utf16(&utf16[start..end]).expect("valid UTF-16 token slice");
    out.push((slice, kind, flags));
    cursor = end;
  }

  assert_eq!(
    cursor,
    utf16.len(),
    "tokens did not cover full source UTF-16 length"
  );
  let rebuilt: String = out.iter().map(|(text, _, _)| text.as_str()).collect();
  assert_eq!(rebuilt, source, "reconstructed source drifted");
  out
}

#[test]
fn token_kind_table_round_trips() {
  for (idx, &kind) in TokenKind::ALL.iter().enumerate() {
    let raw = u8::try_from(idx).expect("fewer than 256 kinds");
    assert_eq!(kind as u8, raw);
    assert_eq!(TokenKind::from_u8(raw), Some(kind));
    assert!(!kind.as_str().is_empty());

    let packed = kind.pack(FLAG_TRIVIA | FLAG_IN_ERROR);
    assert_eq!(TokenKind::from_packed(packed), Some(kind));
    assert_eq!(packed & FLAG_TRIVIA, FLAG_TRIVIA);
    assert_eq!(packed & FLAG_IN_ERROR, FLAG_IN_ERROR);
  }
  assert_eq!(TokenKind::from_u8(TokenKind::ALL.len() as u8), None);
}

#[test]
fn empty_source_produces_no_tokens_and_reports_error() {
  assert!(tokenize("").is_empty());

  for mode in [
    DocumentMode::Executable,
    DocumentMode::Schema,
    DocumentMode::Mixed,
  ] {
    let analysis = analyze("", mode);
    assert!(analysis.tokens().is_empty());
    assert!(analysis.has_errors());
    assert_eq!(analysis.diagnostics().len(), 1);
    let diag = &analysis.diagnostics()[0];
    assert_eq!(diag.start_utf16(), 0);
    assert_eq!(diag.end_utf16(), 0);
    assert_eq!(diag.start_line(), 1);
    assert_eq!(diag.start_col(), 1);
    assert_eq!(diag.severity(), Severity::Error);
  }
}

#[test]
fn utf16_spans_and_positions_handle_cjk_emoji_and_crlf() {
  // Line 1: `# 日本語 🚀\r\n`
  //   `#` (1), ` ` (1), `日` (1), `本` (1), `語` (1), ` ` (1), `🚀` (2 UTF-16 units!), `\r` (1), `\n` (1)
  //   Total line 1 = 10 UTF-16 code units.
  // Line 2: `query Q { field(msg: "a🚀中") }`
  let source = "# 日本語 🚀\r\nquery Q { field(msg: \"a🚀中\") }";

  let lex_decoded = decode_tokens(source, &tokenize(source));
  assert_eq!(lex_decoded[0].0, "# 日本語 🚀");
  assert_eq!(lex_decoded[0].1, TokenKind::Comment);
  assert_eq!(lex_decoded[0].2 & FLAG_TRIVIA, FLAG_TRIVIA);

  let analysis = analyze_document(source);
  assert!(!analysis.has_errors());
  let cst_decoded = decode_tokens(source, analysis.tokens());
  assert!(
    cst_decoded
      .iter()
      .any(|(t, k, _)| t == "query" && *k == TokenKind::Keyword)
  );
  assert!(
    cst_decoded
      .iter()
      .any(|(t, k, _)| t == "field" && *k == TokenKind::FieldName)
  );
  assert!(
    cst_decoded
      .iter()
      .any(|(t, k, _)| t == "msg" && *k == TokenKind::ArgumentName)
  );
  assert!(
    cst_decoded
      .iter()
      .any(|(t, k, _)| t == "\"a🚀中\"" && *k == TokenKind::String)
  );

  // Place a syntax error right after an emoji surrogate pair on line 2 (after CRLF on line 1).
  let broken = "query A { ok }\r\n# 🚀\r\nquery B { x(a: \"🚀\" ?) }";
  let broken_analysis = analyze_document(broken);
  assert!(broken_analysis.has_errors());
  let _ = decode_tokens(broken, broken_analysis.tokens());
  let err = &broken_analysis.diagnostics()[0];
  let qmark_byte = broken.find('?').expect("question mark present");
  let expected_u16 = u32::try_from(broken[..qmark_byte].encode_utf16().count()).unwrap();
  assert_eq!(err.start_utf16(), expected_u16);
  assert_eq!(err.end_utf16(), expected_u16 + 1);
  assert_eq!(err.start_line(), 3);
  // Line 3: `query B { x(a: "🚀" ?)` -> 16 ASCII chars + 2 UTF-16 units for 🚀 + 2 (`" `) = 20 -> col 21
  assert_eq!(err.start_col(), 21);
  assert_eq!(err.severity(), Severity::Error);
  assert!(err.code().starts_with("morandi::syntax::"));
}

#[test]
fn contextual_keywords_in_document_are_colored_by_grammar_role() {
  let source = r#"
    query Fetch($type: String = "x", $on: Boolean = true, $empty: Int = null) @cache {
      aliasName: type(query: 1, input: ACTIVE)
      query
      on
      set
      map
      const
      ...UserFields
      ... on User { id }
    }
    fragment UserFields on User { id }
  "#;

  let analysis = analyze_document(source);
  assert!(
    !analysis.has_errors(),
    "unexpected diagnostics: {:?}",
    analysis.diagnostics()
  );

  let decoded = decode_tokens(source, analysis.tokens());
  let non_ws: Vec<(&str, TokenKind)> = decoded
    .iter()
    .filter(|(_, k, _)| *k != TokenKind::Whitespace)
    .map(|(t, k, _)| (t.as_str(), *k))
    .collect();

  // Leading `query` is a Keyword; `Fetch` is an operation Identifier.
  assert_eq!(non_ws[0], ("query", TokenKind::Keyword));
  assert_eq!(non_ws[1], ("Fetch", TokenKind::Identifier));

  // `$type` is Variable, `String` is TypeName, `true` is Boolean, `null` is Null.
  assert!(non_ws.contains(&("type", TokenKind::Variable)));
  assert!(non_ws.contains(&("String", TokenKind::TypeName)));
  assert!(non_ws.contains(&("true", TokenKind::Boolean)));
  assert!(non_ws.contains(&("null", TokenKind::Null)));

  // `@cache` is Directive.
  assert!(non_ws.contains(&("@", TokenKind::Directive)));
  assert!(non_ws.contains(&("cache", TokenKind::Directive)));

  // Contextual keyword spellings used as field names and argument names are NOT Keyword.
  assert!(non_ws.contains(&("aliasName", TokenKind::Identifier)));
  assert!(non_ws.contains(&("type", TokenKind::FieldName)));
  assert!(non_ws.contains(&("query", TokenKind::ArgumentName)));
  assert!(non_ws.contains(&("input", TokenKind::ArgumentName)));
  assert!(non_ws.contains(&("ACTIVE", TokenKind::EnumValue)));
  assert!(non_ws.contains(&("query", TokenKind::FieldName)));
  assert!(non_ws.contains(&("on", TokenKind::FieldName)));
  assert!(non_ws.contains(&("set", TokenKind::FieldName)));
  assert!(non_ws.contains(&("map", TokenKind::FieldName)));
  assert!(non_ws.contains(&("const", TokenKind::FieldName)));

  // `fragment` and `on` in fragment positions ARE Keyword; `User` is TypeName.
  assert!(non_ws.contains(&("fragment", TokenKind::Keyword)));
  assert!(non_ws.contains(&("on", TokenKind::Keyword)));
  assert!(non_ws.contains(&("User", TokenKind::TypeName)));
}

#[test]
fn schema_pane_colors_graphqlx_constructs_and_descriptions() {
  let schema = r#"
    use ~::common::{Id, Time as Timestamp}

    "A user record."
    type User<T = String> implements Node @entity where T: Printable {
      "Primary identifier."
      id: ID!
      label: String = "default"
      status: Status = Status::ACTIVE
    }

    enum Status {
      ACTIVE
      ARCHIVED
    }

    mod billing {
      const LIMIT: Int = const { 16 << 2 }
      const LETTER: Char = 'a'
    }

    directive @entity repeatable on OBJECT | INTERFACE
  "#;

  let analysis = analyze_schema(schema);
  assert!(
    !analysis.has_errors(),
    "unexpected schema diagnostics: {:?}",
    analysis.diagnostics()
  );

  let decoded = decode_tokens(schema, analysis.tokens());
  let non_ws: Vec<(&str, TokenKind)> = decoded
    .iter()
    .filter(|(_, k, _)| *k != TokenKind::Whitespace)
    .map(|(t, k, _)| (t.as_str(), *k))
    .collect();

  // Descriptions are DocString; value literals are String.
  assert!(non_ws.contains(&("\"A user record.\"", TokenKind::DocString)));
  assert!(non_ws.contains(&("\"Primary identifier.\"", TokenKind::DocString)));
  assert!(non_ws.contains(&("\"default\"", TokenKind::String)));

  // Keywords vs names in use/mod/type/const/directive.
  assert!(non_ws.contains(&("use", TokenKind::Keyword)));
  assert!(non_ws.contains(&("as", TokenKind::Keyword)));
  assert!(non_ws.contains(&("Timestamp", TokenKind::Identifier)));
  assert!(non_ws.contains(&("type", TokenKind::Keyword)));
  assert!(non_ws.contains(&("User", TokenKind::TypeName)));
  assert!(non_ws.contains(&("implements", TokenKind::Keyword)));
  assert!(non_ws.contains(&("Node", TokenKind::TypeName)));
  assert!(non_ws.contains(&("where", TokenKind::Keyword)));
  assert!(non_ws.contains(&("entity", TokenKind::Directive)));
  assert!(non_ws.contains(&("id", TokenKind::FieldName)));
  assert!(non_ws.contains(&("ACTIVE", TokenKind::EnumValue)));
  assert!(non_ws.contains(&("mod", TokenKind::Keyword)));
  assert!(non_ws.contains(&("billing", TokenKind::Identifier)));
  assert!(non_ws.contains(&("const", TokenKind::Keyword)));
  assert!(non_ws.contains(&("LIMIT", TokenKind::Identifier)));
  assert!(non_ws.contains(&("16", TokenKind::Number)));
  assert!(non_ws.contains(&("<<", TokenKind::Operator)));
  assert!(non_ws.contains(&("'a'", TokenKind::Char)));
  assert!(non_ws.contains(&("repeatable", TokenKind::Keyword)));
  assert!(non_ws.contains(&("OBJECT", TokenKind::EnumValue)));
}

#[test]
fn document_and_schema_modes_enforce_separate_roots_and_recover_multiple_errors() {
  let exec_src = "query Q { user { id } }";
  let schema_src = "type User { id: ID! }";

  assert!(!analyze_document(exec_src).has_errors());
  assert!(analyze_schema(exec_src).has_errors());
  assert!(!analyze_mixed(exec_src).has_errors());

  assert!(!analyze_schema(schema_src).has_errors());
  assert!(analyze_document(schema_src).has_errors());
  assert!(!analyze_mixed(schema_src).has_errors());

  // Multiple syntax errors in a single schema are recovered and serialized to valid JSON.
  let multi_err_schema = "type BrokenA { id: }\ntype BrokenB { name: }";
  let analysis = analyze_schema(multi_err_schema);
  assert!(analysis.has_errors());
  assert!(
    analysis.diagnostics().len() >= 2,
    "expected recovery to report both errors, got {:?}",
    analysis.diagnostics()
  );

  let json = analysis.report().to_json();
  let value: serde_json::Value = serde_json::from_str(&json).expect("valid diagnostic JSON");
  assert_eq!(value["has_errors"], serde_json::Value::Bool(true));
  assert_eq!(
    value["diagnostics"].as_array().map(Vec::len),
    Some(analysis.diagnostics().len())
  );
}
