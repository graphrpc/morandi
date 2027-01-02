//! Differential comparison between `morandi` and `graphql-js` v17.2.0, including an explicit
//! table of spec-open differences (each carrying its GraphQL September 2025 spec section).

use std::{collections::BTreeSet, fmt};

use crate::{
  model::{EngineOutcome, ErrorEntry, OpKind, PathSeg},
  ordered_json::OrderedJson,
};

/// A documented aspect that the GraphQL specification explicitly leaves open, so two conforming
/// implementations may legitimately differ on it.
///
/// Every difference tolerated by [`compare`] must be an explicit variant here carrying its GraphQL
/// specification section; nothing is ever silently ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpecOpenDifference {
  /// **§7.1.6 (*Errors*):** The specification does not mandate a deterministic ordering of the
  /// `errors` list when multiple errors are raised; we compare the exact multiset of error
  /// `path`s (and exact error count) rather than array index order.
  ErrorListOrder,
  /// **§7.1.6 (*Errors*):** Error `message` strings are descriptive text for developers and are
  /// not standardized by the specification; we compare error presence, count, and `path`s rather
  /// than literal wording.
  ErrorMessageText,
  /// **§5 (*Validation*) / §5.4.3 vs §5.6.1 & §5.6.4 vs §5.6.1:** Passing a literal `null` for a
  /// required non-null argument or required non-null input object field violates both the
  /// required-argument/required-field rules (§5.4.3 / §5.6.4) and `Values of Correct Type`
  /// (§5.6.1). `morandi` attributes literal `null` on required arguments/input fields to `5.4.3`
  /// / `5.6.4`, whereas `graphql-js` attributes it to `ValuesOfCorrectTypeRule` (`5.6.1`).
  NullLiteralRequiredRuleAttribution,
  /// **§5.5.1.2 / §5.8.2 (*Known Type Names* on variable definitions):** When a variable declares
  /// an unknown type name (e.g. `$v: UnknownType`), `graphql-js` reports `KnownTypeNamesRule`
  /// (`5.5.1.2/known-type`), whereas `morandi` checks variable type resolution under `5.8.2`
  /// (`VariablesAreInputTypes`).
  UnknownVariableTypeRuleAttribution,
  /// **§5 (*Validation* cascading on invalid documents):** When a document already has a primary
  /// validation error (for instance, an undefined fragment or unknown type), the specification
  /// does not mandate whether downstream rules emit secondary cascading errors on the same
  /// invalid document. We require BOTH engines to reject the document and share at least one
  /// exact violated rule (and we track exact-set matches vs superset cascades separately).
  InvalidDocumentSecondaryCascade,
  /// **§4.5.5 / §2.1.7 (*`__InputValue.defaultValue`* GraphQL whitespace):** `__InputValue.defaultValue`
  /// returns *"a GraphQL-formatted string representing the default value"*, and §2.1.7 defines
  /// whitespace outside string literals as ignored syntax. `morandi` prints object defaults as
  /// `{a: 1}` whereas `graphql-js` prints `{ a: 1 }`; we compare exact GraphQL token sequences
  /// (catching any value or syntax difference) and note whitespace-only differences here.
  IntrospectionDefaultValueWhitespace,
  /// **§6.2.1 / §6.4.3 / §6.4.4 (*Concurrent query/list execution under non-null bubbling*):**
  /// Query selection-set fields and list elements may execute in any order or concurrently, so
  /// when a non-null error nulls an enclosing object, list, or query root (`data: null`),
  /// whether sibling/child errors inside that already-nulled subtree were raised before
  /// cancellation depends on execution order (breadth-first Sans-I/O vs synchronous depth-first).
  /// We still require 100% exact `data`, 100% exact error paths for every error whose parent
  /// survives in `data`, 100% exact root-level mutation errors (§6.2.2), and at least one error
  /// from BOTH engines under every nulled ancestor that carries errors.
  NulledSubtreeErrorCancellation,
}

