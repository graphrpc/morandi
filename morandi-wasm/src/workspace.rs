//! Full schema + document checking, documentation extraction, hover, and completion backed
//! directly by `morandi-compiler`.

use morandi_compiler::graphqlx::{
  Analysis as CompilerAnalysis, DefKind, Layout, Limits, Model, Options, Origin, Package,
  RootOperation, SourceFile, SourceId, Tier, analyze as compile_graphqlx,
};
use morandi_lexer::limits::LosslessLimits;
use morandi_parser::graphqlx::lossless::{
  SyntaxNode, parse_executable_document_from_reporting, parse_type_system_document_from_reporting,
};
use serde::Serialize;
use tokora::diagnostic::{Diagnose, Severity as TokoraSeverity};

use crate::{
  Severity,
  complete::{CompletionList, complete_at},
  format::{
    def_kind_label, deprecation_of, extract_did_you_mean, format_type_expr, format_value,
    primary_named_type, root_def,
  },
  hover::{HoverContext, HoverInfo},
  tokens::{collect_cst_tokens, tokenize_with_index},
  utf16::Utf16Index,
};

const SCHEMA_FILE: &str = "schema.graphqlx";
const DOCUMENT_FILE: &str = "document.graphqlx";

/// Which editor pane a diagnostic, hover, or completion request targets.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Pane {
  /// The schema (type-system) pane.
  Schema,
  /// The executable document pane.
  Document,
}

/// Secondary span label attached to a compiler finding (for example a conflicting definition).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FindingLabel {
  pane: Pane,
  start_utf16: u32,
  end_utf16: u32,
  start_line: u32,
  start_col: u32,
  end_line: u32,
  end_col: u32,
  message: String,
}

impl FindingLabel {
  /// Pane holding the secondary span.
  #[inline]
  pub const fn pane(&self) -> Pane {
    self.pane
  }

  /// Inclusive UTF-16 start offset.
  #[inline]
  pub const fn start_utf16(&self) -> u32 {
    self.start_utf16
  }

  /// Exclusive UTF-16 end offset.
  #[inline]
  pub const fn end_utf16(&self) -> u32 {
    self.end_utf16
  }

  /// 1-based start line.
  #[inline]
  pub const fn start_line(&self) -> u32 {
    self.start_line
  }

  /// 1-based start column in UTF-16 code units.
  #[inline]
  pub const fn start_col(&self) -> u32 {
    self.start_col
  }

  /// Plain-word label text.
  #[inline]
  pub fn message(&self) -> &str {
    &self.message
  }
}

/// Clickable replacement suggestion extracted directly from `morandi-compiler`'s own `help`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Suggestion {
  replacement: String,
  label: String,
}

impl Suggestion {
  /// Replacement identifier text to apply at the diagnostic's primary span.
  #[inline]
  pub fn replacement(&self) -> &str {
    &self.replacement
  }

  /// Human-readable quick-fix button label (for example ``Did you mean `nick`?``).
  #[inline]
  pub fn label(&self) -> &str {
    &self.label
  }
}

/// One finding emitted directly by `morandi-compiler`, projected to UTF-16 pane coordinates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WorkspaceFinding {
  pane: Pane,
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
  primary_label: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  help: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  suggestion: Option<Suggestion>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  labels: Vec<FindingLabel>,
}

impl WorkspaceFinding {
  /// Editor pane where this finding points.
  #[inline]
  pub const fn pane(&self) -> Pane {
    self.pane
  }

  /// Inclusive UTF-16 start offset.
  #[inline]
  pub const fn start_utf16(&self) -> u32 {
    self.start_utf16
  }

  /// Exclusive UTF-16 end offset.
  #[inline]
  pub const fn end_utf16(&self) -> u32 {
    self.end_utf16
  }

  /// 1-based start line.
  #[inline]
  pub const fn start_line(&self) -> u32 {
    self.start_line
  }

