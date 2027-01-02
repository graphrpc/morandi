//! Cursor-aware GraphQLx completion backed by `morandi_compiler::graphqlx::Model` and the
//! lossless CST token stream so completions work even while a document is incomplete.

use std::collections::{BTreeMap, BTreeSet};

use morandi_compiler::graphqlx::{
  DefId, DefKind, DirectiveLocation, Model, Origin, RootOperation, TyId, TyKind,
};
use morandi_parser::graphqlx::{kinds::SyntaxKind, lossless::SyntaxNode};
use serde::Serialize;

use crate::{
  format::{
    def_kind_label, deprecation_of, format_ty, format_ty_substituted, format_type_expr, root_def,
    unwrap_named_ty,
  },
  utf16::Utf16Index,
  workspace::Pane,
};

/// Category of a completion item for editor iconography and sorting.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CompletionKind {
  /// A field on an object or interface type.
  Field,
  /// A field or directive argument name.
  Argument,
  /// A named GraphQLx type (object, interface, union, enum, input, scalar, alias).
  Type,
  /// An enum value.
  EnumValue,
  /// An operation variable (`$name`).
  Variable,
  /// A directive (`@name`).
  Directive,
  /// A named fragment (`...Frag`).
  Fragment,
  /// An input object field name.
  InputField,
  /// A contextual keyword (`on`, `true`, `false`, `null`, ...).
  Keyword,
}

/// One completion candidate returned for a cursor position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompletionItem {
  label: String,
  kind: CompletionKind,
  #[serde(skip_serializing_if = "Option::is_none")]
  detail: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  documentation: Option<String>,
  deprecated: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  deprecation_reason: Option<String>,
  insert_text: String,
}

impl CompletionItem {
  /// Display label shown in the completion menu.
  #[inline]
  pub fn label(&self) -> &str {
    &self.label
  }

  /// Kind of symbol suggested.
  #[inline]
  pub const fn kind(&self) -> CompletionKind {
    self.kind
  }

  /// Short type signature or secondary detail.
  #[inline]
  pub fn detail(&self) -> Option<&str> {
    self.detail.as_deref()
  }

  /// Optional description from the schema.
  #[inline]
  pub fn documentation(&self) -> Option<&str> {
    self.documentation.as_deref()
  }

  /// Whether the candidate is marked `@deprecated`.
  #[inline]
  pub const fn deprecated(&self) -> bool {
    self.deprecated
  }

  /// Text inserted when accepting the item.
  #[inline]
  pub fn insert_text(&self) -> &str {
    &self.insert_text
  }
}

/// Completion response with the UTF-16 replacement range for the partial word under the cursor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompletionList {
  replace_start_utf16: u32,
  replace_end_utf16: u32,
  items: Vec<CompletionItem>,
}

impl CompletionList {
  /// Inclusive UTF-16 start offset replaced when accepting an item.
  #[inline]
  pub const fn replace_start_utf16(&self) -> u32 {
    self.replace_start_utf16
  }

  /// Exclusive UTF-16 end offset replaced when accepting an item.
  #[inline]
  pub const fn replace_end_utf16(&self) -> u32 {
    self.replace_end_utf16
  }

  /// Ordered completion items matching the cursor prefix.
  #[inline]
  pub fn items(&self) -> &[CompletionItem] {
    &self.items
  }

  /// Serializes the completion list as compact JSON.
  pub fn to_json(&self) -> String {
    serde_json::to_string(self).unwrap_or_else(|_| {
      String::from("{\"replace_start_utf16\":0,\"replace_end_utf16\":0,\"items\":[]}")
    })
  }
}

#[derive(Clone, Debug)]
struct Tok {
  kind: SyntaxKind,
  text: String,
}

#[derive(Clone, Debug)]
enum ScopeKind {
  /// Top-level or nested selection set on `(def_id, concrete_type_args)`.
  SelectionSet {
    def: Option<DefId>,
    type_args: Vec<TyId>,
  },
  /// Variable declarations header `query Q($a: Int, ...)`.
  VarDefs,
  /// Argument list of a field or directive.
  ArgList {
    owner_def: Option<DefId>,
    owner_args: Vec<TyId>,
    field_name: Option<String>,
    directive_name: Option<String>,
    used_args: BTreeSet<String>,
    current_arg: Option<String>,
    expecting_value: bool,
  },
  /// Input object literal `{ field: val }` inside an argument value.
  InputObject {
    input_def: Option<DefId>,
    used_fields: BTreeSet<String>,
    current_field: Option<String>,
    expecting_value: bool,
  },
}

