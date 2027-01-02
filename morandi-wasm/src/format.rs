//! Formatting and type-resolution helpers over `morandi_compiler::graphqlx::Model`.
//!
//! Every helper reads `morandi-compiler`'s resolved tables directly rather than re-implementing
//! type-system rules.

use morandi_compiler::graphqlx::{
  ApplicationId, DefId, DefKind, Model, PathRoot, Resolution, Root, RootOperation, TyId, TyKind,
  TypeExprId, TypeExprKind, ValueId, ValueKind,
};

/// Formats an interned [`TyId`] in GraphQLx notation (for example `Page<Order>!`, `[string!]!`).
pub(crate) fn format_ty(model: &Model, ty_id: TyId) -> String {
  let mut out = String::new();
  write_ty(model, ty_id, &mut out, 0);
  out
}

fn write_ty(model: &Model, ty_id: TyId, out: &mut String, depth: u8) {
  if depth > 32 {
    out.push_str("...");
    return;
  }
  let ty = model.ty(ty_id);
  match ty.kind() {
    TyKind::Named(named) => {
      out.push_str(model.def(named.def()).name());
      let args = named.args();
      if !args.is_empty() {
        out.push('<');
        for (i, &arg) in args.iter().enumerate() {
          if i > 0 {
            out.push_str(", ");
          }
          write_ty(model, arg, out, depth + 1);
        }
        out.push('>');
      }
    }
    TyKind::Param(param) => {
      let def = model.def(param.def());
      let name = def
        .type_params()
        .nth(param.index() as usize)
        .map(|tp| tp.name())
        .unwrap_or("T");
      out.push_str(name);
    }
    TyKind::List(elem) => {
      out.push('[');
      write_ty(model, elem, out, depth + 1);
      out.push(']');
    }
    TyKind::Unresolved | _ => {
      out.push_str("<unknown>");
    }
  }
  if ty.non_null() {
    out.push('!');
  }
}

/// Formats a written [`TypeExprId`], preserving type aliases and written names where available.
pub(crate) fn format_type_expr(model: &Model, expr_id: TypeExprId) -> String {
  let mut out = String::new();
  write_type_expr(model, expr_id, &mut out, 0);
  out
}

fn write_type_expr(model: &Model, expr_id: TypeExprId, out: &mut String, depth: u8) {
  if depth > 32 {
    out.push_str("...");
    return;
  }
  let expr = model.type_expr(expr_id);
  match expr.kind() {
    TypeExprKind::Named(named) => {
      out.push_str(model.def(named.def()).name());
      let args = named.args();
      if !args.is_empty() {
        out.push('<');
        for (i, &arg) in args.iter().enumerate() {
          if i > 0 {
            out.push_str(", ");
          }
          write_type_expr(model, arg, out, depth + 1);
        }
        out.push('>');
      }
    }
    TypeExprKind::Alias(alias) => {
      out.push_str(model.def(alias.def()).name());
      let args = alias.args();
      if !args.is_empty() {
        out.push('<');
        for (i, &arg) in args.iter().enumerate() {
          if i > 0 {
            out.push_str(", ");
          }
          write_type_expr(model, arg, out, depth + 1);
        }
        out.push('>');
      }
    }
    TypeExprKind::Param(param) => {
      let def = model.def(param.def());
      let name = def
        .type_params()
        .nth(param.index() as usize)
        .map(|tp| tp.name())
        .unwrap_or("T");
      out.push_str(name);
    }
    TypeExprKind::List(elem) => {
      out.push('[');
      write_type_expr(model, elem, out, depth + 1);
      out.push(']');
    }
    TypeExprKind::Unresolved => {
      if let Some(path) = expr.path() {
        write_path(model, &path, out);
      } else {
        out.push_str("<unknown>");
      }
    }
    _ => {
      out.push_str("<unknown>");
    }
  }
  if expr.non_null() {
    out.push('!');
  }
}

