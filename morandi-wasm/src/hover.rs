//! Hover lookup backed directly by `morandi_compiler::graphqlx::Model`.

use morandi_compiler::graphqlx::{
  ApplicationId, DefId, DefKind, MemberId, Model, Resolution, SelectionKind, SourceId, TypeExprId,
  TypeExprKind, ValueKind,
};
use morandi_parser::graphqlx::{kinds::SyntaxKind, lossless::SyntaxNode};
use serde::Serialize;
use tokora::diagnostic::Location;

use crate::{
  format::{def_kind_label, deprecation_of, format_ty, format_type_expr, format_value},
  utf16::Utf16Index,
  workspace::Pane,
};

/// Hover card returned when the pointer stands over a symbol in the document or schema pane.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HoverInfo {
  title: String,
  type_str: String,
  kind: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  description: Option<String>,
  deprecated: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  deprecation_reason: Option<String>,
  start_utf16: u32,
  end_utf16: u32,
  #[serde(skip_serializing_if = "Option::is_none")]
  def_pane: Option<Pane>,
  #[serde(skip_serializing_if = "Option::is_none")]
  def_line: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  def_offset_utf16: Option<u32>,
}

impl HoverInfo {
  /// Short heading identifying the symbol under the cursor (for example `User.orders`).
  #[inline]
  pub fn title(&self) -> &str {
    &self.title
  }

  /// Resolved GraphQLx type string (for example `Page<Order>!`).
  #[inline]
  pub fn type_str(&self) -> &str {
    &self.type_str
  }

  /// Symbol category (`field`, `argument`, `variable`, `object`, `enum`, `directive`, ...).
  #[inline]
  pub fn kind(&self) -> &str {
    &self.kind
  }

  /// Optional documentation string from the schema.
  #[inline]
  pub fn description(&self) -> Option<&str> {
    self.description.as_deref()
  }

  /// Whether the symbol is marked `@deprecated`.
  #[inline]
  pub const fn deprecated(&self) -> bool {
    self.deprecated
  }

  /// Optional `@deprecated(reason: ...)` explanation.
  #[inline]
  pub fn deprecation_reason(&self) -> Option<&str> {
    self.deprecation_reason.as_deref()
  }

  /// Inclusive UTF-16 start offset of the hovered token span.
  #[inline]
  pub const fn start_utf16(&self) -> u32 {
    self.start_utf16
  }

  /// Exclusive UTF-16 end offset of the hovered token span.
  #[inline]
  pub const fn end_utf16(&self) -> u32 {
    self.end_utf16
  }

  /// Serializes the hover card as compact JSON.
  pub fn to_json(&self) -> String {
    serde_json::to_string(self).unwrap_or_else(|_| String::from("null"))
  }
}

pub(crate) struct HoverContext<'a> {
  pub(crate) model: &'a Model,
  pub(crate) schema_source: &'a str,
  pub(crate) document_source: &'a str,
  pub(crate) schema_index: &'a Utf16Index,
  pub(crate) document_index: &'a Utf16Index,
  pub(crate) schema_id: Option<SourceId>,
  pub(crate) document_id: Option<SourceId>,
  pub(crate) schema_tree: Option<&'a SyntaxNode>,
  pub(crate) document_tree: Option<&'a SyntaxNode>,
}