/// Computes cursor completions for `pane` at `utf16_offset`.
pub(crate) fn complete_at(
  model: &Model,
  pane: Pane,
  source: &str,
  index: &Utf16Index,
  tree: Option<&SyntaxNode>,
  utf16_offset: u32,
) -> CompletionList {
  let cursor_byte = index.utf16_to_byte(source, utf16_offset);
  let (replace_start_byte, prefix) = extract_prefix(source, cursor_byte);
  let replace_start_utf16 = index.byte_to_utf16(source, replace_start_byte);
  let replace_end_utf16 = index.byte_to_utf16(source, cursor_byte);

  let tokens = collect_non_trivia_tokens(tree, replace_start_byte);
  let mut items = match pane {
    Pane::Document => complete_document(model, &tokens, &prefix),
    Pane::Schema => complete_schema(model, &tokens, &prefix),
  };

  let prefix_lower = prefix.to_ascii_lowercase();
  if !prefix_lower.is_empty() {
    items.retain(|item| item.label.to_ascii_lowercase().starts_with(&prefix_lower));
  }

  // Stable order: non-deprecated first, then alphabetical by label.
  items.sort_by(|a, b| {
    a.deprecated
      .cmp(&b.deprecated)
      .then_with(|| a.label.cmp(&b.label))
  });
  items.dedup_by(|a, b| a.label == b.label && a.kind == b.kind);

  CompletionList {
    replace_start_utf16,
    replace_end_utf16,
    items,
  }
}

fn extract_prefix(source: &str, cursor_byte: usize) -> (usize, String) {
  let bytes = source.as_bytes();
  let mut start = cursor_byte.min(bytes.len());
  while start > 0 {
    let b = bytes[start - 1];
    if b.is_ascii_alphanumeric() || b == b'_' {
      start -= 1;
    } else {
      break;
    }
  }
  (
    start,
    source[start..cursor_byte.min(source.len())].to_string(),
  )
}

fn is_trivia_kind(kind: SyntaxKind) -> bool {
  matches!(
    kind,
    SyntaxKind::Space
      | SyntaxKind::Tab
      | SyntaxKind::Newline
      | SyntaxKind::Comma
      | SyntaxKind::Comment
      | SyntaxKind::Bom
  )
}

fn collect_non_trivia_tokens(tree: Option<&SyntaxNode>, limit_byte: usize) -> Vec<Tok> {
  let Some(root) = tree else {
    return Vec::new();
  };
  let mut out = Vec::new();
  for elem in root.descendants_with_tokens() {
    if let rowan::NodeOrToken::Token(tok) = elem {
      let kind = tok.kind();
      if is_trivia_kind(kind) {
        continue;
      }
      let start: usize = tok.text_range().start().into();
      let end: usize = tok.text_range().end().into();
      if start >= limit_byte {
        break;
      }
      // If a token crosses `limit_byte`, stop before it because it is the partial prefix being typed.
      if end > limit_byte {
        break;
      }
      out.push(Tok {
        kind,
        text: tok.text().to_string(),
      });
    }
  }
  out
}