/// Formats a `TypeExprId` after substituting generic type parameters from an enclosing
/// instantiation `(owner_def, owner_args)`.
pub(crate) fn format_ty_substituted(
  model: &Model,
  ty_id: TyId,
  owner_def: DefId,
  owner_args: &[TyId],
) -> String {
  if owner_args.is_empty() {
    return format_ty(model, ty_id);
  }
  let mut out = String::new();
  write_ty_substituted(model, ty_id, owner_def, owner_args, &mut out, 0);
  out
}

fn write_ty_substituted(
  model: &Model,
  ty_id: TyId,
  owner_def: DefId,
  owner_args: &[TyId],
  out: &mut String,
  depth: u8,
) {
  if depth > 32 {
    out.push_str("...");
    return;
  }
  let ty = model.ty(ty_id);
  match ty.kind() {
    TyKind::Param(param) if param.def() == owner_def => {
      if let Some(&arg_ty) = owner_args.get(param.index() as usize) {
        let substituted_non_null = model.ty(arg_ty).non_null();
        write_ty(model, arg_ty, out, depth + 1);
        if ty.non_null() && !substituted_non_null {
          out.push('!');
        }
        return;
      }
      write_ty(model, ty_id, out, depth + 1);
      return;
    }
    TyKind::Named(named) => {
      out.push_str(model.def(named.def()).name());
      let args = named.args();
      if !args.is_empty() {
        out.push('<');
        for (i, &arg) in args.iter().enumerate() {
          if i > 0 {
            out.push_str(", ");
          }
          write_ty_substituted(model, arg, owner_def, owner_args, out, depth + 1);
        }
        out.push('>');
      }
    }
    TyKind::List(elem) => {
      out.push('[');
      write_ty_substituted(model, elem, owner_def, owner_args, out, depth + 1);
      out.push(']');
    }
    _ => {
      write_ty(model, ty_id, out, depth + 1);
      return;
    }
  }
  if ty.non_null() {
    out.push('!');
  }
}

/// Unwraps lists, non-null, `NonZero`, and map/set collection wrappers on `ty_id` (substituting
/// type parameters from `(owner_def, owner_args)` when present) to find the underlying named
/// definition and its concrete type arguments.
pub(crate) fn unwrap_named_ty(
  model: &Model,
  ty_id: TyId,
  owner_def: Option<DefId>,
  owner_args: &[TyId],
) -> Option<(DefId, Vec<TyId>)> {
  unwrap_named_ty_inner(model, ty_id, owner_def, owner_args, 0)
}

fn unwrap_named_ty_inner(
  model: &Model,
  ty_id: TyId,
  owner_def: Option<DefId>,
  owner_args: &[TyId],
  depth: u8,
) -> Option<(DefId, Vec<TyId>)> {
  if depth > 32 {
    return None;
  }
  let ty = model.ty(ty_id);
  match ty.kind() {
    TyKind::List(elem) => unwrap_named_ty_inner(model, elem, owner_def, owner_args, depth + 1),
    TyKind::Param(param) => {
      if owner_def == Some(param.def()) {
        let substituted = *owner_args.get(param.index() as usize)?;
        unwrap_named_ty_inner(model, substituted, None, &[], depth + 1)
      } else {
        None
      }
    }
    TyKind::Named(named) => {
      let def_id = named.def();
      let args: Vec<TyId> = named
        .args()
        .iter()
        .map(|&arg| resolve_param_ty(model, arg, owner_def, owner_args))
        .collect();
      let def = model.def(def_id);
      if def_id == model.builtins().non_zero() {
        return args
          .first()
          .and_then(|&inner| unwrap_named_ty_inner(model, inner, None, &[], depth + 1));
      }
      if let Some(collection) = def.collection() {
        let inner = match collection {
          morandi_compiler::graphqlx::Collection::Set => args.first().copied(),
          morandi_compiler::graphqlx::Collection::Map => args.get(1).copied(),
          _ => None,
        };
        if let Some(elem) = inner
          && let Some(res) = unwrap_named_ty_inner(model, elem, None, &[], depth + 1)
        {
          return Some(res);
        }
      }
      Some((def_id, args))
    }
    TyKind::Unresolved | _ => None,
  }
}