  /// 1-based start column in UTF-16 code units.
  #[inline]
  pub const fn start_col(&self) -> u32 {
    self.start_col
  }

  /// 1-based end line.
  #[inline]
  pub const fn end_line(&self) -> u32 {
    self.end_line
  }

  /// 1-based end column in UTF-16 code units.
  #[inline]
  pub const fn end_col(&self) -> u32 {
    self.end_col
  }

  /// Finding severity (`Error` or `Warning`).
  #[inline]
  pub const fn severity(&self) -> Severity {
    self.severity
  }

  /// Stable `morandi::<family>::<rule>` code.
  #[inline]
  pub fn code(&self) -> &str {
    &self.code
  }

  /// Compiler message text.
  #[inline]
  pub fn message(&self) -> &str {
    &self.message
  }

  /// Optional primary span label from `morandi-compiler`.
  #[inline]
  pub fn primary_label(&self) -> Option<&str> {
    self.primary_label.as_deref()
  }

  /// Optional advice text from `morandi-compiler`.
  #[inline]
  pub fn help(&self) -> Option<&str> {
    self.help.as_deref()
  }

  /// Optional clickable "did you mean" replacement derived from `morandi-compiler`'s `help`.
  #[inline]
  pub fn suggestion(&self) -> Option<&Suggestion> {
    self.suggestion.as_ref()
  }

  /// Secondary spans and labels pointing to related declarations or sites.
  #[inline]
  pub fn labels(&self) -> &[FindingLabel] {
    &self.labels
  }
}

/// Complete semantic + syntax check report produced by `morandi-compiler`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WorkspaceReport {
  is_ok: bool,
  has_errors: bool,
  truncated: bool,
  error_count: u32,
  findings: Vec<WorkspaceFinding>,
}

impl WorkspaceReport {
  /// Whether `morandi-compiler` accepted the schema and document with zero errors.
  #[inline]
  pub const fn is_ok(&self) -> bool {
    self.is_ok
  }

  /// Whether at least one error was reported.
  #[inline]
  pub const fn has_errors(&self) -> bool {
    self.has_errors
  }

  /// Whether the compiler hit its kept-diagnostic ceiling and dropped later findings.
  #[inline]
  pub const fn truncated(&self) -> bool {
    self.truncated
  }

  /// Total error count reported by `morandi-compiler`.
  #[inline]
  pub const fn error_count(&self) -> u32 {
    self.error_count
  }

  /// Findings in `morandi-compiler`'s deterministic order.
  #[inline]
  pub fn findings(&self) -> &[WorkspaceFinding] {
    &self.findings
  }

  /// Serializes the report as compact JSON.
  pub fn to_json(&self) -> String {
    serde_json::to_string(self).unwrap_or_else(|_| {
      String::from("{\"is_ok\":false,\"has_errors\":true,\"truncated\":false,\"error_count\":0,\"findings\":[]}")
    })
  }
}

/// Root operation type names for the schema documentation browser.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SchemaRoots {
  #[serde(skip_serializing_if = "Option::is_none")]
  query: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  mutation: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  subscription: Option<String>,
}

/// Argument or input field documentation entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DocArg {
  name: String,
  type_str: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  named_type: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  default_value: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  description: Option<String>,
  deprecated: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  deprecation_reason: Option<String>,
}

/// Object or interface field documentation entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DocField {
  name: String,
  type_str: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  named_type: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  default_value: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  description: Option<String>,
  deprecated: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  deprecation_reason: Option<String>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  arguments: Vec<DocArg>,
  #[serde(skip_serializing_if = "Option::is_none")]
  line: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  offset_utf16: Option<u32>,
}

/// Enum value documentation entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DocEnumValue {
  name: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  description: Option<String>,
  deprecated: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  deprecation_reason: Option<String>,
}

