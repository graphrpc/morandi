//! GraphQLx lossless parsing and plain-word diagnostic extraction for document and schema panes.

use morandi_lexer::limits::LosslessLimits;
use morandi_parser::graphqlx::lossless::{
  GraphqlxLosslessErrorValue, parse_document_from_reporting,
  parse_executable_document_from_reporting, parse_type_system_document_from_reporting,
};
use serde::Serialize;
use tokora::diagnostic::{Diagnose, Severity as TokoraSeverity};

use crate::{
  tokens::{collect_cst_tokens, tokenize_with_index},
  utf16::Utf16Index,
};

/// Which GraphQLx grammar root [`analyze`](crate::analyze) parses.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum DocumentMode {
  /// Executable GraphQLx document (`query`, `mutation`, `subscription`, `fragment`, `use`).
  Executable,
  /// GraphQLx schema / type-system document (`schema`, `type`, `interface`, `union`, `enum`,
  /// `input`, `scalar`, `directive`, `extend`, `use`, `mod`, `const`).
  Schema,
  /// Mixed GraphQLx document admitting both executable and type-system definitions.
  Mixed,
}

/// Severity of a diagnostic reported by `morandi-wasm`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
  /// A syntax or input refusal that prevents the document from being valid.
  Error,
  /// A non-fatal warning.
  Warning,
}

/// One diagnostic with UTF-16 code-unit spans, 1-based line/column positions, and plain-word
/// message text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
  start_utf16: u32,
  end_utf16: u32,
  start_line: u32,
  start_col: u32,
  end_line: u32,
  end_col: u32,
  severity: Severity,
  code: String,
  message: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  help: Option<String>,
}

impl Diagnostic {
  /// Inclusive start offset in UTF-16 code units.
  #[inline]
  pub const fn start_utf16(&self) -> u32 {
    self.start_utf16
  }

  /// Exclusive end offset in UTF-16 code units.
  #[inline]
  pub const fn end_utf16(&self) -> u32 {
    self.end_utf16
  }

  /// 1-based start line number.
  #[inline]
  pub const fn start_line(&self) -> u32 {
    self.start_line
  }

  /// 1-based start column in UTF-16 code units.
  #[inline]
  pub const fn start_col(&self) -> u32 {
    self.start_col
  }

  /// 1-based end line number.
  #[inline]
  pub const fn end_line(&self) -> u32 {
    self.end_line
  }

  /// 1-based end column in UTF-16 code units.
  #[inline]
  pub const fn end_col(&self) -> u32 {
    self.end_col
  }

  /// Diagnostic severity.
  #[inline]
  pub const fn severity(&self) -> Severity {
    self.severity
  }

  /// Stable diagnostic code (for example `morandi::syntax::unexpected-token`).
  #[inline]
  pub fn code(&self) -> &str {
    &self.code
  }

  /// Plain-word diagnostic message without embedded byte offsets.
  #[inline]
  pub fn message(&self) -> &str {
    &self.message
  }

  /// Optional plain-word suggestion explaining how to address the error.
  #[inline]
  pub fn help(&self) -> Option<&str> {
    self.help.as_deref()
  }
}

/// JSON-serializable diagnostic report returned by a parse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CheckReport {
  has_errors: bool,
  refused_errors: u32,
  diagnostics: Vec<Diagnostic>,
}

impl CheckReport {
  /// Whether the parser found at least one error (kept or refused past the diagnostic ceiling).
  #[inline]
  pub const fn has_errors(&self) -> bool {
    self.has_errors
  }

  /// Number of errors dropped after hitting the parser's kept-diagnostic ceiling.
  #[inline]
  pub const fn refused_errors(&self) -> u32 {
    self.refused_errors
  }

  /// Kept diagnostics in parse order.
  #[inline]
  pub fn diagnostics(&self) -> &[Diagnostic] {
    &self.diagnostics
  }

  /// Serializes this report to compact JSON.
  pub fn to_json(&self) -> String {
    serde_json::to_string(self).unwrap_or_else(|_| {
      String::from("{\"has_errors\":true,\"refused_errors\":0,\"diagnostics\":[]}")
    })
  }
}