fn resolve_param_ty(
  model: &Model,
  ty_id: TyId,
  owner_def: Option<DefId>,
  owner_args: &[TyId],
) -> TyId {
  if let TyKind::Param(param) = model.ty(ty_id).kind()
    && owner_def == Some(param.def())
    && let Some(&sub) = owner_args.get(param.index() as usize)
  {
    return sub;
  }
  ty_id
}

/// Returns the primary named type name referenced by `expr_id` (for click-through navigation in
/// the documentation pane).
pub(crate) fn primary_named_type(model: &Model, expr_id: TypeExprId) -> Option<String> {
  primary_named_type_inner(model, expr_id, 0)
}

fn primary_named_type_inner(model: &Model, expr_id: TypeExprId, depth: u8) -> Option<String> {
  if depth > 32 {
    return None;
  }
  match model.type_expr(expr_id).kind() {
    TypeExprKind::Named(named) => Some(model.def(named.def()).name().to_string()),
    TypeExprKind::Alias(alias) => Some(model.def(alias.def()).name().to_string()),
    TypeExprKind::List(elem) => primary_named_type_inner(model, elem, depth + 1),
    TypeExprKind::Param(_) | TypeExprKind::Unresolved | _ => None,
  }
}

/// Formats a coerced [`ValueId`] for default-value display in hover and documentation views.
pub(crate) fn format_value(model: &Model, value_id: ValueId) -> String {
  let mut out = String::new();
  write_value(model, value_id, &mut out, 0);
  out
}

fn write_value(model: &Model, value_id: ValueId, out: &mut String, depth: u8) {
  if depth > 16 {
    out.push_str("...");
    return;
  }
  match model.value(value_id).kind() {
    ValueKind::Null => out.push_str("null"),
    ValueKind::Bool(b) => out.push_str(if b { "true" } else { "false" }),
    ValueKind::Char(ch) => {
      out.push('\'');
      for esc in ch.escape_default() {
        out.push(esc);
      }
      out.push('\'');
    }
    ValueKind::Int(int_val) => out.push_str(int_val.text()),
    ValueKind::Float(float_val) => out.push_str(float_val.text()),
    ValueKind::String(text) => {
      out.push('"');
      for esc in text.escape_default() {
        out.push(esc);
      }
      out.push('"');
    }
    ValueKind::Bytes(bytes) => {
      out.push_str("b\"");
      for &b in bytes.iter().take(32) {
        if b.is_ascii_graphic() || b == b' ' {
          out.push(char::from(b));
        } else {
          out.push_str(&format!("\\x{b:02x}"));
        }
      }
      if bytes.len() > 32 {
        out.push_str("...");
      }
      out.push('"');
    }
    ValueKind::Enum(enum_ref) => {
      let member = model.member(enum_ref.value());
      let owner = model.def(member.owner());
      out.push_str(owner.name());
      out.push_str("::");
      out.push_str(member.name());
    }
    ValueKind::Variable(var_ref) => {
      out.push('$');
      out.push_str(model.name(var_ref.name()));
    }
    ValueKind::Type(def_id) => out.push_str(model.def(def_id).name()),
    ValueKind::List(items) => {
      out.push('[');
      for (i, &item) in items.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        write_value(model, item, out, depth + 1);
      }
      out.push(']');
    }
    ValueKind::Set(items) => {
      out.push_str("set!{");
      for (i, &item) in items.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        write_value(model, item, out, depth + 1);
      }
      out.push('}');
    }
    ValueKind::Map(entries) => {
      out.push_str("map!{");
      for (i, &(k, v)) in entries.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        write_value(model, k, out, depth + 1);
        out.push_str(" => ");
        write_value(model, v, out, depth + 1);
      }
      out.push('}');
    }
    ValueKind::Object(entries) => {
      out.push('{');
      for (i, entry) in entries.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        out.push_str(model.member(entry.field()).name());
        out.push_str(": ");
        write_value(model, entry.value(), out, depth + 1);
      }
      out.push('}');
    }
    ValueKind::Variant(variant) => {
      if let Some(inner) = variant.value() {
        write_value(model, inner, out, depth + 1);
      } else {
        out.push_str("...");
      }
    }
    ValueKind::Literal(lit) => out.push_str(lit.text()),
    ValueKind::Unresolved | _ => out.push_str("..."),
  }
}