fn complete_document(model: &Model, tokens: &[Tok], _prefix: &str) -> Vec<CompletionItem> {
  let mut scopes: Vec<ScopeKind> = Vec::new();
  let mut declared_vars: BTreeMap<String, String> = BTreeMap::new();
  let mut pending_op: Option<RootOperation> = None;
  let mut pending_header_is_fragment = false;
  let mut pending_condition_type: Option<String> = None;
  let mut last_field_name: Option<String> = None;
  let mut last_directive_name: Option<String> = None;
  let mut in_type_annotation = false;
  let mut after_on = false;
  let mut i = 0usize;

  while i < tokens.len() {
    let tok = &tokens[i];
    match tok.kind {
      SyntaxKind::Name => {
        if scopes.is_empty() {
          match tok.text.as_str() {
            "query" => {
              declared_vars.clear();
              pending_op = Some(RootOperation::Query);
              pending_header_is_fragment = false;
              pending_condition_type = None;
            }
            "mutation" => {
              declared_vars.clear();
              pending_op = Some(RootOperation::Mutation);
              pending_header_is_fragment = false;
              pending_condition_type = None;
            }
            "subscription" => {
              declared_vars.clear();
              pending_op = Some(RootOperation::Subscription);
              pending_header_is_fragment = false;
              pending_condition_type = None;
            }
            "fragment" => {
              declared_vars.clear();
              pending_op = None;
              pending_header_is_fragment = true;
              pending_condition_type = None;
            }
            "on" if pending_header_is_fragment => {
              after_on = true;
            }
            name if after_on => {
              pending_condition_type = Some(name.to_string());
              after_on = false;
            }
            _ => {}
          }
        } else {
          // Track `@directive`, `... on Type`, field names, variable declarations, arg names.
          let prev = i.checked_sub(1).and_then(|p| tokens.get(p));
          if prev.is_some_and(|p| p.kind == SyntaxKind::At) {
            last_directive_name = Some(tok.text.clone());
          } else if tok.text == "on" && prev.is_some_and(|p| p.kind == SyntaxKind::Spread) {
            after_on = true;
          } else if after_on {
            pending_condition_type = Some(tok.text.clone());
            after_on = false;
          } else {
            match scopes.last_mut() {
              Some(ScopeKind::VarDefs) => {
                if prev.is_some_and(|p| p.kind == SyntaxKind::Dollar) {
                  let var_name = tok.text.clone();
                  let ty_text = capture_var_type_text(tokens, i + 1);
                  declared_vars.insert(var_name, ty_text);
                }
                if prev.is_some_and(|p| p.kind == SyntaxKind::Colon) {
                  in_type_annotation = true;
                }
              }
              Some(ScopeKind::SelectionSet { .. }) => {
                let next_is_colon = tokens
                  .get(i + 1)
                  .is_some_and(|n| n.kind == SyntaxKind::Colon);
                if !next_is_colon && prev.is_none_or(|p| p.kind != SyntaxKind::Spread) {
                  last_field_name = Some(tok.text.clone());
                  last_directive_name = None;
                }
              }
              Some(ScopeKind::ArgList {
                used_args,
                current_arg,
                expecting_value,
                ..
              }) => {
                let next_is_colon = tokens
                  .get(i + 1)
                  .is_some_and(|n| n.kind == SyntaxKind::Colon);
                if next_is_colon {
                  used_args.insert(tok.text.clone());
                  *current_arg = Some(tok.text.clone());
                  *expecting_value = false;
                } else if *expecting_value {
                  // Value token finished unless followed by `::` (qualified enum path).
                  let next_is_path = tokens
                    .get(i + 1)
                    .is_some_and(|n| n.kind == SyntaxKind::PathSeparator);
                  if !next_is_path {
                    *expecting_value = false;
                  }
                }
              }
              Some(ScopeKind::InputObject {
                used_fields,
                current_field,
                expecting_value,
                ..
              }) => {
                let next_is_colon = tokens
                  .get(i + 1)
                  .is_some_and(|n| n.kind == SyntaxKind::Colon);
                if next_is_colon {
                  used_fields.insert(tok.text.clone());
                  *current_field = Some(tok.text.clone());
                  *expecting_value = false;
                } else if *expecting_value {
                  let next_is_path = tokens
                    .get(i + 1)
                    .is_some_and(|n| n.kind == SyntaxKind::PathSeparator);
                  if !next_is_path {
                    *expecting_value = false;
                  }
                }
              }
              _ => {}
            }
          }
        }
      }
      SyntaxKind::Colon => {
        if let Some(top) = scopes.last_mut() {
          match top {
            ScopeKind::VarDefs => in_type_annotation = true,
            ScopeKind::ArgList {
              expecting_value, ..
            }
            | ScopeKind::InputObject {
              expecting_value, ..
            } => *expecting_value = true,
            _ => {}
          }
        }
      }
      SyntaxKind::Dollar => {
        if matches!(scopes.last(), Some(ScopeKind::VarDefs)) {
          in_type_annotation = false;
        }
      }
      SyntaxKind::LParen => {
        if scopes.is_empty() {
          scopes.push(ScopeKind::VarDefs);
          in_type_annotation = false;
        } else if let Some(ScopeKind::SelectionSet { def, type_args }) = scopes.last() {
          scopes.push(ScopeKind::ArgList {
            owner_def: *def,
            owner_args: type_args.clone(),
            field_name: if last_directive_name.is_none() {
              last_field_name.clone()
            } else {
              None
            },
            directive_name: last_directive_name.clone(),
            used_args: BTreeSet::new(),
            current_arg: None,
            expecting_value: false,
          });
        } else {
          scopes.push(ScopeKind::ArgList {
            owner_def: None,
            owner_args: Vec::new(),
            field_name: None,
            directive_name: last_directive_name.clone(),
            used_args: BTreeSet::new(),
            current_arg: None,
            expecting_value: false,
          });
        }
      }
      SyntaxKind::RParen => {
        if matches!(
          scopes.last(),
          Some(ScopeKind::VarDefs | ScopeKind::ArgList { .. })
        ) {
          scopes.pop();
        }
        in_type_annotation = false;
        last_directive_name = None;
      }
      SyntaxKind::LBrace => {
        if scopes.is_empty() {
          let def = if let Some(cond_name) = pending_condition_type.take() {
            find_def_by_name(model, &cond_name)
          } else {
            let op = pending_op.unwrap_or(RootOperation::Query);
            root_def(model, op)
          };
          scopes.push(ScopeKind::SelectionSet {
            def,
            type_args: Vec::new(),
          });
          last_field_name = None;
          last_directive_name = None;
          after_on = false;
        } else if let Some(ScopeKind::ArgList {
          owner_def,
          owner_args,
          field_name,
          directive_name,
          current_arg,
          expecting_value,
          ..
        }) = scopes.last()
        {
          let input_def = if *expecting_value {
            expected_arg_type(
              model,
              *owner_def,
              owner_args,
              field_name.as_deref(),
              directive_name.as_deref(),
              current_arg.as_deref(),
            )
            .and_then(|(ty_id, o_def, o_args)| unwrap_named_ty(model, ty_id, o_def, &o_args))
            .map(|(d, _)| d)
            .filter(|&d| model.def(d).kind() == DefKind::InputObject)
          } else {
            None
          };
          scopes.push(ScopeKind::InputObject {
            input_def,
            used_fields: BTreeSet::new(),
            current_field: None,
            expecting_value: false,
          });
        } else if let Some(ScopeKind::InputObject {
          input_def,
          current_field,
          expecting_value,
          ..
        }) = scopes.last()
        {
          let nested_def = if *expecting_value {
            (*input_def)
              .and_then(|d| find_input_field_ty(model, d, current_field.as_deref()?))
              .and_then(|ty_id| unwrap_named_ty(model, ty_id, *input_def, &[]))
              .map(|(d, _)| d)
              .filter(|&d| model.def(d).kind() == DefKind::InputObject)
          } else {
            None
          };
          scopes.push(ScopeKind::InputObject {
            input_def: nested_def,
            used_fields: BTreeSet::new(),
            current_field: None,
            expecting_value: false,
          });
        } else if let Some(ScopeKind::SelectionSet { def, type_args }) = scopes.last() {
          let next_scope = if let Some(cond_name) = pending_condition_type.take() {
            (find_def_by_name(model, &cond_name), Vec::new())
          } else if let (Some(parent_def), Some(fname)) = (*def, last_field_name.as_deref()) {
            resolve_field_target(model, parent_def, type_args, fname).unwrap_or((None, Vec::new()))
          } else {
            (None, Vec::new())
          };
          scopes.push(ScopeKind::SelectionSet {
            def: next_scope.0,
            type_args: next_scope.1,
          });
          last_field_name = None;
          last_directive_name = None;
          after_on = false;
        }
      }
      SyntaxKind::RBrace => {
        if matches!(
          scopes.last(),
          Some(ScopeKind::SelectionSet { .. } | ScopeKind::InputObject { .. })
        ) {
          scopes.pop();
        }
        if let Some(ScopeKind::ArgList {
          expecting_value, ..
        }) = scopes.last_mut()
        {
          *expecting_value = false;
        }
        last_field_name = None;
        last_directive_name = None;
      }
      SyntaxKind::Int
      | SyntaxKind::Float
      | SyntaxKind::InlineString
      | SyntaxKind::BlockString
      | SyntaxKind::Char => {
        if let Some(
          ScopeKind::ArgList {
            expecting_value, ..
          }
          | ScopeKind::InputObject {
            expecting_value, ..
          },
        ) = scopes.last_mut()
        {
          *expecting_value = false;
        }
      }
      _ => {}
    }
    i += 1;
  }

  let prev_tok = tokens.last();

  // 1. After `@` -> directives applicable to the enclosing location.
  if prev_tok.is_some_and(|t| t.kind == SyntaxKind::At) {
    let location = infer_directive_location(&scopes, pending_op, pending_header_is_fragment);
    return suggest_directives(model, location);
  }

  // 2. After `$` inside argument or input value -> operation variables.
  if prev_tok.is_some_and(|t| t.kind == SyntaxKind::Dollar)
    && !matches!(scopes.last(), Some(ScopeKind::VarDefs))
  {
    return suggest_variables(&declared_vars, false);
  }

  // 3. After `...` -> `on` + compatible named fragments.
  if prev_tok.is_some_and(|t| t.kind == SyntaxKind::Spread) {
    let enclosing = match scopes.last() {
      Some(ScopeKind::SelectionSet { def, .. }) => *def,
      _ => None,
    };
    return suggest_fragments_and_on(model, enclosing);
  }

  // 4. After `on` (inline fragment or fragment definition type condition) -> composite types.
  if after_on || prev_tok.is_some_and(|t| t.kind == SyntaxKind::Name && t.text == "on") {
    return suggest_types(model, TypeFilter::Composite);
  }

  // 5. After `EnumName::` -> enum values of `EnumName`.
  if prev_tok.is_some_and(|t| t.kind == SyntaxKind::PathSeparator)
    && let Some(enum_tok) = tokens.len().checked_sub(2).and_then(|idx| tokens.get(idx))
    && let Some(def_id) = find_def_by_name(model, &enum_tok.text)
    && model.def(def_id).kind() == DefKind::Enum
  {
    return suggest_enum_values(model, def_id);
  }

  // 6. Dispatch by innermost open scope.
  match scopes.last() {
    Some(ScopeKind::VarDefs) => {
      if in_type_annotation
        || prev_tok.is_some_and(|t| {
          matches!(
            t.kind,
            SyntaxKind::Colon | SyntaxKind::LBracket | SyntaxKind::LAngle
          )
        })
      {
        suggest_types(model, TypeFilter::Input)
      } else {
        Vec::new()
      }
    }
    Some(ScopeKind::ArgList {
      owner_def,
      owner_args,
      field_name,
      directive_name,
      used_args,
      current_arg,
      expecting_value,
    }) => {
      if *expecting_value {
        let expected = expected_arg_type(
          model,
          *owner_def,
          owner_args,
          field_name.as_deref(),
          directive_name.as_deref(),
          current_arg.as_deref(),
        );
        suggest_values_for_type(model, expected, &declared_vars)
      } else {
        suggest_arguments(
          model,
          *owner_def,
          owner_args,
          field_name.as_deref(),
          directive_name.as_deref(),
          used_args,
        )
      }
    }
    Some(ScopeKind::InputObject {
      input_def,
      used_fields,
      current_field,
      expecting_value,
    }) => {
      if *expecting_value {
        let expected = (*input_def)
          .and_then(|d| find_input_field_ty(model, d, current_field.as_deref()?))
          .map(|ty| (ty, *input_def, Vec::new()));
        suggest_values_for_type(model, expected, &declared_vars)
      } else if let Some(def_id) = *input_def {
        suggest_input_fields(model, def_id, used_fields)
      } else {
        Vec::new()
      }
    }
    Some(ScopeKind::SelectionSet { def, type_args }) => {
      if let Some(def_id) = *def {
        suggest_fields(model, def_id, type_args)
      } else {
        Vec::new()
      }
    }
    None => {
      // Top-level document keywords.
      ["query", "mutation", "subscription", "fragment"]
        .into_iter()
        .map(|kw| keyword_item(kw, &format!("{kw} ")))
        .collect()
    }
  }
}