impl SpecOpenDifference {
  pub const ALL: &'static [Self] = &[
    Self::ErrorListOrder,
    Self::ErrorMessageText,
    Self::NullLiteralRequiredRuleAttribution,
    Self::UnknownVariableTypeRuleAttribution,
    Self::InvalidDocumentSecondaryCascade,
    Self::IntrospectionDefaultValueWhitespace,
    Self::NulledSubtreeErrorCancellation,
  ];

  pub const fn section(self) -> &'static str {
    match self {
      Self::ErrorListOrder => "§7.1.6",
      Self::ErrorMessageText => "§7.1.6",
      Self::NullLiteralRequiredRuleAttribution => "§5.4.3 / §5.6.4 / §5.6.1",
      Self::UnknownVariableTypeRuleAttribution => "§5.5.1.2 / §5.8.2",
      Self::InvalidDocumentSecondaryCascade => "§5",
      Self::IntrospectionDefaultValueWhitespace => "§4.5.5 / §2.1.7",
      Self::NulledSubtreeErrorCancellation => "§6.2.1 / §6.4.3 / §6.4.4",
    }
  }

  pub const fn name(self) -> &'static str {
    match self {
      Self::ErrorListOrder => "error-list-order",
      Self::ErrorMessageText => "error-message-text",
      Self::NullLiteralRequiredRuleAttribution => "null-literal-required-rule-attribution",
      Self::UnknownVariableTypeRuleAttribution => "unknown-variable-type-rule-attribution",
      Self::InvalidDocumentSecondaryCascade => "invalid-document-secondary-cascade",
      Self::IntrospectionDefaultValueWhitespace => "introspection-default-value-whitespace",
      Self::NulledSubtreeErrorCancellation => "nulled-subtree-error-cancellation",
    }
  }

  pub const fn summary(self) -> &'static str {
    match self {
      Self::ErrorListOrder => {
        "GraphQL §7.1.6 does not require a fixed order among entries in `errors`; compare exact error count and path multiset."
      }
      Self::ErrorMessageText => {
        "GraphQL §7.1.6 leaves human-readable `errors[i].message` wording implementation-defined."
      }
      Self::NullLiteralRequiredRuleAttribution => {
        "Literal `null` for a required non-null argument or input field violates both §5.4.3/§5.6.4 (morandi) and §5.6.1 ValuesOfCorrectType (graphql-js)."
      }
      Self::UnknownVariableTypeRuleAttribution => {
        "Unknown type name on a variable declaration is reported by graphql-js under KnownTypeNamesRule and by morandi under §5.8.2 VariablesAreInputTypes."
      }
      Self::InvalidDocumentSecondaryCascade => {
        "When an invalid document trips a primary §5 rule, §5 leaves secondary cascading diagnostics on other rules implementation-defined; both engines must agree the document is invalid and intersect on the violated rule."
      }
      Self::IntrospectionDefaultValueWhitespace => {
        "GraphQL §4.5.5 / §2.1.7 leaves non-semantic whitespace in `__InputValue.defaultValue` GraphQL text open (`{a: 1}` vs `{ a: 1 }`); exact token sequences are still compared."
      }
      Self::NulledSubtreeErrorCancellation => {
        "GraphQL §6.2.1 / §6.4.3 / §6.4.4 allows concurrent execution of query fields and list elements, so errors inside an already-nulled subtree depend on execution/cancellation order; surviving errors, root mutation errors (§6.2.2), and nulled-ancestor coverage remain exact."
      }
    }
  }
}