/// Formats a [`morandi_compiler::graphqlx::Path`] into `out`.
pub(crate) fn write_path(
  model: &Model,
  path: &morandi_compiler::graphqlx::Path<'_>,
  out: &mut String,
) {
  match path.root() {
    PathRoot::Package => out.push_str("~::"),
    PathRoot::Dependency => out.push_str("^::"),
    PathRoot::Parent(n) => {
      for _ in 0..n.get() {
        out.push_str("..::");
      }
    }
    _ => {}
  }
  for (i, &seg) in path.segments().iter().enumerate() {
    if i > 0 {
      out.push_str("::");
    }
    out.push_str(model.name(seg));
  }
}

/// Reads `@deprecated(reason: ...)` directly from `applications` by keying on
/// `model.builtins().deprecated()`.
pub(crate) fn deprecation_of(
  model: &Model,
  applications: &[ApplicationId],
) -> (bool, Option<String>) {
  let deprecated_def = model.builtins().deprecated();
  for &app_id in applications {
    let app = model.application(app_id);
    if app.directive() == Resolution::Resolved(deprecated_def) {
      let mut reason = None;
      for arg in app.arguments() {
        if model.member(arg.argument()).name() == "reason"
          && let ValueKind::String(text) = model.value(arg.value()).kind()
        {
          reason = Some(text.to_string());
        }
      }
      return (true, reason);
    }
  }
  (false, None)
}

/// Resolves the root [`DefId`] for a schema [`RootOperation`] (`Query`, `Mutation`,
/// `Subscription`).
pub(crate) fn root_def(model: &Model, op: RootOperation) -> Option<DefId> {
  match model.schema().root(op)? {
    Root::Presumed(def) => Some(def),
    Root::Written(expr) => {
      let ty = model.type_expr(expr).ty();
      match model.ty(ty).kind() {
        TyKind::Named(named) => Some(named.def()),
        _ => None,
      }
    }
    _ => None,
  }
}

/// Short lowercase label for a [`DefKind`] used in hover and documentation views.
pub(crate) const fn def_kind_label(kind: DefKind) -> &'static str {
  match kind {
    DefKind::Scalar => "scalar",
    DefKind::Object => "object",
    DefKind::Interface => "interface",
    DefKind::Union => "union",
    DefKind::Enum => "enum",
    DefKind::InputObject => "input",
    DefKind::Directive => "directive",
    DefKind::Constant => "const",
    DefKind::Alias => "alias",
    DefKind::Operation => "operation",
    DefKind::Fragment => "fragment",
    _ => "type",
  }
}

/// Extracts the exact near-miss replacement emitted by `morandi-compiler` inside a diagnostic's
/// `help` text (`did you mean \`...\`?` or `did you mean the constant \`...\`?`).
///
/// This never runs a separate suggestion algorithm: it reads only what `morandi-compiler` itself
/// produced.
pub(crate) fn extract_did_you_mean(help: &str) -> Option<String> {
  let prefixes = ["did you mean the constant `", "did you mean `"];
  for prefix in prefixes {
    if let Some(idx) = help.find(prefix) {
      let rest = &help[idx + prefix.len()..];
      if let Some(end) = rest.find('`') {
        let candidate = &rest[..end];
        if !candidate.is_empty() && !candidate.contains('…') {
          return Some(candidate.to_string());
        }
      }
    }
  }
  None
}