fn complete_schema(model: &Model, tokens: &[Tok], _prefix: &str) -> Vec<CompletionItem> {
  let prev = tokens.last();
  if prev.is_some_and(|t| t.kind == SyntaxKind::At) {
    return suggest_directives(model, Some(DirectiveLocation::FieldDefinition));
  }
  if prev.is_some_and(|t| {
    matches!(
      t.kind,
      SyntaxKind::Colon | SyntaxKind::LBracket | SyntaxKind::LAngle | SyntaxKind::Pipe
    )
  }) {
    return suggest_types(model, TypeFilter::All);
  }
  if prev.is_some_and(|t| t.kind == SyntaxKind::Name && t.text == "implements") {
    return suggest_types(model, TypeFilter::Interface);
  }
  if prev.is_some_and(|t| t.kind == SyntaxKind::PathSeparator)
    && let Some(enum_tok) = tokens.len().checked_sub(2).and_then(|idx| tokens.get(idx))
    && let Some(def_id) = find_def_by_name(model, &enum_tok.text)
    && model.def(def_id).kind() == DefKind::Enum
  {
    return suggest_enum_values(model, def_id);
  }

  let mut depth = 0usize;
  for tok in tokens {
    match tok.kind {
      SyntaxKind::LBrace => depth += 1,
      SyntaxKind::RBrace => depth = depth.saturating_sub(1),
      _ => {}
    }
  }
  if depth == 0 {
    [
      "type",
      "interface",
      "union",
      "enum",
      "input",
      "scalar",
      "schema",
      "directive",
      "extend",
    ]
    .into_iter()
    .map(|kw| keyword_item(kw, &format!("{kw} ")))
    .collect()
  } else {
    Vec::new()
  }
}