/// Classification of a real difference between `morandi` and `graphql-js` v17.2.0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mismatch {
  StageMismatch {
    morandi_stage: &'static str,
    js_stage: &'static str,
  },
  ValidationRuleMismatch {
    morandi_rules: Vec<String>,
    js_rules: Vec<String>,
  },
  DataPresenceMismatch {
    morandi_has_data: bool,
    js_has_data: bool,
  },
  DataMismatch {
    /// Human-readable description pinpointing key-order vs value divergence.
    detail: String,
    morandi_data: OrderedJson,
    js_data: OrderedJson,
  },
  ErrorPathMismatch {
    morandi_paths: Vec<Option<Vec<PathSeg>>>,
    js_paths: Vec<Option<Vec<PathSeg>>>,
  },
}

impl fmt::Display for Mismatch {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::StageMismatch {
        morandi_stage,
        js_stage,
      } => write!(
        f,
        "stage mismatch: morandi={morandi_stage} vs graphql-js={js_stage}"
      ),
      Self::ValidationRuleMismatch {
        morandi_rules,
        js_rules,
      } => write!(
        f,
        "validation rule mismatch: morandi={morandi_rules:?} vs graphql-js={js_rules:?}"
      ),
      Self::DataPresenceMismatch {
        morandi_has_data,
        js_has_data,
      } => write!(
        f,
        "`data` presence mismatch: morandi has_data={morandi_has_data} vs graphql-js has_data={js_has_data}"
      ),
      Self::DataMismatch {
        detail,
        morandi_data,
        js_data,
      } => write!(
        f,
        "`data` mismatch ({detail}):\n  morandi:    {morandi_data}\n  graphql-js: {js_data}"
      ),
      Self::ErrorPathMismatch {
        morandi_paths,
        js_paths,
      } => write!(
        f,
        "error paths mismatch:\n  morandi:    {morandi_paths:?}\n  graphql-js: {js_paths:?}"
      ),
    }
  }
}

/// Outcome of comparing `morandi` vs `graphql-js`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
  pub mismatch: Option<Mismatch>,
  pub spec_open_notes: Vec<SpecOpenDifference>,
}

fn stage_label(outcome: &EngineOutcome) -> &'static str {
  match outcome {
    EngineOutcome::SchemaError(_) => "schema_error",
    EngineOutcome::SyntaxError(_) => "syntax_error",
    EngineOutcome::ValidationError { .. } => "validation_error",
    EngineOutcome::Valid => "valid",
    EngineOutcome::Execution { .. } => "execution",
  }
}

/// Compares `morandi` and `graphql-js` outcomes strictly on validity, rule identity, ordered
/// `data`, and `errors` paths, recording any spec-open differences exercised.
pub fn compare(morandi: &EngineOutcome, js: &EngineOutcome) -> Comparison {
  compare_for_op(morandi, js, OpKind::Query)
}

