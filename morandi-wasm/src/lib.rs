//! WebAssembly and browser-oriented language bindings for GraphQLx, backed directly by
//! `morandi-lexer` and `morandi-parser`.
//!
//! All spans and positions are expressed in **UTF-16 code units** so JavaScript editors such as
//! CodeMirror 6 can apply syntax decorations and inline diagnostic squiggles without re-scanning
//! UTF-8 text.
//!
//! # Token layout
//!
//! Every tokenization door produces a flat `Vec<u32>` (exported as a `Uint32Array` on `wasm32`)
//! made of consecutive 3-word records (`[start_utf16, end_utf16, kind_and_flags]`):
//!
//! - `start_utf16`: inclusive UTF-16 code-unit start offset;
//! - `end_utf16`: exclusive UTF-16 code-unit end offset;
//! - `kind_and_flags`: low 8 bits hold the [`TokenKind`] discriminant; [`FLAG_TRIVIA`] marks
//!   trivia; [`FLAG_IN_ERROR`] marks tokens inside a recovery hole or unlexed gap.

#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]
#![deny(missing_docs)]

mod analyze;
mod complete;
mod format;
mod hover;
mod tokens;
mod utf16;
mod workspace;

#[cfg(target_arch = "wasm32")]
mod wasm_api;

pub use analyze::{Analysis, CheckReport, Diagnostic, DocumentMode, Severity};
pub use complete::{CompletionItem, CompletionKind, CompletionList};
pub use hover::HoverInfo;
pub use tokens::{FLAG_IN_ERROR, FLAG_TRIVIA, TOKEN_STRIDE, TokenKind};
pub use workspace::{
  DocArg, DocDirective, DocEnumValue, DocField, DocType, FindingLabel, Pane, SchemaDocs,
  SchemaRoots, Suggestion, Workspace, WorkspaceFinding, WorkspaceReport,
};

use utf16::Utf16Index;

/// Compiles `schema` and `document` together through `morandi-compiler` and returns the full
/// [`WorkspaceReport`] (diagnostics, secondary labels, and clickable compiler suggestions).
pub fn check_workspace(schema: &str, document: &str) -> WorkspaceReport {
  Workspace::new(schema, document).report()
}

/// Tokenizes GraphQLx `source` directly with `morandi_lexer::graphqlx::lossless::LosslessLexer`,
/// returning packed `[start_utf16, end_utf16, kind_and_flags]` triples covering 100% of `source`.
pub fn tokenize(source: &str) -> Vec<u32> {
  let index = Utf16Index::new(source);
  tokens::tokenize_with_index(source, &index)
}

/// Parses GraphQLx `source` under `mode` in a single lossless pass, returning grammar-aware
/// syntax tokens and plain-word diagnostics with UTF-16 code-unit positions.
pub fn analyze(source: &str, mode: DocumentMode) -> Analysis {
  analyze::analyze_source(source, mode)
}

/// Parses `source` as an executable GraphQLx document (`query`, `mutation`, `subscription`,
/// `fragment`, `use`).
pub fn analyze_document(source: &str) -> Analysis {
  analyze::analyze_source(source, DocumentMode::Executable)
}

/// Parses `source` as a GraphQLx schema (type-system document).
pub fn analyze_schema(source: &str) -> Analysis {
  analyze::analyze_source(source, DocumentMode::Schema)
}

/// Parses `source` as a mixed GraphQLx document admitting both executable and type-system items.
pub fn analyze_mixed(source: &str) -> Analysis {
  analyze::analyze_source(source, DocumentMode::Mixed)
}