fn capture_var_type_text(tokens: &[Tok], mut idx: usize) -> String {
  if tokens.get(idx).is_none_or(|t| t.kind != SyntaxKind::Colon) {
    return String::new();
  }
  idx += 1;
  let mut out = String::new();
  while let Some(tok) = tokens.get(idx) {
    if matches!(
      tok.kind,
      SyntaxKind::Dollar | SyntaxKind::RParen | SyntaxKind::Equal | SyntaxKind::At
    ) {
      break;
    }
    out.push_str(&tok.text);
    idx += 1;
  }
  out
}

fn find_def_by_name(model: &Model, name: &str) -> Option<DefId> {
  // Prefer user-defined definitions in the root package over built-ins of the same name.
  let mut fallback = None;
  for def_id in model.defs() {
    let def = model.def(def_id);
    if def.name() == name && !matches!(def.kind(), DefKind::Operation | DefKind::Directive) {
      if def.origin() == Origin::User {
        return Some(def_id);
      }
      if fallback.is_none() {
        fallback = Some(def_id);
      }
    }
  }
  fallback
}

fn find_directive_by_name(model: &Model, name: &str) -> Option<DefId> {
  for def_id in model.defs() {
    let def = model.def(def_id);
    if def.kind() == DefKind::Directive && def.name() == name {
      return Some(def_id);
    }
  }
  None
}

fn resolve_field_target(
  model: &Model,
  parent_def: DefId,
  parent_args: &[TyId],
  field_name: &str,
) -> Option<(Option<DefId>, Vec<TyId>)> {
  let def = model.def(parent_def);
  for field_id in def.fields() {
    let field = model.member(field_id);
    if field.name() == field_name {
      let ty_id = model.type_expr(field.ty()?).ty();
      let (target_def, target_args) = unwrap_named_ty(model, ty_id, Some(parent_def), parent_args)?;
      return Some((Some(target_def), target_args));
    }
  }
  None
}