/// Operation-aware comparison: enforces serial root error exactness on `OpKind::Mutation` (§6.2.2)
/// while allowing §6.2.1/§6.4.4 cancellation differences inside nulled query/list subtrees.
pub fn compare_for_op(morandi: &EngineOutcome, js: &EngineOutcome, op_kind: OpKind) -> Comparison {
  let mut notes = Vec::new();
  match (morandi, js) {
    (EngineOutcome::SchemaError(_), EngineOutcome::SchemaError(_))
    | (EngineOutcome::SyntaxError(_), EngineOutcome::SyntaxError(_))
    | (EngineOutcome::Valid, EngineOutcome::Valid) => Comparison {
      mismatch: None,
      spec_open_notes: notes,
    },
    (
      EngineOutcome::ValidationError { rules: m_rules, .. },
      EngineOutcome::ValidationError { rules: j_rules, .. },
    ) => {
      let m_set: BTreeSet<&str> = m_rules.iter().map(String::as_str).collect();
      let j_set: BTreeSet<&str> = j_rules.iter().map(String::as_str).collect();
      if m_set == j_set {
        return Comparison {
          mismatch: None,
          spec_open_notes: notes,
        };
      }
      let m_norm = normalize_rules(&m_set, &j_set, &mut notes);
      let j_norm = normalize_js_rules(&j_set, &m_set, &mut notes);
      if m_norm == j_norm {
        return Comparison {
          mismatch: None,
          spec_open_notes: notes,
        };
      }
      if m_norm.intersection(&j_norm).next().is_some() {
        notes.push(SpecOpenDifference::InvalidDocumentSecondaryCascade);
        return Comparison {
          mismatch: None,
          spec_open_notes: notes,
        };
      }
      Comparison {
        mismatch: Some(Mismatch::ValidationRuleMismatch {
          morandi_rules: m_rules.clone(),
          js_rules: j_rules.clone(),
        }),
        spec_open_notes: notes,
      }
    }
    (
      EngineOutcome::Execution {
        has_data: m_has,
        data: m_data,
        errors: m_errs,
      },
      EngineOutcome::Execution {
        has_data: j_has,
        data: j_data,
        errors: j_errs,
      },
    ) => {
      if m_has != j_has {
        return Comparison {
          mismatch: Some(Mismatch::DataPresenceMismatch {
            morandi_has_data: *m_has,
            js_has_data: *j_has,
          }),
          spec_open_notes: notes,
        };
      }
      if *m_has
        && let Some(detail) = diff_ordered_json_with_notes(m_data, j_data, "$", None, &mut notes)
      {
        return Comparison {
          mismatch: Some(Mismatch::DataMismatch {
            detail,
            morandi_data: m_data.clone(),
            js_data: j_data.clone(),
          }),
          spec_open_notes: notes,
        };
      }
      let m_raw_paths = extract_paths(m_errs);
      let j_raw_paths = extract_paths(j_errs);
      if !m_raw_paths.is_empty() || !j_raw_paths.is_empty() {
        notes.push(SpecOpenDifference::ErrorMessageText);
      }
      if m_raw_paths != j_raw_paths {
        let mut m_sorted = m_raw_paths.clone();
        let mut j_sorted = j_raw_paths.clone();
        m_sorted.sort();
        j_sorted.sort();
        if m_sorted == j_sorted {
          notes.push(SpecOpenDifference::ErrorListOrder);
        } else if *m_has
          && errors_match_modulo_nulled_subtrees(m_data, &m_sorted, &j_sorted, op_kind)
        {
          notes.push(SpecOpenDifference::NulledSubtreeErrorCancellation);
        } else {
          return Comparison {
            mismatch: Some(Mismatch::ErrorPathMismatch {
              morandi_paths: m_sorted,
              js_paths: j_sorted,
            }),
            spec_open_notes: notes,
          };
        }
      }
      Comparison {
        mismatch: None,
        spec_open_notes: notes,
      }
    }
    _ => Comparison {
      mismatch: Some(Mismatch::StageMismatch {
        morandi_stage: stage_label(morandi),
        js_stage: stage_label(js),
      }),
      spec_open_notes: notes,
    },
  }
}

fn normalize_rules<'a>(
  m: &BTreeSet<&'a str>,
  j: &BTreeSet<&'a str>,
  notes: &mut Vec<SpecOpenDifference>,
) -> BTreeSet<&'a str> {
  let mut out = BTreeSet::new();
  for &r in m {
    if (r == "5.4.3" || r == "5.6.4") && j.contains("5.6.1") && !j.contains(r) {
      notes.push(SpecOpenDifference::NullLiteralRequiredRuleAttribution);
      out.insert("5.6.1");
    } else if r == "5.8.2" && j.contains("5.5.1.2/known-type") && !j.contains("5.8.2") {
      notes.push(SpecOpenDifference::UnknownVariableTypeRuleAttribution);
      out.insert("5.5.1.2/known-type");
    } else if r == "5.5.1.2" && j.contains("5.5.1.2/known-type") {
      out.insert("5.5.1.2/known-type");
    } else {
      out.insert(r);
    }
  }
  out
}