/// Result of a single-pass lossless analysis: packed syntax tokens and diagnostics together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Analysis {
  tokens: Vec<u32>,
  report: CheckReport,
}

impl Analysis {
  /// Packed `[start_utf16, end_utf16, kind_and_flags]` triples covering 100% of the source text.
  #[inline]
  pub fn tokens(&self) -> &[u32] {
    &self.tokens
  }

  /// Diagnostic report for this parse.
  #[inline]
  pub const fn report(&self) -> &CheckReport {
    &self.report
  }

  /// Whether the source had at least one parse or lexical error.
  #[inline]
  pub const fn has_errors(&self) -> bool {
    self.report.has_errors()
  }

  /// Number of errors dropped past the diagnostic ceiling.
  #[inline]
  pub const fn refused_errors(&self) -> u32 {
    self.report.refused_errors()
  }

  /// Kept diagnostics in parse order.
  #[inline]
  pub fn diagnostics(&self) -> &[Diagnostic] {
    self.report.diagnostics()
  }
}

/// Parses `source` under `mode` in a single lossless pass, producing grammar-aware syntax tokens
/// and plain-word diagnostics with UTF-16 code-unit spans.
pub(crate) fn analyze_source(source: &str, mode: DocumentMode) -> Analysis {
  let index = Utf16Index::new(source);
  let mut diagnostics = Vec::new();
  let limits = LosslessLimits::default();

  let mut record = |error: &GraphqlxLosslessErrorValue<&str>| {
    diagnostics.push(convert_diagnostic(source, &index, error));
  };

  let parsed = match mode {
    DocumentMode::Executable => {
      parse_executable_document_from_reporting(source, limits, &mut record)
    }
    DocumentMode::Schema => parse_type_system_document_from_reporting(source, limits, &mut record),
    DocumentMode::Mixed => parse_document_from_reporting(source, limits, &mut record),
  };

  match parsed {
    Ok(parse) => {
      let tokens = collect_cst_tokens(source, &index, &parse);
      let refused_errors = u32::try_from(parse.refused_errors()).unwrap_or(u32::MAX);
      let has_errors = parse.has_errors();
      Analysis {
        tokens,
        report: CheckReport {
          has_errors,
          refused_errors,
          diagnostics,
        },
      }
    }
    Err(refused) => {
      let end_u16 = index.utf16_len();
      let (end_line, end_col) = index.line_col(end_u16);
      diagnostics.push(Diagnostic {
        start_utf16: 0,
        end_utf16: end_u16,
        start_line: 1,
        start_col: 1,
        end_line,
        end_col,
        severity: Severity::Error,
        code: String::from("morandi::syntax::source-too-long"),
        message: refused.to_string(),
        help: None,
      });
      let tokens = tokenize_with_index(source, &index);
      Analysis {
        tokens,
        report: CheckReport {
          has_errors: true,
          refused_errors: 0,
          diagnostics,
        },
      }
    }
  }
}

fn convert_diagnostic(
  source: &str,
  index: &Utf16Index,
  error: &GraphqlxLosslessErrorValue<&str>,
) -> Diagnostic {
  let (start_byte, end_byte) = match error.primary().span() {
    Some(span) => (span.start(), span.end()),
    None => (0, source.len()),
  };
  let start_utf16 = index.byte_to_utf16(source, start_byte);
  let end_utf16 = index.byte_to_utf16(source, end_byte).max(start_utf16);
  let (start_line, start_col) = index.line_col(start_utf16);
  let (end_line, end_col) = index.line_col(end_utf16);
  let severity = match error.severity() {
    TokoraSeverity::Warning => Severity::Warning,
    _ => Severity::Error,
  };

  Diagnostic {
    start_utf16,
    end_utf16,
    start_line,
    start_col,
    end_line,
    end_col,
    severity,
    code: error.code().as_str().to_string(),
    message: error.to_string(),
    help: error.help().map(str::to_string),
  }
}