fn expected_arg_type(
  model: &Model,
  owner_def: Option<DefId>,
  owner_args: &[TyId],
  field_name: Option<&str>,
  directive_name: Option<&str>,
  arg_name: Option<&str>,
) -> Option<(TyId, Option<DefId>, Vec<TyId>)> {
  let arg_name = arg_name?;
  if let Some(dir_name) = directive_name {
    let dir_def = find_directive_by_name(model, dir_name)?;
    for arg_id in model.def(dir_def).arguments() {
      let a = model.member(arg_id);
      if a.name() == arg_name {
        return Some((model.type_expr(a.ty()?).ty(), Some(dir_def), Vec::new()));
      }
    }
    return None;
  }
  let def_id = owner_def?;
  let field_name = field_name?;
  for field_id in model.def(def_id).fields() {
    let field = model.member(field_id);
    if field.name() == field_name {
      for arg_id in field.arguments() {
        let a = model.member(arg_id);
        if a.name() == arg_name {
          return Some((
            model.type_expr(a.ty()?).ty(),
            Some(def_id),
            owner_args.to_vec(),
          ));
        }
      }
    }
  }
  None
}

fn find_input_field_ty(model: &Model, input_def: DefId, field_name: &str) -> Option<TyId> {
  for fid in model.def(input_def).input_fields() {
    let f = model.member(fid);
    if f.name() == field_name {
      return Some(model.type_expr(f.ty()?).ty());
    }
  }
  None
}

fn suggest_fields(model: &Model, def_id: DefId, type_args: &[TyId]) -> Vec<CompletionItem> {
  let def = model.def(def_id);
  let mut out = Vec::new();
  match def.kind() {
    DefKind::Object | DefKind::Interface => {
      for field_id in def.fields() {
        let field = model.member(field_id);
        let detail = field.ty().map(|te| {
          let ty_id = model.type_expr(te).ty();
          if type_args.is_empty() {
            format_type_expr(model, te)
          } else {
            format_ty_substituted(model, ty_id, def_id, type_args)
          }
        });
        let (deprecated, deprecation_reason) = deprecation_of(model, field.applications());
        out.push(CompletionItem {
          label: field.name().to_string(),
          kind: CompletionKind::Field,
          detail,
          documentation: field.description().map(|d| d.text().to_string()),
          deprecated,
          deprecation_reason,
          insert_text: field.name().to_string(),
        });
      }
      out.push(CompletionItem {
        label: String::from("__typename"),
        kind: CompletionKind::Field,
        detail: Some(String::from("string!")),
        documentation: Some(String::from(
          "The name of the current object type at runtime.",
        )),
        deprecated: false,
        deprecation_reason: None,
        insert_text: String::from("__typename"),
      });
    }
    DefKind::Union => {
      out.push(CompletionItem {
        label: String::from("__typename"),
        kind: CompletionKind::Field,
        detail: Some(String::from("string!")),
        documentation: Some(String::from(
          "The name of the current object type at runtime.",
        )),
        deprecated: false,
        deprecation_reason: None,
        insert_text: String::from("__typename"),
      });
      for &member_expr in def.union_members() {
        let m_name = format_type_expr(model, member_expr);
        out.push(CompletionItem {
          label: format!("... on {m_name}"),
          kind: CompletionKind::Fragment,
          detail: Some(String::from("inline fragment")),
          documentation: None,
          deprecated: false,
          deprecation_reason: None,
          insert_text: format!("... on {m_name} {{\n  \n}}"),
        });
      }
    }
    _ => {}
  }
  out
}

fn suggest_arguments(
  model: &Model,
  owner_def: Option<DefId>,
  owner_args: &[TyId],
  field_name: Option<&str>,
  directive_name: Option<&str>,
  used_args: &BTreeSet<String>,
) -> Vec<CompletionItem> {
  let mut out = Vec::new();
  if let Some(dir_name) = directive_name {
    if let Some(dir_def) = find_directive_by_name(model, dir_name) {
      for arg_id in model.def(dir_def).arguments() {
        let a = model.member(arg_id);
        if used_args.contains(a.name()) {
          continue;
        }
        let (deprecated, deprecation_reason) = deprecation_of(model, a.applications());
        out.push(CompletionItem {
          label: a.name().to_string(),
          kind: CompletionKind::Argument,
          detail: a.ty().map(|te| format_type_expr(model, te)),
          documentation: a.description().map(|d| d.text().to_string()),
          deprecated,
          deprecation_reason,
          insert_text: format!("{}: ", a.name()),
        });
      }
    }
    return out;
  }

  let (Some(def_id), Some(fname)) = (owner_def, field_name) else {
    return out;
  };
  for field_id in model.def(def_id).fields() {
    let field = model.member(field_id);
    if field.name() == fname {
      for arg_id in field.arguments() {
        let a = model.member(arg_id);
        if used_args.contains(a.name()) {
          continue;
        }
        let detail = a.ty().map(|te| {
          if owner_args.is_empty() {
            format_type_expr(model, te)
          } else {
            format_ty_substituted(model, model.type_expr(te).ty(), def_id, owner_args)
          }
        });
        let (deprecated, deprecation_reason) = deprecation_of(model, a.applications());
        out.push(CompletionItem {
          label: a.name().to_string(),
          kind: CompletionKind::Argument,
          detail,
          documentation: a.description().map(|d| d.text().to_string()),
          deprecated,
          deprecation_reason,
          insert_text: format!("{}: ", a.name()),
        });
      }
    }
  }
  out
}