fn normalize_js_rules<'a>(
  j: &BTreeSet<&'a str>,
  m: &BTreeSet<&'a str>,
  notes: &mut Vec<SpecOpenDifference>,
) -> BTreeSet<&'a str> {
  let mut out = BTreeSet::new();
  for &r in j {
    if r == "5.5.1.2/known-type" && m.contains("5.5.1.2") {
      out.insert("5.5.1.2/known-type");
    } else if r == "5.5.1.2/known-type" && m.contains("5.8.2") {
      if !notes.contains(&SpecOpenDifference::UnknownVariableTypeRuleAttribution) {
        notes.push(SpecOpenDifference::UnknownVariableTypeRuleAttribution);
      }
      out.insert("5.5.1.2/known-type");
    } else {
      out.insert(r);
    }
  }
  out
}

fn extract_paths(errors: &[ErrorEntry]) -> Vec<Option<Vec<PathSeg>>> {
  errors.iter().map(|e| e.path.clone()).collect()
}

/// Recursively compares two [`OrderedJson`] trees, returning a diagnostic string pinpointing the
/// first difference (explicitly distinguishing key-order vs value mismatch).
pub fn diff_ordered_json(a: &OrderedJson, b: &OrderedJson, path: &str) -> Option<String> {
  let mut notes = Vec::new();
  diff_ordered_json_with_notes(a, b, path, None, &mut notes)
}

fn diff_ordered_json_with_notes(
  a: &OrderedJson,
  b: &OrderedJson,
  path: &str,
  field_name: Option<&str>,
  notes: &mut Vec<SpecOpenDifference>,
) -> Option<String> {
  if a == b {
    return None;
  }
  match (a, b) {
    (OrderedJson::Str(sa), OrderedJson::Str(sb))
      if field_name == Some("defaultValue") && graphql_tokens_equal(sa, sb) =>
    {
      if !notes.contains(&SpecOpenDifference::IntrospectionDefaultValueWhitespace) {
        notes.push(SpecOpenDifference::IntrospectionDefaultValueWhitespace);
      }
      None
    }
    (OrderedJson::Object(ea), OrderedJson::Object(eb)) => {
      let keys_a: Vec<&str> = ea.iter().map(|(k, _)| k.as_str()).collect();
      let keys_b: Vec<&str> = eb.iter().map(|(k, _)| k.as_str()).collect();
      if keys_a != keys_b {
        let set_a: BTreeSet<&str> = keys_a.iter().copied().collect();
        let set_b: BTreeSet<&str> = keys_b.iter().copied().collect();
        if set_a == set_b {
          return Some(format!(
            "field order differs at {path}: morandi={keys_a:?} vs graphql-js={keys_b:?}"
          ));
        }
        return Some(format!(
          "object keys differ at {path}: morandi={keys_a:?} vs graphql-js={keys_b:?}"
        ));
      }
      for ((ka, va), (_, vb)) in ea.iter().zip(eb.iter()) {
        if let Some(d) =
          diff_ordered_json_with_notes(va, vb, &format!("{path}.{ka}"), Some(ka.as_str()), notes)
        {
          return Some(d);
        }
      }
      None
    }
    (OrderedJson::Array(aa), OrderedJson::Array(ab)) => {
      if aa.len() != ab.len() {
        return Some(format!(
          "array length differs at {path}: morandi={} vs graphql-js={}",
          aa.len(),
          ab.len()
        ));
      }
      for (i, (va, vb)) in aa.iter().zip(ab.iter()).enumerate() {
        if let Some(d) = diff_ordered_json_with_notes(va, vb, &format!("{path}[{i}]"), None, notes)
        {
          return Some(d);
        }
      }
      None
    }
    _ => Some(format!(
      "value differs at {path}: morandi={a} vs graphql-js={b}"
    )),
  }
}

/// Checks whether two GraphQL value strings contain identical non-whitespace tokens (respecting
/// quoted string literals byte-for-byte, ignoring only §2.1.7 whitespace outside strings).
fn graphql_tokens_equal(a: &str, b: &str) -> bool {
  strip_graphql_whitespace(a) == strip_graphql_whitespace(b)
}