impl HoverContext<'_> {
  fn source_for(&self, pane: Pane) -> (&str, &Utf16Index, Option<SourceId>) {
    match pane {
      Pane::Schema => (self.schema_source, self.schema_index, self.schema_id),
      Pane::Document => (self.document_source, self.document_index, self.document_id),
    }
  }

  fn def_location(&self, loc: Location) -> (Option<Pane>, Option<u32>, Option<u32>) {
    let pane = if self.schema_id.is_some_and(|id| id.get() == loc.source()) {
      Pane::Schema
    } else if self.document_id.is_some_and(|id| id.get() == loc.source()) {
      Pane::Document
    } else {
      return (None, None, None);
    };
    let (src, idx, _) = self.source_for(pane);
    let start_byte = loc.span().map_or(0, |s| s.start());
    let u16_off = idx.byte_to_utf16(src, start_byte);
    let (line, _) = idx.line_col(u16_off);
    (Some(pane), Some(line), Some(u16_off))
  }

  fn span_contains(
    target_source: SourceId,
    loc: Location,
    byte_offset: usize,
  ) -> Option<(usize, usize)> {
    if loc.source() != target_source.get() {
      return None;
    }
    let span = loc.span()?;
    let start = span.start();
    let end = span.end();
    if byte_offset >= start && byte_offset < end.max(start.saturating_add(1)) {
      Some((start, end))
    } else {
      None
    }
  }

  fn make_span(&self, pane: Pane, start_byte: usize, end_byte: usize) -> (u32, u32) {
    let (src, idx, _) = self.source_for(pane);
    let s = idx.byte_to_utf16(src, start_byte);
    let e = idx.byte_to_utf16(src, end_byte).max(s);
    (s, e)
  }

  /// Resolves hover details for `utf16_offset` in `pane`.
  pub(crate) fn hover(&self, pane: Pane, utf16_offset: u32) -> Option<HoverInfo> {
    let (src, idx, maybe_source_id) = self.source_for(pane);
    let byte_offset = idx.utf16_to_byte(src, utf16_offset);

    if let Some(source_id) = maybe_source_id
      && let Some(hit) = self.hover_from_model(pane, source_id, byte_offset)
    {
      return Some(hit);
    }

    // Fallback when a document has syntax errors and `morandi-compiler` did not lower its AST:
    // identify the hovered token from the lossless CST and look up matching definitions in `model`.
    let tree = match pane {
      Pane::Schema => self.schema_tree?,
      Pane::Document => self.document_tree?,
    };
    self.hover_cst_fallback(pane, tree, byte_offset)
  }

  fn hover_from_model(
    &self,
    pane: Pane,
    source_id: SourceId,
    byte_offset: usize,
  ) -> Option<HoverInfo> {
    let model = self.model;

    // 1. Selections (fields, arguments, variable values, inline fragments, fragment spreads, directives)
    for sel_id in model.selections() {
      let sel = model.selection(sel_id);

      // Directives on selection
      if let Some(hit) = self.hover_applications(pane, source_id, sel.applications(), byte_offset) {
        return Some(hit);
      }

      // Arguments on field selection
      for arg in sel.arguments() {
        if let Some((s, e)) = Self::span_contains(source_id, arg.location(), byte_offset) {
          let (start_utf16, end_utf16) = self.make_span(pane, s, e);
          if let Some(member_id) = arg.argument() {
            return Some(self.hover_for_member(
              member_id,
              arg.ty().map(|t| format_ty(model, t)),
              start_utf16,
              end_utf16,
            ));
          }
        }
        if let Some(val_id) = arg.value()
          && let Some(hit) = self.hover_value(pane, source_id, val_id, byte_offset)
        {
          return Some(hit);
        }
      }

      // Primary selection site
      if let Some((s, e)) = Self::span_contains(source_id, sel.location(), byte_offset) {
        let (start_utf16, end_utf16) = self.make_span(pane, s, e);
        match sel.kind() {
          SelectionKind::Field(sf) => {
            if let Some(member_id) = sf.field() {
              let resolved_ty = format_ty(model, sf.ty());
              return Some(self.hover_for_member(
                member_id,
                Some(resolved_ty),
                start_utf16,
                end_utf16,
              ));
            }
            if model.name(sf.name()) == "__typename" {
              return Some(HoverInfo {
                title: String::from("__typename"),
                type_str: String::from("string!"),
                kind: String::from("field"),
                description: Some(String::from(
                  "The name of the current object type at runtime.",
                )),
                deprecated: false,
                deprecation_reason: None,
                start_utf16,
                end_utf16,
                def_pane: None,
                def_line: None,
                def_offset_utf16: None,
              });
            }
          }
          SelectionKind::Spread(Some(frag_def)) => {
            return Some(self.hover_for_def(frag_def, start_utf16, end_utf16));
          }
          SelectionKind::Inline(Some(cond_expr)) => {
            if let Some(hit) = self.hover_type_expr(pane, source_id, cond_expr, byte_offset) {
              return Some(hit);
            }
          }
          _ => {}
        }
      } else if let SelectionKind::Inline(Some(cond_expr)) = sel.kind()
        && let Some(hit) = self.hover_type_expr(pane, source_id, cond_expr, byte_offset)
      {
        return Some(hit);
      }
    }

    // 2. Definitions, members, type expressions, and directive applications
    for def_id in model.defs() {
      let def = model.def(def_id);

      if let Some(hit) = self.hover_applications(pane, source_id, def.applications(), byte_offset) {
        return Some(hit);
      }

      if let Some((s, e)) = Self::span_contains(source_id, def.location(), byte_offset) {
        let (start_utf16, end_utf16) = self.make_span(pane, s, e);
        return Some(self.hover_for_def(def_id, start_utf16, end_utf16));
      }

      if let Some(cond_expr) = def.condition()
        && let Some(hit) = self.hover_type_expr(pane, source_id, cond_expr, byte_offset)
      {
        return Some(hit);
      }
      if let Some(alias_expr) = def.aliased()
        && let Some(hit) = self.hover_type_expr(pane, source_id, alias_expr, byte_offset)
      {
        return Some(hit);
      }
      for &iface_expr in def.implements() {
        if let Some(hit) = self.hover_type_expr(pane, source_id, iface_expr, byte_offset) {
          return Some(hit);
        }
      }
      for &member_expr in def.union_members() {
        if let Some(hit) = self.hover_type_expr(pane, source_id, member_expr, byte_offset) {
          return Some(hit);
        }
      }

      let member_ranges = [
        def.fields(),
        def.input_fields(),
        def.enum_values(),
        def.arguments(),
        def.variables(),
      ];
      for range in member_ranges {
        for member_id in range {
          if let Some(hit) = self.hover_member_site(pane, source_id, member_id, byte_offset) {
            return Some(hit);
          }
        }
      }
    }

    None
  }

  fn hover_member_site(
    &self,
    pane: Pane,
    source_id: SourceId,
    member_id: MemberId,
    byte_offset: usize,
  ) -> Option<HoverInfo> {
    let member = self.model.member(member_id);
    if let Some(hit) = self.hover_applications(pane, source_id, member.applications(), byte_offset)
    {
      return Some(hit);
    }
    if let Some((s, e)) = Self::span_contains(source_id, member.location(), byte_offset) {
      let (start_utf16, end_utf16) = self.make_span(pane, s, e);
      return Some(self.hover_for_member(member_id, None, start_utf16, end_utf16));
    }
    if let Some(type_expr) = member.ty()
      && let Some(hit) = self.hover_type_expr(pane, source_id, type_expr, byte_offset)
    {
      return Some(hit);
    }
    if let Some(default_val) = member.default()
      && let Some(hit) = self.hover_value(pane, source_id, default_val, byte_offset)
    {
      return Some(hit);
    }
    for arg_id in member.arguments() {
      if let Some(hit) = self.hover_member_site(pane, source_id, arg_id, byte_offset) {
        return Some(hit);
      }
    }
    None
  }

  fn hover_applications(
    &self,
    pane: Pane,
    source_id: SourceId,
    apps: &[ApplicationId],
    byte_offset: usize,
  ) -> Option<HoverInfo> {
    for &app_id in apps {
      let app = self.model.application(app_id);
      if let Some((s, e)) = Self::span_contains(source_id, app.path_location(), byte_offset)
        && let Resolution::Resolved(dir_def) = app.directive()
      {
        let (start_utf16, end_utf16) = self.make_span(pane, s, e);
        return Some(self.hover_for_def(dir_def, start_utf16, end_utf16));
      }
      for arg in app.arguments() {
        if let Some(name_loc) = arg.name_location()
          && let Some((s, e)) = Self::span_contains(source_id, name_loc, byte_offset)
        {
          let (start_utf16, end_utf16) = self.make_span(pane, s, e);
          return Some(self.hover_for_member(arg.argument(), None, start_utf16, end_utf16));
        }
        if let Some(hit) = self.hover_value(pane, source_id, arg.value(), byte_offset) {
          return Some(hit);
        }
      }
    }
    None
  }

  fn hover_type_expr(
    &self,
    pane: Pane,
    source_id: SourceId,
    expr_id: TypeExprId,
    byte_offset: usize,
  ) -> Option<HoverInfo> {
    let expr = self.model.type_expr(expr_id);
    // Walk inner arguments / list element first so hovering `Order` inside `Page<Order>` hits `Order`.
    match expr.kind() {
      TypeExprKind::Named(named) => {
        for &arg in named.args() {
          if let Some(hit) = self.hover_type_expr(pane, source_id, arg, byte_offset) {
            return Some(hit);
          }
        }
        if let Some(loc) = expr.path_location()
          && let Some((s, e)) = Self::span_contains(source_id, loc, byte_offset)
        {
          let (start_utf16, end_utf16) = self.make_span(pane, s, e);
          return Some(self.hover_for_def(named.def(), start_utf16, end_utf16));
        }
      }
      TypeExprKind::Alias(alias) => {
        for &arg in alias.args() {
          if let Some(hit) = self.hover_type_expr(pane, source_id, arg, byte_offset) {
            return Some(hit);
          }
        }
        if let Some(loc) = expr.path_location()
          && let Some((s, e)) = Self::span_contains(source_id, loc, byte_offset)
        {
          let (start_utf16, end_utf16) = self.make_span(pane, s, e);
          return Some(self.hover_for_def(alias.def(), start_utf16, end_utf16));
        }
      }
      TypeExprKind::List(elem) => {
        return self.hover_type_expr(pane, source_id, elem, byte_offset);
      }
      TypeExprKind::Param(_) | TypeExprKind::Unresolved | _ => {}
    }
    None
  }

  fn hover_value(
    &self,
    pane: Pane,
    source_id: SourceId,
    value_id: morandi_compiler::graphqlx::ValueId,
    byte_offset: usize,
  ) -> Option<HoverInfo> {
    let val = self.model.value(value_id);
    if !val.written() {
      return None;
    }
    match val.kind() {
      ValueKind::Variable(var_ref) => {
        if let Some(decl) = var_ref.declared()
          && let Some((s, e)) = Self::span_contains(source_id, val.location(), byte_offset)
        {
          let (start_utf16, end_utf16) = self.make_span(pane, s, e);
          return Some(self.hover_for_member(decl, None, start_utf16, end_utf16));
        }
      }
      ValueKind::Enum(enum_ref) => {
        if let Some((s, e)) = Self::span_contains(source_id, val.location(), byte_offset) {
          let (start_utf16, end_utf16) = self.make_span(pane, s, e);
          return Some(self.hover_for_member(enum_ref.value(), None, start_utf16, end_utf16));
        }
      }
      ValueKind::List(items) | ValueKind::Set(items) => {
        for &item in items {
          if let Some(hit) = self.hover_value(pane, source_id, item, byte_offset) {
            return Some(hit);
          }
        }
      }
      ValueKind::Map(entries) => {
        for &(k, v) in entries {
          if let Some(hit) = self.hover_value(pane, source_id, k, byte_offset) {
            return Some(hit);
          }
          if let Some(hit) = self.hover_value(pane, source_id, v, byte_offset) {
            return Some(hit);
          }
        }
      }
      ValueKind::Object(entries) => {
        for entry in entries {
          if let Some(name_loc) = entry.name()
            && let Some((s, e)) = Self::span_contains(source_id, name_loc, byte_offset)
          {
            let (start_utf16, end_utf16) = self.make_span(pane, s, e);
            return Some(self.hover_for_member(entry.field(), None, start_utf16, end_utf16));
          }
          if let Some(hit) = self.hover_value(pane, source_id, entry.value(), byte_offset) {
            return Some(hit);
          }
        }
      }
      ValueKind::Variant(variant) => {
        if let Some(inner) = variant.value() {
          return self.hover_value(pane, source_id, inner, byte_offset);
        }
      }
      _ => {}
    }
    None
  }

  fn hover_for_member(
    &self,
    member_id: MemberId,
    resolved_ty: Option<String>,
    start_utf16: u32,
    end_utf16: u32,
  ) -> HoverInfo {
    let model = self.model;
    let member = model.member(member_id);
    let owner = model.def(member.owner());
    let (deprecated, deprecation_reason) = deprecation_of(model, member.applications());
    let (def_pane, def_line, def_offset_utf16) = self.def_location(member.location());

    let (title, kind, mut type_str) = match member.kind() {
      morandi_compiler::graphqlx::MemberKind::Field => {
        let mut sig = format!("{}.{}", owner.name(), member.name());
        let args = member.arguments();
        if !args.is_empty() {
          sig.push('(');
          for (i, arg_id) in args.into_iter().enumerate() {
            if i > 0 {
              sig.push_str(", ");
            }
            let a = model.member(arg_id);
            sig.push_str(a.name());
            sig.push_str(": ");
            if let Some(te) = a.ty() {
              sig.push_str(&format_type_expr(model, te));
            }
          }
          sig.push(')');
        }
        let ty = resolved_ty.unwrap_or_else(|| {
          member
            .ty()
            .map(|te| format_type_expr(model, te))
            .unwrap_or_default()
        });
        (sig, "field", ty)
      }
      morandi_compiler::graphqlx::MemberKind::Argument => {
        let parent_name = member
          .parent()
          .map(|p| format!("{}.{}", owner.name(), model.member(p).name()))
          .unwrap_or_else(|| format!("@{}", owner.name()));
        let ty = resolved_ty.unwrap_or_else(|| {
          member
            .ty()
            .map(|te| format_type_expr(model, te))
            .unwrap_or_default()
        });
        (format!("{parent_name}({})", member.name()), "argument", ty)
      }
      morandi_compiler::graphqlx::MemberKind::InputField => {
        let ty = resolved_ty.unwrap_or_else(|| {
          member
            .ty()
            .map(|te| format_type_expr(model, te))
            .unwrap_or_default()
        });
        (
          format!("{}.{}", owner.name(), member.name()),
          "input field",
          ty,
        )
      }
      morandi_compiler::graphqlx::MemberKind::EnumValue => (
        format!("{}::{}", owner.name(), member.name()),
        "enum value",
        owner.name().to_string(),
      ),
      morandi_compiler::graphqlx::MemberKind::Variable => {
        let ty = resolved_ty.unwrap_or_else(|| {
          member
            .ty()
            .map(|te| format_type_expr(model, te))
            .unwrap_or_default()
        });
        (format!("${}", member.name()), "variable", ty)
      }
      _ => (member.name().to_string(), "member", String::new()),
    };

    if let Some(default_id) = member.default() {
      let def_str = format_value(model, default_id);
      if !def_str.is_empty() && !type_str.is_empty() {
        type_str.push_str(" = ");
        type_str.push_str(&def_str);
      }
    }

    HoverInfo {
      title,
      type_str,
      kind: kind.to_string(),
      description: member.description().map(|d| d.text().to_string()),
      deprecated,
      deprecation_reason,
      start_utf16,
      end_utf16,
      def_pane,
      def_line,
      def_offset_utf16,
    }
  }

  fn hover_for_def(&self, def_id: DefId, start_utf16: u32, end_utf16: u32) -> HoverInfo {
    let model = self.model;
    let def = model.def(def_id);
    let (deprecated, deprecation_reason) = deprecation_of(model, def.applications());
    let (def_pane, def_line, def_offset_utf16) = self.def_location(def.location());
    let kind = def_kind_label(def.kind());

    let mut type_str = match def.kind() {
      DefKind::Directive => format!("@{}", def.name()),
      DefKind::Alias => {
        let rhs = def
          .aliased()
          .map(|te| format_type_expr(model, te))
          .unwrap_or_default();
        format!("type {} = {rhs}", def.name())
      }
      DefKind::Fragment => {
        let cond = def
          .condition()
          .map(|te| format_type_expr(model, te))
          .unwrap_or_default();
        format!("fragment {} on {cond}", def.name())
      }
      DefKind::Operation => {
        let kw = def.operation().map_or("query", |op| op.as_str());
        format!("{kw} {}", def.name())
      }
      _ => {
        let mut s = format!("{kind} {}", def.name());
        let params: Vec<&str> = def.type_params().map(|p| p.name()).collect();
        if !params.is_empty() {
          s.push('<');
          s.push_str(&params.join(", "));
          s.push('>');
        }
        s
      }
    };

    if def.kind() == DefKind::Directive {
      let args = def.arguments();
      if !args.is_empty() {
        type_str.push('(');
        for (i, arg_id) in args.into_iter().enumerate() {
          if i > 0 {
            type_str.push_str(", ");
          }
          let a = model.member(arg_id);
          type_str.push_str(a.name());
          type_str.push_str(": ");
          if let Some(te) = a.ty() {
            type_str.push_str(&format_type_expr(model, te));
          }
        }
        type_str.push(')');
      }
    }

    let title = if def.kind() == DefKind::Directive {
      format!("@{}", def.name())
    } else {
      def.name().to_string()
    };

    HoverInfo {
      title,
      type_str,
      kind: kind.to_string(),
      description: def.description().map(|d| d.text().to_string()),
      deprecated,
      deprecation_reason,
      start_utf16,
      end_utf16,
      def_pane,
      def_line,
      def_offset_utf16,
    }
  }

  fn hover_cst_fallback(
    &self,
    pane: Pane,
    tree: &SyntaxNode,
    byte_offset: usize,
  ) -> Option<HoverInfo> {
    let text_len: usize = tree.text_range().end().into();
    if byte_offset >= text_len {
      return None;
    }
    let token = tree
      .token_at_offset(rowan::TextSize::from(u32::try_from(byte_offset).ok()?))
      .right_biased()?;
    if token.kind() != SyntaxKind::Name {
      return None;
    }
    let name = token.text();
    let range = token.text_range();
    let (start_utf16, end_utf16) = self.make_span(pane, range.start().into(), range.end().into());
    for def_id in self.model.defs() {
      let def = self.model.def(def_id);
      if def.name() == name && def.kind() != DefKind::Operation {
        return Some(self.hover_for_def(def_id, start_utf16, end_utf16));
      }
    }
    None
  }
}