/// Type documentation entry extracted from `morandi-compiler`'s [`Model`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DocType {
  name: String,
  kind: String,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  type_params: Vec<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  description: Option<String>,
  deprecated: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  deprecation_reason: Option<String>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  implements: Vec<String>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  union_members: Vec<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  aliased: Option<String>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  fields: Vec<DocField>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  input_fields: Vec<DocArg>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  enum_values: Vec<DocEnumValue>,
  #[serde(skip_serializing_if = "Option::is_none")]
  line: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  offset_utf16: Option<u32>,
}

impl DocType {
  /// Type name.
  #[inline]
  pub fn name(&self) -> &str {
    &self.name
  }
}

/// Directive documentation entry extracted from `morandi-compiler`'s [`Model`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DocDirective {
  name: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  description: Option<String>,
  repeatable: bool,
  locations: Vec<String>,
  #[serde(skip_serializing_if = "Vec::is_empty")]
  arguments: Vec<DocArg>,
}

impl DocDirective {
  /// Directive name without leading `@`.
  #[inline]
  pub fn name(&self) -> &str {
    &self.name
  }
}

/// Complete browsable documentation tree built directly from `morandi-compiler`'s [`Model`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SchemaDocs {
  roots: SchemaRoots,
  types: Vec<DocType>,
  directives: Vec<DocDirective>,
}

impl SchemaDocs {
  /// Root operation type names (`query`, `mutation`, `subscription`).
  #[inline]
  pub const fn roots(&self) -> &SchemaRoots {
    &self.roots
  }

  /// User-defined schema types in deterministic order.
  #[inline]
  pub fn types(&self) -> &[DocType] {
    &self.types
  }

  /// Available directives (user-defined and executable built-ins).
  #[inline]
  pub fn directives(&self) -> &[DocDirective] {
    &self.directives
  }

  /// Serializes the documentation model as compact JSON.
  pub fn to_json(&self) -> String {
    serde_json::to_string(self)
      .unwrap_or_else(|_| String::from("{\"roots\":{},\"types\":[],\"directives\":[]}"))
  }
}

/// Compiled workspace holding the latest schema + document sources, `morandi-compiler` analysis,
/// lossless CSTs for syntax colors and incomplete-document completion, and UTF-16 indices.
pub struct Workspace {
  schema_source: String,
  document_source: String,
  schema_index: Utf16Index,
  document_index: Utf16Index,
  analysis: CompilerAnalysis,
  schema_source_id: Option<SourceId>,
  document_source_id: Option<SourceId>,
  schema_tree: Option<SyntaxNode>,
  document_tree: Option<SyntaxNode>,
  schema_tokens: Vec<u32>,
  document_tokens: Vec<u32>,
}

impl Workspace {
  /// Compiles `schema` and `document` together through `morandi_compiler::graphqlx::analyze`.
  pub fn new(schema: &str, document: &str) -> Self {
    let schema_source = schema.to_string();
    let document_source = document.to_string();
    let schema_index = Utf16Index::new(&schema_source);
    let document_index = Utf16Index::new(&document_source);

    let mut files = vec![SourceFile::new(SCHEMA_FILE, schema_source.as_str())];
    if !document_source.is_empty() {
      files.push(SourceFile::new(DOCUMENT_FILE, document_source.as_str()));
    }
    let root = Package::new("app", Layout::Flat, Tier::Std).with_files(files);
    let analysis = compile_graphqlx(&root, &[], &Limits::new(), &Options::new());

    let (schema_source_id, document_source_id) = resolve_source_ids(&analysis);

    let limits = LosslessLimits::default();
    let (schema_tree, schema_tokens) =
      parse_cst_and_tokens(&schema_source, &schema_index, true, limits);
    let (document_tree, document_tokens) =
      parse_cst_and_tokens(&document_source, &document_index, false, limits);

    Self {
      schema_source,
      document_source,
      schema_index,
      document_index,
      analysis,
      schema_source_id,
      document_source_id,
      schema_tree,
      document_tree,
      schema_tokens,
      document_tokens,
    }
  }

