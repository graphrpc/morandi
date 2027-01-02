//! Thin `wasm-bindgen` JavaScript exports targeting `wasm32-unknown-unknown`.

use js_sys::Uint32Array;
use wasm_bindgen::prelude::wasm_bindgen;

use crate::{Analysis, TokenKind, analyze_document, analyze_mixed, analyze_schema, tokenize};

/// Owned single-pass analysis result returned to JavaScript so an editor can fetch both packed
/// syntax tokens and JSON diagnostics from one lossless parse.
#[wasm_bindgen]
pub struct AnalyzedSource {
  inner: Analysis,
}

#[wasm_bindgen]
impl AnalyzedSource {
  /// Returns the packed `[start_utf16, end_utf16, kind_and_flags]` token buffer as a `Uint32Array`.
  #[wasm_bindgen]
  pub fn tokens(&self) -> Uint32Array {
    Uint32Array::from(self.inner.tokens())
  }

  /// Returns the diagnostic report serialized as compact JSON.
  #[wasm_bindgen]
  pub fn diagnostics_json(&self) -> String {
    self.inner.report().to_json()
  }

  /// Whether the parse found at least one error.
  #[wasm_bindgen]
  pub fn has_errors(&self) -> bool {
    self.inner.has_errors()
  }

  /// Number of kept diagnostics in this report.
  #[wasm_bindgen]
  pub fn error_count(&self) -> u32 {
    u32::try_from(self.inner.diagnostics().len()).unwrap_or(u32::MAX)
  }

  /// Number of errors dropped past the diagnostic ceiling.
  #[wasm_bindgen]
  pub fn refused_errors(&self) -> u32 {
    self.inner.refused_errors()
  }
}

/// Stateless GraphQLx lexical tokenization returning a packed `Uint32Array`.
#[wasm_bindgen(js_name = tokenize)]
pub fn wasm_tokenize(source: &str) -> Uint32Array {
  let packed = tokenize(source);
  Uint32Array::from(packed.as_slice())
}

/// Grammar-aware tokenization for an executable GraphQLx document.
#[wasm_bindgen(js_name = tokenize_document)]
pub fn wasm_tokenize_document(source: &str) -> Uint32Array {
  let analysis = analyze_document(source);
  Uint32Array::from(analysis.tokens())
}

/// Grammar-aware tokenization for a GraphQLx schema (SDL).
#[wasm_bindgen(js_name = tokenize_schema)]
pub fn wasm_tokenize_schema(source: &str) -> Uint32Array {
  let analysis = analyze_schema(source);
  Uint32Array::from(analysis.tokens())
}

/// Checks an executable GraphQLx document and returns compact JSON diagnostics.
#[wasm_bindgen(js_name = check_document)]
pub fn wasm_check_document(source: &str) -> String {
  analyze_document(source).report().to_json()
}

/// Checks a GraphQLx schema (SDL) and returns compact JSON diagnostics.
#[wasm_bindgen(js_name = check_schema)]
pub fn wasm_check_schema(source: &str) -> String {
  analyze_schema(source).report().to_json()
}

/// Checks a mixed GraphQLx document and returns compact JSON diagnostics.
#[wasm_bindgen(js_name = check_mixed)]
pub fn wasm_check_mixed(source: &str) -> String {
  analyze_mixed(source).report().to_json()
}

/// Single-pass parse for an executable GraphQLx document returning tokens and diagnostics together.
#[wasm_bindgen(js_name = analyze_document)]
pub fn wasm_analyze_document(source: &str) -> AnalyzedSource {
  AnalyzedSource {
    inner: analyze_document(source),
  }
}

/// Single-pass parse for a GraphQLx schema (SDL) returning tokens and diagnostics together.
#[wasm_bindgen(js_name = analyze_schema)]
pub fn wasm_analyze_schema(source: &str) -> AnalyzedSource {
  AnalyzedSource {
    inner: analyze_schema(source),
  }
}

/// Single-pass parse for a mixed GraphQLx document returning tokens and diagnostics together.
#[wasm_bindgen(js_name = analyze_mixed)]
pub fn wasm_analyze_mixed(source: &str) -> AnalyzedSource {
  AnalyzedSource {
    inner: analyze_mixed(source),
  }
}

/// Returns the JSON array of canonical [`TokenKind`] names indexed by discriminant.
#[wasm_bindgen(js_name = token_kind_names)]
pub fn wasm_token_kind_names() -> String {
  let names: Vec<&'static str> = TokenKind::ALL.iter().map(|kind| kind.as_str()).collect();
  serde_json::to_string(&names).unwrap_or_else(|_| String::from("[]"))
}
