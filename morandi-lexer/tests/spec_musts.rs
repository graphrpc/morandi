//! GraphQL September 2025 lexical requirement tests covering maximal-munch names (§2.1.8),
//! float lookahead against periods (§2.10.2), non-surrogate adjacent Unicode escape pairs
//! (§2.10.4), and SourceCharacter validation inside block strings (§2.10.4).

#![cfg(all(any(feature = "std", feature = "alloc"), feature = "graphql"))]
#![allow(missing_docs)]

use morandi_lexer::{
  Tokens,
  graphql::syntactic::{SyntacticLexer, SyntacticToken},
  tokora::lexer::Lexed,
};

fn lex_str(source: &str) -> (Vec<SyntacticToken<&str>>, usize) {
  let mut tokens = Vec::new();
  let mut errors = 0usize;
  for item in Tokens::<SyntacticLexer<'_>>::new(source) {
    match item.data {
      Lexed::Token(tok) => tokens.push(tok),
      Lexed::Error(_) => errors += 1,
    }
  }
  (tokens, errors)
}

fn lex_bytes(source: &[u8]) -> (Vec<SyntacticToken<&[u8]>>, usize) {
  let mut tokens = Vec::new();
  let mut errors = 0usize;
  for item in Tokens::<SyntacticLexer<'_, [u8]>>::new(source) {
    match item.data {
      Lexed::Token(tok) => tokens.push(tok),
      Lexed::Error(_) => errors += 1,
    }
  }
  (tokens, errors)
}

/// §2.1.8: a Name token is always maximal and must not split before a NameContinue character.
#[test]
fn name_consumes_maximal_continue_sequence() {
  for source in ["a1", "_a0", "foo_bar9", "A_0_Z", "query1", "on2", "true0"] {
    let (str_tokens, str_errors) = lex_str(source);
    assert_eq!(str_errors, 0, "unexpected error for `{source}`");
    assert_eq!(
      str_tokens.len(),
      1,
      "`{source}` must lex as one maximal Name token, got {str_tokens:?}"
    );
    assert!(
      matches!(str_tokens[0], SyntacticToken::Identifier(s) if s == source),
      "expected Identifier({source:?}), got {:?}",
      str_tokens[0]
    );

    let (byte_tokens, byte_errors) = lex_bytes(source.as_bytes());
    assert_eq!(byte_errors, 0, "unexpected byte error for `{source}`");
    assert_eq!(byte_tokens.len(), 1, "byte lexer split `{source}`");
    assert!(
      matches!(byte_tokens[0], SyntacticToken::Identifier(b) if b == source.as_bytes()),
      "expected byte Identifier({source:?}), got {:?}",
      byte_tokens[0]
    );
  }
}

/// §2.10.2: a FloatValue must not be followed immediately by `.`.
#[test]
fn float_followed_by_period_is_refused() {
  for source in ["1.23.4", "0.1.2", "-1.23.4", "1e2.3", "1.2e3.4"] {
    let (_, str_errors) = lex_str(source);
    assert!(
      str_errors > 0,
      "str lexer accepted `{source}`, which violates FloatValue [lookahead != `.`]"
    );

    let (_, byte_errors) = lex_bytes(source.as_bytes());
    assert!(
      byte_errors > 0,
      "byte lexer accepted `{source}`, which violates FloatValue [lookahead != `.`]"
    );
  }
}

/// §2.10.4: adjacent fixed-width Unicode escapes whose first code unit is not a leading surrogate
/// must each denote a Unicode scalar value.
#[test]
fn adjacent_non_leading_unicode_escapes_require_scalar_values() {
  // Two valid non-surrogate scalar escapes succeed and produce one string token.
  for valid in [
    r#""\u0041\u0042""#,
    r#""\uD7FF\uE000""#,
    r#""\u0000\uFFFF""#,
    r#""\uD83D\uDE00""#,
  ] {
    let (tokens, errors) = lex_str(valid);
    assert_eq!(errors, 0, "valid escapes refused: `{valid}`");
    assert_eq!(tokens.len(), 1, "expected one string token for `{valid}`");

    let (byte_tokens, byte_errors) = lex_bytes(valid.as_bytes());
    assert_eq!(
      byte_errors, 0,
      "byte lexer refused valid escapes: `{valid}`"
    );
    assert_eq!(byte_tokens.len(), 1);
  }

  // First code unit is a trailing surrogate or second code unit is any lone surrogate.
  for invalid in [
    r#""\uDC00\u0041""#,
    r#""\uDFFF\u0041""#,
    r#""\u0041\uD800""#,
    r#""\u0041\uDBFF""#,
    r#""\u0041\uDC00""#,
    r#""\u0041\uDFFF""#,
    r#""\uDC00\uD800""#,
    r#""\uDC00\uDC00""#,
    r#""\uD800\u0041""#,
    r#""\uD800\uD800""#,
  ] {
    let (_, str_errors) = lex_str(invalid);
    assert!(
      str_errors > 0,
      "str lexer accepted invalid adjacent Unicode escapes `{invalid}`"
    );

    let (_, byte_errors) = lex_bytes(invalid.as_bytes());
    assert!(
      byte_errors > 0,
      "byte lexer accepted invalid adjacent Unicode escapes `{invalid}`"
    );
  }
}

/// §2.10.4: block strings may only contain valid SourceCharacter Unicode scalar values; byte
/// sequences that do not decode to Unicode scalar values (lone UTF-8 surrogates, overlong
/// encodings, truncated sequences, stray continuation bytes) must be refused.
#[test]
fn block_strings_refuse_non_source_character_byte_sequences() {
  // Valid Unicode scalar values (ASCII, tab, LF, CR, and multi-byte UTF-8) are accepted.
  for valid in [
    "\"\"\"hello\tworld\nnext\r\nline\"\"\"",
    "\"\"\"café 日本語 😀\"\"\"",
  ] {
    let (tokens, errors) = lex_str(valid);
    assert_eq!(errors, 0, "valid block string refused: `{valid:?}`");
    assert_eq!(tokens.len(), 1);

    let (byte_tokens, byte_errors) = lex_bytes(valid.as_bytes());
    assert_eq!(byte_errors, 0, "byte lexer refused valid block string");
    assert_eq!(byte_tokens.len(), 1);
  }

  // Non-SourceCharacter byte sequences inside `"""..."""` must be refused by the byte lexer.
  let invalid_payloads: &[(&str, &[u8])] = &[
    (
      "UTF-8 lone high surrogate U+D800",
      b"\"\"\"a\xED\xA0\x80b\"\"\"",
    ),
    (
      "UTF-8 lone low surrogate U+DFFF",
      b"\"\"\"a\xED\xBF\xBFb\"\"\"",
    ),
    ("overlong NUL encoding", b"\"\"\"a\xC0\x80b\"\"\""),
    ("stray continuation byte", b"\"\"\"a\x80b\"\"\""),
    ("invalid 0xFF byte", b"\"\"\"a\xFFb\"\"\""),
    ("truncated 3-byte UTF-8 sequence", b"\"\"\"a\xE2\x82\"\"\""),
  ];
  for &(label, bytes) in invalid_payloads {
    let (_, byte_errors) = lex_bytes(bytes);
    assert!(
      byte_errors > 0,
      "byte lexer accepted non-SourceCharacter sequence ({label}) in block string"
    );
  }
}