  /// Packed UTF-16 syntax tokens for the schema pane.
  #[inline]
  pub fn schema_tokens(&self) -> &[u32] {
    &self.schema_tokens
  }

  /// Packed UTF-16 syntax tokens for the document pane.
  #[inline]
  pub fn document_tokens(&self) -> &[u32] {
    &self.document_tokens
  }

  /// Direct access to the underlying `morandi-compiler` [`CompilerAnalysis`].
  #[inline]
  pub fn compiler_analysis(&self) -> &CompilerAnalysis {
    &self.analysis
  }

  /// Projects `morandi-compiler`'s diagnostics into a UTF-16 [`WorkspaceReport`].
  pub fn report(&self) -> WorkspaceReport {
    let diags = self.analysis.diagnostics();
    let mut findings = Vec::with_capacity(diags.len());

    for diag in diags.iter() {
      let primary = diag.primary();
      let (pane, src, idx) = self.pane_for_source(primary.source());
      let (start_byte, end_byte) = match primary.span() {
        Some(span) => (span.start(), span.end()),
        None => (0, 0),
      };
      let start_utf16 = idx.byte_to_utf16(src, start_byte);
      let end_utf16 = idx.byte_to_utf16(src, end_byte).max(start_utf16);
      let (start_line, start_col) = idx.line_col(start_utf16);
      let (end_line, end_col) = idx.line_col(end_utf16);

      let severity = match diag.severity() {
        TokoraSeverity::Warning => Severity::Warning,
        _ => Severity::Error,
      };
      let help = diag.help().map(str::to_string);
      let suggestion = help
        .as_deref()
        .and_then(extract_did_you_mean)
        .map(|replacement| Suggestion {
          label: format!("Did you mean `{replacement}`?"),
          replacement,
        });

      let mut labels = Vec::with_capacity(diag.labels());
      for i in 0..diag.labels() {
        let Some(lbl) = diag.label(i) else {
          continue;
        };
        let (l_pane, l_src, l_idx) = self.pane_for_source(lbl.location().source());
        let (ls, le) = match lbl.location().span() {
          Some(span) => (span.start(), span.end()),
          None => (0, 0),
        };
        let ls16 = l_idx.byte_to_utf16(l_src, ls);
        let le16 = l_idx.byte_to_utf16(l_src, le).max(ls16);
        let (l_sl, l_sc) = l_idx.line_col(ls16);
        let (l_el, l_ec) = l_idx.line_col(le16);
        labels.push(FindingLabel {
          pane: l_pane,
          start_utf16: ls16,
          end_utf16: le16,
          start_line: l_sl,
          start_col: l_sc,
          end_line: l_el,
          end_col: l_ec,
          message: lbl.text().to_string(),
        });
      }

      findings.push(WorkspaceFinding {
        pane,
        start_utf16,
        end_utf16,
        start_line,
        start_col,
        end_line,
        end_col,
        severity,
        code: diag.code().as_str().to_string(),
        message: diag.to_string(),
        primary_label: diag.primary_label().map(str::to_string),
        help,
        suggestion,
        labels,
      });
    }

    WorkspaceReport {
      is_ok: self.analysis.is_ok(),
      has_errors: !self.analysis.is_ok(),
      truncated: diags.truncated(),
      error_count: u32::try_from(diags.error_count()).unwrap_or(u32::MAX),
      findings,
    }
  }

  /// Extracts browsable schema documentation directly from `morandi-compiler`'s [`Model`].
  pub fn schema_docs(&self) -> SchemaDocs {
    build_schema_docs(
      self.analysis.model(),
      &self.schema_source,
      &self.schema_index,
      self.schema_source_id,
    )
  }