fn suggest_input_fields(
  model: &Model,
  input_def: DefId,
  used_fields: &BTreeSet<String>,
) -> Vec<CompletionItem> {
  let mut out = Vec::new();
  for fid in model.def(input_def).input_fields() {
    let f = model.member(fid);
    if used_fields.contains(f.name()) {
      continue;
    }
    let (deprecated, deprecation_reason) = deprecation_of(model, f.applications());
    out.push(CompletionItem {
      label: f.name().to_string(),
      kind: CompletionKind::InputField,
      detail: f.ty().map(|te| format_type_expr(model, te)),
      documentation: f.description().map(|d| d.text().to_string()),
      deprecated,
      deprecation_reason,
      insert_text: format!("{}: ", f.name()),
    });
  }
  out
}

fn suggest_enum_values(model: &Model, enum_def: DefId) -> Vec<CompletionItem> {
  let owner = model.def(enum_def);
  let mut out = Vec::new();
  for val_id in owner.enum_values() {
    let val = model.member(val_id);
    let (deprecated, deprecation_reason) = deprecation_of(model, val.applications());
    out.push(CompletionItem {
      label: val.name().to_string(),
      kind: CompletionKind::EnumValue,
      detail: Some(owner.name().to_string()),
      documentation: val.description().map(|d| d.text().to_string()),
      deprecated,
      deprecation_reason,
      insert_text: val.name().to_string(),
    });
  }
  out
}

fn suggest_values_for_type(
  model: &Model,
  expected: Option<(TyId, Option<DefId>, Vec<TyId>)>,
  declared_vars: &BTreeMap<String, String>,
) -> Vec<CompletionItem> {
  let mut out = Vec::new();
  if let Some((ty_id, owner_def, owner_args)) = expected {
    if let Some((def_id, _)) = unwrap_named_ty(model, ty_id, owner_def, &owner_args) {
      let def = model.def(def_id);
      if def.kind() == DefKind::Enum {
        out.extend(suggest_enum_values(model, def_id));
      } else if def.name() == "bool" || def.name() == "Boolean" {
        out.push(keyword_item("true", "true"));
        out.push(keyword_item("false", "false"));
      }
    }
    if !model.ty(ty_id).non_null() {
      out.push(keyword_item("null", "null"));
    }
  }
  out.extend(suggest_variables(declared_vars, true));
  out
}

fn suggest_variables(
  declared_vars: &BTreeMap<String, String>,
  include_dollar: bool,
) -> Vec<CompletionItem> {
  declared_vars
    .iter()
    .map(|(name, ty)| CompletionItem {
      label: format!("${name}"),
      kind: CompletionKind::Variable,
      detail: if ty.is_empty() {
        None
      } else {
        Some(ty.clone())
      },
      documentation: None,
      deprecated: false,
      deprecation_reason: None,
      insert_text: if include_dollar {
        format!("${name}")
      } else {
        name.clone()
      },
    })
    .collect()
}

#[derive(Copy, Clone)]
enum TypeFilter {
  All,
  Input,
  Composite,
  Interface,
}

fn suggest_types(model: &Model, filter: TypeFilter) -> Vec<CompletionItem> {
  let mut out = Vec::new();
  let mut seen = BTreeSet::new();

  for def_id in model.defs() {
    let def = model.def(def_id);
    if def.origin() == Origin::Compat {
      continue;
    }
    if matches!(
      def.kind(),
      DefKind::Operation | DefKind::Fragment | DefKind::Directive | DefKind::Constant
    ) {
      continue;
    }
    let matches_filter = match filter {
      TypeFilter::All => true,
      TypeFilter::Input => matches!(
        def.kind(),
        DefKind::InputObject | DefKind::Enum | DefKind::Scalar | DefKind::Alias
      ),
      TypeFilter::Composite => matches!(
        def.kind(),
        DefKind::Object | DefKind::Interface | DefKind::Union
      ),
      TypeFilter::Interface => def.kind() == DefKind::Interface,
    };
    if !matches_filter {
      continue;
    }
    if !seen.insert(def.name().to_string()) {
      continue;
    }
    let (deprecated, deprecation_reason) = deprecation_of(model, def.applications());
    out.push(CompletionItem {
      label: def.name().to_string(),
      kind: CompletionKind::Type,
      detail: Some(def_kind_label(def.kind()).to_string()),
      documentation: def.description().map(|d| d.text().to_string()),
      deprecated,
      deprecation_reason,
      insert_text: def.name().to_string(),
    });
  }

  // Standard GraphQLx primitive scalars not yet materialised in `model.defs()`.
  if matches!(filter, TypeFilter::All | TypeFilter::Input) {
    for prim in [
      "string", "Boolean", "i32", "i64", "u32", "u64", "f32", "f64", "Int", "Float", "String",
      "ID", "bytes", "char",
    ] {
      if seen.insert(prim.to_string()) {
        out.push(CompletionItem {
          label: prim.to_string(),
          kind: CompletionKind::Type,
          detail: Some(String::from("scalar")),
          documentation: None,
          deprecated: false,
          deprecation_reason: None,
          insert_text: prim.to_string(),
        });
      }
    }
  }

  out
}