fn strip_graphql_whitespace(src: &str) -> String {
  let mut out = String::with_capacity(src.len());
  let mut in_str = false;
  let mut escaped = false;
  for ch in src.chars() {
    if in_str {
      out.push(ch);
      if escaped {
        escaped = false;
      } else if ch == '\\' {
        escaped = true;
      } else if ch == '"' {
        in_str = false;
      }
    } else if ch == '"' {
      in_str = true;
      out.push(ch);
    } else if !matches!(ch, ' ' | '\t' | '\r' | '\n' | ',') {
      out.push(ch);
    }
  }
  out
}

/// Returns the shortest prefix of `path` that resolves to `OrderedJson::Null` strictly ABOVE the
/// error's own position (so a nullable field returning an error under a surviving parent returns
/// `None`, whereas an error beneath a bubbled-null object/list or nulled root returns
/// `Some(nulled_ancestor)`).
fn nulled_strict_ancestor(data: &OrderedJson, path: &[PathSeg]) -> Option<Vec<PathSeg>> {
  if matches!(data, OrderedJson::Null) {
    return Some(Vec::new());
  }
  let mut cur = data;
  for (i, seg) in path.iter().enumerate() {
    if i + 1 >= path.len() {
      break;
    }
    cur = match (cur, seg) {
      (OrderedJson::Object(entries), PathSeg::Field(name)) => {
        entries.iter().find(|(k, _)| k == name).map(|(_, v)| v)?
      }
      (OrderedJson::Array(items), PathSeg::Index(idx)) if *idx >= 0 => items.get(*idx as usize)?,
      _ => return None,
    };
    if matches!(cur, OrderedJson::Null) {
      return Some(path[..=i].to_vec());
    }
  }
  None
}

/// Verifies whether `m_paths` and `j_paths` agree strictly on:
/// 1. EVERY error whose parent survives in `data` (exact multiset match);
/// 2. EVERY root-level mutation error when `op_kind == OpKind::Mutation` (§6.2.2 serial order);
/// 3. For every nulled ancestor `P` carrying errors in either engine, BOTH engines emit at least
///    one error under `P`.
fn errors_match_modulo_nulled_subtrees(
  data: &OrderedJson,
  m_paths: &[Option<Vec<PathSeg>>],
  j_paths: &[Option<Vec<PathSeg>>],
  op_kind: OpKind,
) -> bool {
  let mut m_surviving: Vec<Option<Vec<PathSeg>>> = Vec::new();
  let mut j_surviving: Vec<Option<Vec<PathSeg>>> = Vec::new();
  let mut m_nulled_ancestors: BTreeSet<Vec<PathSeg>> = BTreeSet::new();
  let mut j_nulled_ancestors: BTreeSet<Vec<PathSeg>> = BTreeSet::new();

  for p in m_paths {
    match p {
      None => m_surviving.push(None),
      Some(segs) => match nulled_strict_ancestor(data, segs) {
        Some(anc) if !(op_kind == OpKind::Mutation && anc.is_empty()) => {
          m_nulled_ancestors.insert(anc);
        }
        _ => m_surviving.push(Some(segs.clone())),
      },
    }
  }
  for p in j_paths {
    match p {
      None => j_surviving.push(None),
      Some(segs) => match nulled_strict_ancestor(data, segs) {
        Some(anc) if !(op_kind == OpKind::Mutation && anc.is_empty()) => {
          j_nulled_ancestors.insert(anc);
        }
        _ => j_surviving.push(Some(segs.clone())),
      },
    }
  }

  m_surviving.sort();
  j_surviving.sort();
  m_surviving == j_surviving
    && !m_nulled_ancestors.is_empty()
    && m_nulled_ancestors == j_nulled_ancestors
}