  /// Resolves hover information at `utf16_offset` in `pane`.
  pub fn hover(&self, pane: Pane, utf16_offset: u32) -> Option<HoverInfo> {
    let ctx = HoverContext {
      model: self.analysis.model(),
      schema_source: &self.schema_source,
      document_source: &self.document_source,
      schema_index: &self.schema_index,
      document_index: &self.document_index,
      schema_id: self.schema_source_id,
      document_id: self.document_source_id,
      schema_tree: self.schema_tree.as_ref(),
      document_tree: self.document_tree.as_ref(),
    };
    ctx.hover(pane, utf16_offset)
  }

  /// Computes cursor completions at `utf16_offset` in `pane`, including on incomplete documents.
  pub fn complete(&self, pane: Pane, utf16_offset: u32) -> CompletionList {
    let (src, idx, tree) = match pane {
      Pane::Schema => (
        self.schema_source.as_str(),
        &self.schema_index,
        self.schema_tree.as_ref(),
      ),
      Pane::Document => (
        self.document_source.as_str(),
        &self.document_index,
        self.document_tree.as_ref(),
      ),
    };
    complete_at(self.analysis.model(), pane, src, idx, tree, utf16_offset)
  }

  fn pane_for_source(&self, source_raw: u32) -> (Pane, &str, &Utf16Index) {
    if self
      .document_source_id
      .is_some_and(|id| id.get() == source_raw)
    {
      (Pane::Document, &self.document_source, &self.document_index)
    } else {
      (Pane::Schema, &self.schema_source, &self.schema_index)
    }
  }
}

fn resolve_source_ids(analysis: &CompilerAnalysis) -> (Option<SourceId>, Option<SourceId>) {
  let root_pkg = analysis.model().root_package();
  let mut schema_id = None;
  let mut doc_id = None;
  for id in analysis.sources().sources() {
    let src = analysis.sources().source(id);
    if src.package() == root_pkg && !src.is_package_source() {
      match src.path() {
        SCHEMA_FILE => schema_id = Some(id),
        DOCUMENT_FILE => doc_id = Some(id),
        _ => {}
      }
    }
  }
  (schema_id, doc_id)
}

fn parse_cst_and_tokens(
  source: &str,
  index: &Utf16Index,
  is_schema: bool,
  limits: LosslessLimits,
) -> (Option<SyntaxNode>, Vec<u32>) {
  if source.is_empty() {
    return (None, Vec::new());
  }
  let mut ignore = |_err: &morandi_parser::graphqlx::lossless::GraphqlxLosslessErrorValue<&str>| {};
  let parsed = if is_schema {
    parse_type_system_document_from_reporting(source, limits, &mut ignore)
  } else {
    parse_executable_document_from_reporting(source, limits, &mut ignore)
  };
  match parsed {
    Ok(parse) => {
      let tokens = collect_cst_tokens(source, index, &parse);
      let tree = parse.syntax();
      (Some(tree), tokens)
    }
    Err(_) => (None, tokenize_with_index(source, index)),
  }
}