fn infer_directive_location(
  scopes: &[ScopeKind],
  pending_op: Option<RootOperation>,
  pending_header_is_fragment: bool,
) -> Option<DirectiveLocation> {
  match scopes.last() {
    Some(ScopeKind::SelectionSet { .. }) => Some(DirectiveLocation::Field),
    Some(ScopeKind::VarDefs) => Some(DirectiveLocation::VariableDefinition),
    None => {
      if pending_header_is_fragment {
        Some(DirectiveLocation::FragmentDefinition)
      } else {
        match pending_op {
          Some(RootOperation::Mutation) => Some(DirectiveLocation::Mutation),
          Some(RootOperation::Subscription) => Some(DirectiveLocation::Subscription),
          _ => Some(DirectiveLocation::Query),
        }
      }
    }
    _ => None,
  }
}

fn suggest_directives(
  model: &Model,
  required_location: Option<DirectiveLocation>,
) -> Vec<CompletionItem> {
  let mut out = Vec::new();
  for def_id in model.defs() {
    let def = model.def(def_id);
    if def.kind() != DefKind::Directive {
      continue;
    }
    if let Some(loc) = required_location
      && !def.locations().is_empty()
      && !def.locations().contains(&loc)
    {
      continue;
    }
    let (deprecated, deprecation_reason) = deprecation_of(model, def.applications());
    let mut detail = format!("@{}", def.name());
    let args = def.arguments();
    if !args.is_empty() {
      detail.push('(');
      for (i, arg_id) in args.into_iter().enumerate() {
        if i > 0 {
          detail.push_str(", ");
        }
        let a = model.member(arg_id);
        detail.push_str(a.name());
        detail.push_str(": ");
        if let Some(te) = a.ty() {
          detail.push_str(&format_type_expr(model, te));
        }
      }
      detail.push(')');
    }
    out.push(CompletionItem {
      label: format!("@{}", def.name()),
      kind: CompletionKind::Directive,
      detail: Some(detail),
      documentation: def.description().map(|d| d.text().to_string()),
      deprecated,
      deprecation_reason,
      insert_text: def.name().to_string(),
    });
  }
  out
}

fn suggest_fragments_and_on(model: &Model, enclosing: Option<DefId>) -> Vec<CompletionItem> {
  let mut out = vec![keyword_item("on", "on ")];
  for def_id in model.defs() {
    let def = model.def(def_id);
    if def.kind() != DefKind::Fragment {
      continue;
    }
    let cond = def.condition().map(|te| format_type_expr(model, te));
    let compatible = match (enclosing, def.condition()) {
      (Some(enc_def), Some(cond_te)) => {
        let cond_ty = model.type_expr(cond_te).ty();
        match model.ty(cond_ty).kind() {
          TyKind::Named(named) => {
            named.def() == enc_def
              || model.def(enc_def).kind() == DefKind::Interface
              || model.def(enc_def).kind() == DefKind::Union
              || model.def(named.def()).kind() == DefKind::Interface
          }
          _ => true,
        }
      }
      _ => true,
    };
    if !compatible {
      continue;
    }
    out.push(CompletionItem {
      label: def.name().to_string(),
      kind: CompletionKind::Fragment,
      detail: cond.map(|c| format!("fragment on {c}")),
      documentation: def.description().map(|d| d.text().to_string()),
      deprecated: false,
      deprecation_reason: None,
      insert_text: def.name().to_string(),
    });
  }
  out
}

fn keyword_item(label: &str, insert_text: &str) -> CompletionItem {
  CompletionItem {
    label: label.to_string(),
    kind: CompletionKind::Keyword,
    detail: None,
    documentation: None,
    deprecated: false,
    deprecation_reason: None,
    insert_text: insert_text.to_string(),
  }
}

/// Ensures `format_ty` stays referenced for future type-detail enrichment without dead-code warnings.
#[allow(dead_code)]
fn _format_ty_ref(model: &Model, ty: TyId) -> String {
  format_ty(model, ty)
}