fn build_schema_docs(
  model: &Model,
  schema_source: &str,
  schema_index: &Utf16Index,
  schema_id: Option<SourceId>,
) -> SchemaDocs {
  let roots = SchemaRoots {
    query: root_def(model, RootOperation::Query).map(|d| model.def(d).name().to_string()),
    mutation: root_def(model, RootOperation::Mutation).map(|d| model.def(d).name().to_string()),
    subscription: root_def(model, RootOperation::Subscription)
      .map(|d| model.def(d).name().to_string()),
  };

  let mut types = Vec::new();
  let mut directives = Vec::new();

  let loc_in_schema = |loc: tokora::diagnostic::Location| -> (Option<u32>, Option<u32>) {
    if !schema_id.is_some_and(|id| id.get() == loc.source()) {
      return (None, None);
    }
    let Some(span) = loc.span() else {
      return (None, None);
    };
    let u16_off = schema_index.byte_to_utf16(schema_source, span.start());
    let (line, _) = schema_index.line_col(u16_off);
    (Some(line), Some(u16_off))
  };

  for def_id in model.defs() {
    let def = model.def(def_id);
    if def.origin() == Origin::Compat {
      continue;
    }

    if def.kind() == DefKind::Directive {
      let show_builtin = matches!(
        def.name(),
        "skip" | "include" | "deprecated" | "specifiedBy" | "oneOf"
      );
      if def.origin() != Origin::User && !show_builtin {
        continue;
      }
      let arguments = def
        .arguments()
        .into_iter()
        .map(|arg_id| doc_arg(model, arg_id))
        .collect();
      directives.push(DocDirective {
        name: def.name().to_string(),
        description: def.description().map(|d| d.text().to_string()),
        repeatable: def.is_repeatable(),
        locations: def
          .locations()
          .iter()
          .map(|loc| format!("{loc:?}"))
          .collect(),
        arguments,
      });
      continue;
    }

    if def.origin() != Origin::User {
      continue;
    }
    if matches!(def.kind(), DefKind::Operation | DefKind::Fragment) {
      continue;
    }

    let (deprecated, deprecation_reason) = deprecation_of(model, def.applications());
    let (line, offset_utf16) = loc_in_schema(def.location());

    let fields = def
      .fields()
      .into_iter()
      .map(|field_id| {
        let field = model.member(field_id);
        let (f_dep, f_reason) = deprecation_of(model, field.applications());
        let (f_line, f_off) = loc_in_schema(field.location());
        let arguments = field
          .arguments()
          .into_iter()
          .map(|arg_id| doc_arg(model, arg_id))
          .collect();
        DocField {
          name: field.name().to_string(),
          type_str: field
            .ty()
            .map(|te| format_type_expr(model, te))
            .unwrap_or_default(),
          named_type: field.ty().and_then(|te| primary_named_type(model, te)),
          default_value: field.default().map(|v| format_value(model, v)),
          description: field.description().map(|d| d.text().to_string()),
          deprecated: f_dep,
          deprecation_reason: f_reason,
          arguments,
          line: f_line,
          offset_utf16: f_off,
        }
      })
      .collect();

    let input_fields = def
      .input_fields()
      .into_iter()
      .map(|id| doc_arg(model, id))
      .collect();

    let enum_values = def
      .enum_values()
      .into_iter()
      .map(|id| {
        let ev = model.member(id);
        let (e_dep, e_reason) = deprecation_of(model, ev.applications());
        DocEnumValue {
          name: ev.name().to_string(),
          description: ev.description().map(|d| d.text().to_string()),
          deprecated: e_dep,
          deprecation_reason: e_reason,
        }
      })
      .collect();

    types.push(DocType {
      name: def.name().to_string(),
      kind: def_kind_label(def.kind()).to_string(),
      type_params: def.type_params().map(|p| p.name().to_string()).collect(),
      description: def.description().map(|d| d.text().to_string()),
      deprecated,
      deprecation_reason,
      implements: def
        .implements()
        .iter()
        .map(|&te| format_type_expr(model, te))
        .collect(),
      union_members: def
        .union_members()
        .iter()
        .map(|&te| format_type_expr(model, te))
        .collect(),
      aliased: def.aliased().map(|te| format_type_expr(model, te)),
      fields,
      input_fields,
      enum_values,
      line,
      offset_utf16,
    });
  }

  SchemaDocs {
    roots,
    types,
    directives,
  }
}

fn doc_arg(model: &Model, member_id: morandi_compiler::graphqlx::MemberId) -> DocArg {
  let m = model.member(member_id);
  let (deprecated, deprecation_reason) = deprecation_of(model, m.applications());
  DocArg {
    name: m.name().to_string(),
    type_str: m
      .ty()
      .map(|te| format_type_expr(model, te))
      .unwrap_or_default(),
    named_type: m.ty().and_then(|te| primary_named_type(model, te)),
    default_value: m.default().map(|v| format_value(model, v)),
    description: m.description().map(|d| d.text().to_string()),
    deprecated,
    deprecation_reason,
  }
}
