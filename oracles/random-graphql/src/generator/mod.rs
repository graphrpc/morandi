//! Seeded generator of plain GraphQL programs (schema, executable document, variables, and
//! declarative resolver world): ~70% valid programs and ~30% single-fault programs covering all
//! 29 GraphQL §5 validation rules plus §6.1 variable coercion and `GetOperation` selection.

mod faults;
mod schema;
mod world;

use std::collections::BTreeSet;

use faults::generate_fault_program;
use schema::gen_schema;
use world::gen_world;

use crate::{
  model::{FaultKind, FieldDef, InputFieldDef, NamedType, OpKind, Program, SchemaSpec, TypeRef},
  rng::Rng,
};

pub(super) const DYADIC_FLOATS: &[f64] = &[-2.5, -1.25, 0.0, 0.5, 1.5, 2.25, 3.75];
pub(super) const SAMPLE_STRINGS: &[&str] = &["alpha", "beta", "gamma", "", "a b", "x\"y"];
pub(super) const SAMPLE_IDS: &[&str] = &["id-1", "id-2", "id-9", "node_0"];
const ALIAS_PREFIXES: &[&str] = &["z", "a", "m", "b", "y", "c", "w", "d", "k", "p"];

/// Generates one deterministic plain-GraphQL [`Program`] from `seed`.
///
/// Roughly 70% of seeds produce valid executable documents (queries, mutations, and subscriptions)
/// paired with matching variables and resolver data; roughly 30% inject one targeted fault from
/// [`FaultKind::ALL`].
pub fn generate(seed: u64) -> Program {
  let mut rng = Rng::new(seed);
  let inject_fault = rng.gen_bool(3, 10);
  let use_fast_read = (seed & 1) == 1;

  if inject_fault {
    let fault = *rng.choose(FaultKind::ALL);
    generate_fault_program(seed, &mut rng, fault, use_fast_read)
  } else {
    generate_valid_program(seed, &mut rng, use_fast_read)
  }
}

/// Variable declaration tracked during valid document generation so every declared variable is
/// used at least once in an allowed position (§5.8.4 & §5.8.5).
#[derive(Clone, Debug)]
struct VarDecl {
  name: String,
  ty: TypeRef,
  default_sdl: Option<String>,
  json_value: Option<serde_json::Value>,
  used: bool,
  directives: String,
}

struct DocGen<'a> {
  rng: &'a mut Rng,
  schema: &'a SchemaSpec,
  vars: Vec<VarDecl>,
  fragments: Vec<(String, String)>,
  used_frags: BTreeSet<String>,
  next_alias: usize,
  next_frag: usize,
}

impl<'a> DocGen<'a> {
  fn new(rng: &'a mut Rng, schema: &'a SchemaSpec) -> Self {
    Self {
      rng,
      schema,
      vars: Vec::new(),
      fragments: Vec::new(),
      used_frags: BTreeSet::new(),
      next_alias: 0,
      next_frag: 0,
    }
  }

  fn fresh_alias(&mut self) -> String {
    let idx = self.next_alias;
    self.next_alias += 1;
    let p = ALIAS_PREFIXES[idx % ALIAS_PREFIXES.len()];
    format!("{p}{idx}")
  }

  fn add_var(
    &mut self,
    ty: TypeRef,
    default_sdl: Option<String>,
    json_value: Option<serde_json::Value>,
  ) -> String {
    let idx = self.vars.len();
    let name = format!("v{idx}");
    let directives = if self.rng.gen_bool(1, 5) {
      format!(" @mark(n: {})", self.rng.gen_i32(1, 5))
    } else {
      String::new()
    };
    self.vars.push(VarDecl {
      name: name.clone(),
      ty,
      default_sdl,
      json_value,
      used: false,
      directives,
    });
    name
  }

  fn mark_var_used(&mut self, name: &str) {
    if let Some(v) = self.vars.iter_mut().find(|v| v.name == name) {
      v.used = true;
    }
  }

  fn pick_strictly_non_null_var(&mut self, location_ty: &TypeRef) -> Option<String> {
    let mut candidates = Vec::new();
    for (idx, v) in self.vars.iter().enumerate() {
      if v.ty.is_non_null() && are_types_compatible(&v.ty, location_ty) {
        candidates.push(idx);
      }
    }
    if candidates.is_empty() {
      return None;
    }
    let chosen = candidates
      .iter()
      .copied()
      .find(|&i| !self.vars[i].used)
      .unwrap_or_else(|| *self.rng.choose(&candidates));
    self.vars[chosen].used = true;
    Some(self.vars[chosen].name.clone())
  }

  fn pick_compatible_var(
    &mut self,
    location_ty: &TypeRef,
    location_has_default: bool,
  ) -> Option<String> {
    let mut candidates = Vec::new();
    for (idx, v) in self.vars.iter().enumerate() {
      if is_var_usage_allowed(
        &v.ty,
        v.default_sdl.is_some(),
        location_ty,
        location_has_default,
      ) {
        candidates.push(idx);
      }
    }
    if candidates.is_empty() {
      return None;
    }
    let chosen = candidates
      .iter()
      .copied()
      .find(|&i| !self.vars[i].used)
      .unwrap_or_else(|| *self.rng.choose(&candidates));
    self.vars[chosen].used = true;
    Some(self.vars[chosen].name.clone())
  }

  fn gen_bool_directive(&mut self) -> String {
    let mut out = String::new();
    let add_skip = self.rng.gen_bool(1, 5);
    let add_include = self.rng.gen_bool(1, 5);
    let bool_req = TypeRef::non_null(TypeRef::named(NamedType::Boolean));
    if add_skip {
      let cond = if self.rng.gen_bool(1, 2)
        && let Some(v) = self.pick_compatible_var(&bool_req, false)
      {
        format!("${v}")
      } else if self.rng.gen_bool(1, 3) {
        "true".to_owned()
      } else {
        "false".to_owned()
      };
      out.push_str(&format!(" @skip(if: {cond})"));
    }
    if add_include {
      let cond = if self.rng.gen_bool(1, 2)
        && let Some(v) = self.pick_compatible_var(&bool_req, false)
      {
        format!("${v}")
      } else if self.rng.gen_bool(1, 3) {
        "false".to_owned()
      } else {
        "true".to_owned()
      };
      out.push_str(&format!(" @include(if: {cond})"));
    }
    out
  }

  fn gen_custom_field_directives(&mut self) -> String {
    let mut out = String::new();
    if self.rng.gen_bool(1, 6) {
      if self.rng.gen_bool(1, 2) {
        out.push_str(" @tag(label: \"t\")");
      } else {
        out.push_str(" @tag");
      }
    }
    if self.rng.gen_bool(1, 7) {
      out.push_str(" @mark(n: 1)");
      if self.rng.gen_bool(1, 2) {
        out.push_str(" @mark(n: 2)");
      }
    }
    out
  }

  fn gen_input_literal(&mut self, ty: &TypeRef, has_default: bool, depth: usize) -> String {
    // Allow variables both at top level AND nested inside input objects & lists!
    if depth <= 2
      && self.rng.gen_bool(1, 3)
      && let Some(v) = self.pick_compatible_var(ty, has_default)
    {
      return format!("${v}");
    }
    match ty {
      TypeRef::NonNull(inner) => self.gen_non_null_literal(inner, depth),
      other => {
        if self.rng.gen_bool(1, 5) {
          "null".to_owned()
        } else {
          self.gen_non_null_literal(other, depth)
        }
      }
    }
  }

  fn gen_non_null_literal(&mut self, ty: &TypeRef, depth: usize) -> String {
    match ty {
      TypeRef::NonNull(inner) => self.gen_non_null_literal(inner, depth),
      TypeRef::List(elem) => {
        // Test GraphQL §3.11 implicit single-element list coercion (including nested lists!).
        if self.rng.gen_bool(1, 4) {
          return self.gen_non_null_literal(elem, depth + 1);
        }
        let len = if depth >= 2 { 0 } else { self.rng.gen_range(3) };
        let mut items = Vec::with_capacity(len);
        for _ in 0..len {
          items.push(self.gen_input_literal(elem, false, depth + 1));
        }
        format!("[{}]", items.join(", "))
      }
      TypeRef::Named(named) => match named {
        NamedType::Int => match self.rng.gen_range(20) {
          0 => "2147483647".to_owned(),
          1 => "-2147483648".to_owned(),
          _ => self.rng.gen_i32(-10, 25).to_string(),
        },
        NamedType::Float => match self.rng.gen_range(12) {
          0 => "1e2".to_owned(),
          1 => "1.5e-1".to_owned(),
          2 => self.rng.gen_i32(-3, 5).to_string(), // Int literal coerced to Float!
          _ => {
            let f = *self.rng.choose(DYADIC_FLOATS);
            if f == 0.0 {
              "0.0".to_owned()
            } else if f.fract() == 0.0 {
              format!("{:.1}", f)
            } else {
              format!("{f}")
            }
          }
        },
        NamedType::String => match self.rng.gen_range(12) {
          0 => "\"\"\"hello\nworld\"\"\"".to_owned(),
          1 => "\"\\u0041\"".to_owned(),
          _ => {
            let s = *self.rng.choose(SAMPLE_STRINGS);
            serde_json::to_string(s).expect("string escapes")
          }
        },
        NamedType::Boolean => if self.rng.gen_bool(1, 2) {
          "true"
        } else {
          "false"
        }
        .to_owned(),
        NamedType::Id => {
          if self.rng.gen_bool(1, 3) {
            self.rng.gen_i32(1, 99).to_string()
          } else {
            let s = *self.rng.choose(SAMPLE_IDS);
            serde_json::to_string(s).expect("id escapes")
          }
        }
        NamedType::Enum(name) => {
          let edef = self.schema.enum_def(name).expect("enum exists");
          self.rng.choose(&edef.values).clone()
        }
        NamedType::InputObject(name) => {
          let inp = self.schema.input_object(name).expect("input object exists");
          if inp.one_of {
            let chosen = self.rng.choose(&inp.fields).clone();
            // A `@oneOf` field value must be either a non-null literal or a variable whose
            // declared type is Non-Null (even a nullable variable with a non-null default is
            // forbidden by GraphQL §5.6.1 / §5.8.5!).
            let non_null_req = TypeRef::non_null(chosen.ty.clone());
            let val = if self.rng.gen_bool(1, 3)
              && let Some(v) = self.pick_strictly_non_null_var(&non_null_req)
            {
              format!("${v}")
            } else {
              self.gen_non_null_literal(&chosen.ty, depth + 1)
            };
            return format!("{{ {}: {} }}", chosen.name, val);
          }
          let mut entries = Vec::new();
          let fields = inp.fields.clone();
          for f in &fields {
            let required = f.ty.is_non_null() && f.default_sdl.is_none();
            if required || (depth < 2 && self.rng.gen_bool(1, 2)) {
              let val = self.gen_input_literal(&f.ty, f.default_sdl.is_some(), depth + 1);
              entries.push(format!("{}: {val}", f.name));
            }
          }
          format!("{{ {} }}", entries.join(", "))
        }
        _ => "null".to_owned(),
      },
    }
  }

  fn gen_args(&mut self, args: &[InputFieldDef]) -> String {
    if args.is_empty() {
      return String::new();
    }
    let mut parts = Vec::new();
    for a in args {
      let required = a.ty.is_non_null() && a.default_sdl.is_none();
      if required || self.rng.gen_bool(1, 2) {
        let val = self.gen_input_literal(&a.ty, a.default_sdl.is_some(), 0);
        parts.push(format!("{}: {val}", a.name));
      }
    }
    if parts.is_empty() {
      String::new()
    } else {
      format!("({})", parts.join(", "))
    }
  }

  fn gen_selection_set(
    &mut self,
    scope: &NamedType,
    fields_in_scope: &[FieldDef],
    depth: usize,
    allow_fragments: bool,
  ) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut repeatable_leaf_sels: Vec<String> = Vec::new();
    let count = if depth == 0 {
      2 + self.rng.gen_range(4)
    } else {
      1 + self.rng.gen_range(3)
    };

    if matches!(scope, NamedType::Union(_)) || self.rng.gen_bool(1, 3) {
      let alias = if self.rng.gen_bool(1, 3) {
        format!("{}: ", self.fresh_alias())
      } else {
        String::new()
      };
      let dirs = self.gen_bool_directive();
      lines.push(format!("{alias}__typename{dirs}"));
    }

    if !fields_in_scope.is_empty() {
      for _ in 0..count {
        let f = self.rng.choose(fields_in_scope).clone();
        if f.ty.inner_named().is_composite() && depth >= 2 {
          continue;
        }
        let alias_prefix = format!("{}: ", self.fresh_alias());
        let args_str = self.gen_args(&f.args);
        let dirs = format!(
          "{}{}",
          self.gen_bool_directive(),
          self.gen_custom_field_directives()
        );
        let sel = if f.ty.inner_named().is_composite() {
          let sub = self.gen_subselection(f.ty.inner_named(), depth + 1, allow_fragments);
          format!("{alias_prefix}{}{args_str}{dirs} {sub}", f.name)
        } else {
          let leaf = format!("{alias_prefix}{}{args_str}{dirs}", f.name);
          if dirs.is_empty() {
            repeatable_leaf_sels.push(leaf.clone());
          }
          leaf
        };
        lines.push(sel);
      }
    }

    // Deliberately emit a valid merged duplicate field (~25%) to test §6.3 CollectFields merging
    // and first-seen key order!
    if let Some(dup) = repeatable_leaf_sels.first().cloned()
      && self.rng.gen_bool(1, 4)
    {
      if self.rng.gen_bool(1, 2) {
        lines.push(format!("... {{ {dup} }}"));
      } else {
        lines.push(dup);
      }
    }

    // Special high-value GraphQL spec corners on Query root (~40% of queries pick one!).
    if depth == 0
      && matches!(scope, NamedType::Object(n) if n == "Query")
      && self.rng.gen_bool(2, 5)
    {
      self.append_root_corner_pattern(&mut lines, allow_fragments);
    }

    // Inline fragments (typed on possible concrete/interface type, OR typeless with directive).
    if depth < 2 && self.rng.gen_bool(2, 5) {
      let possible = self.schema.possible_objects(scope);
      if !possible.is_empty() {
        let target_obj = (*self.rng.choose(&possible)).clone();
        let sub_fields = target_obj.fields.clone();
        let sub = self.gen_selection_set(
          &NamedType::Object(target_obj.name.clone()),
          &sub_fields,
          depth + 1,
          allow_fragments,
        );
        let dirs = self.gen_bool_directive();
        lines.push(format!("... on {}{dirs} {sub}", target_obj.name));
      }
    } else if depth < 2
      && self.rng.gen_bool(1, 4)
      && let Some(f) = fields_in_scope
        .iter()
        .find(|f| f.ty.inner_named().is_leaf())
    {
      let alias = self.fresh_alias();
      let args = self.gen_args(&f.args);
      let dirs = self.gen_bool_directive();
      lines.push(format!("...{dirs} {{ {alias}: {}{args} }}", f.name));
    }

    // Named fragment spread (~35% when allowed and under fragment budget).
    if allow_fragments && depth < 2 && self.fragments.len() < 3 && self.rng.gen_bool(1, 3) {
      let frag_name = format!("F{}", self.next_frag);
      self.next_frag += 1;
      let (cond_ty, cond_fields) = self.pick_possible_fragment_type(scope, fields_in_scope);
      let cond_name = cond_ty.name().to_owned();
      let body = self.gen_selection_set(&cond_ty, &cond_fields, depth + 1, false);
      let frag_dir = if self.rng.gen_bool(1, 5) {
        " @mark(n: 3)"
      } else {
        ""
      };
      self.fragments.push((
        frag_name.clone(),
        format!("fragment {frag_name} on {cond_name}{frag_dir} {body}"),
      ));
      self.used_frags.insert(frag_name.clone());
      let dirs = self.gen_bool_directive();
      lines.push(format!("...{frag_name}{dirs}"));
    }

    if lines.is_empty() {
      lines.push("__typename".to_owned());
    }

    format!("{{\n  {}\n}}", lines.join("\n  "))
  }

  /// Appends one focused spec-corner pattern at Query root: skipped-first key order, disjoint
  /// concrete-type merging, reordered argument/input merging, recursive composite merging, empty
  /// collected selection set, diamond fragments, or nested variable default/null coercion.
  fn append_root_corner_pattern(&mut self, lines: &mut Vec<String>, allow_fragments: bool) {
    match self.rng.gen_range(11) {
      0 => {
        // Skipped-first-occurrence key ordering (§6.3): `k` must land AFTER `mid`!
        let k = self.fresh_alias();
        let mid = self.fresh_alias();
        lines.push(format!("{k}: ping @skip(if: true)"));
        lines.push(format!("{mid}: count"));
        lines.push(format!("{k}: ping @skip(if: false)"));
      }
      1 => {
        // Disjoint concrete-type merging (§5.3.2): different fields with same type `String`,
        // and same field with different arguments on disjoint types Alpha vs Beta!
        let k_same_ty = self.fresh_alias();
        let k_diff_arg = self.fresh_alias();
        let outer = self.fresh_alias();
        lines.push(format!(
          "{outer}: node {{ ... on Alpha {{ {k_same_ty}: label {k_diff_arg}: meta(k: \"a\") }} ... on Beta {{ {k_same_ty}: conflict {k_diff_arg}: meta(k: \"b\") }} }}"
        ));
      }
      2 => {
        // Reordered arguments and reordered input object fields must merge (§5.3.2).
        let k = self.fresh_alias();
        lines.push(format!(
          "{k}: echo(i: 1, ok: false, filter: {{ req: 2, tag: \"a\" }})"
        ));
        lines.push(format!(
          "{k}: echo(filter: {{ tag: \"a\", req: 2 }}, ok: false, i: 1)"
        ));
      }
      3 => {
        // Recursive merged composite object preserves exact sub-field order.
        let obj_k = self.fresh_alias();
        let sub1 = self.fresh_alias();
        let sub2 = self.fresh_alias();
        lines.push(format!("{obj_k}: alpha {{ {sub1}: id }}"));
        lines.push(format!("{obj_k}: alpha {{ {sub2}: num }}"));
      }
      4 => {
        // All sub-selections skipped => empty collected object `{}`.
        let empty_k = self.fresh_alias();
        lines.push(format!("{empty_k}: alpha {{ id @skip(if: true) }}"));
      }
      5 if allow_fragments && self.fragments.len() <= 1 => {
        // Diamond fragment spreads: F_a and F_b both spread F_leaf (§6.3 visitedFragments).
        let leaf = format!("F{}", self.next_frag);
        self.next_frag += 1;
        let left = format!("F{}", self.next_frag);
        self.next_frag += 1;
        let right = format!("F{}", self.next_frag);
        self.next_frag += 1;
        let a1 = self.fresh_alias();
        let a2 = self.fresh_alias();
        let a3 = self.fresh_alias();
        self.fragments.push((
          leaf.clone(),
          format!("fragment {leaf} on Query {{ {a1}: ping }}"),
        ));
        self.fragments.push((
          left.clone(),
          format!("fragment {left} on Query {{ ...{leaf} {a2}: count }}"),
        ));
        self.fragments.push((
          right.clone(),
          format!("fragment {right} on Query {{ ...{leaf} {a3}: active }}"),
        ));
        self.used_frags.insert(leaf);
        self.used_frags.insert(left.clone());
        self.used_frags.insert(right.clone());
        lines.push(format!("...{left}"));
        lines.push(format!("...{right}"));
      }
      6 => {
        // Omitted variable vs explicit null variable inside input object with field default (§3.10),
        // or nullable-with-default variable explicitly passed `null` into non-null input field (§6.4.1).
        let k = self.fresh_alias();
        if self.rng.gen_bool(1, 2) {
          let json_val = if self.rng.gen_bool(1, 2) {
            None
          } else {
            Some(serde_json::Value::Null)
          };
          let v = self.add_var(TypeRef::named(NamedType::String), None, json_val);
          self.mark_var_used(&v);
          lines.push(format!("{k}: echo(filter: {{ req: 1, tag: ${v} }})"));
        } else {
          let json_val = if self.rng.gen_bool(1, 2) {
            Some(serde_json::Value::Null)
          } else {
            None
          };
          let v = self.add_var(
            TypeRef::named(NamedType::Int),
            Some("5".to_owned()),
            json_val,
          );
          self.mark_var_used(&v);
          lines.push(format!("{k}: echo(filter: {{ req: ${v} }})"));
        }
      }
      7 => {
        // Nullable variable WITHOUT default at non-null argument WITH schema default (`reqDef: Int! = 5`):
        // VALID under §5.8.5! Omitted -> uses default 5; explicit `null` -> §6.4.1 field error!
        let k = self.fresh_alias();
        let json_val = match self.rng.gen_range(3) {
          0 => None,
          1 => Some(serde_json::Value::Null),
          _ => Some(serde_json::json!(9)),
        };
        let v = self.add_var(TypeRef::named(NamedType::Int), None, json_val);
        self.mark_var_used(&v);
        lines.push(format!("{k}: echo(reqDef: ${v})"));
      }
      8 => {
        // Nullable-with-default variable passed `null` vs omitted at `__type(name: String!)` (§4.4 / §6.4.1).
        let k = self.fresh_alias();
        let json_val = match self.rng.gen_range(3) {
          0 => None,
          1 => Some(serde_json::Value::Null),
          _ => Some(serde_json::json!("Beta")),
        };
        let v = self.add_var(
          TypeRef::named(NamedType::String),
          Some("\"Alpha\"".to_owned()),
          json_val,
        );
        self.mark_var_used(&v);
        lines.push(format!("{k}: __type(name: ${v}) {{ name kind }}"));
      }
      9 => {
        // Typeless inline fragment on a Union (`... { __typename }`) -> VALID!
        let k = self.fresh_alias();
        let t = self.fresh_alias();
        lines.push(format!("{k}: result {{ ... {{ {t}: __typename }} }}"));
      }
      _ => {
        // Nullable-with-default boolean variable passed `null` or omitted at `@skip(if: $v)`.
        let k = self.fresh_alias();
        let json_val = match self.rng.gen_range(3) {
          0 => None,
          1 => Some(serde_json::json!(true)),
          _ => Some(serde_json::Value::Null),
        };
        let v = self.add_var(
          TypeRef::named(NamedType::Boolean),
          Some("false".to_owned()),
          json_val,
        );
        self.mark_var_used(&v);
        lines.push(format!("{k}: ping @skip(if: ${v})"));
      }
    }
  }

  fn gen_subselection(
    &mut self,
    target: &NamedType,
    depth: usize,
    allow_fragments: bool,
  ) -> String {
    let fields: Vec<FieldDef> = match target {
      NamedType::Object(n) => self
        .schema
        .object(n)
        .map(|o| o.fields.clone())
        .unwrap_or_default(),
      NamedType::Interface(n) => self
        .schema
        .interface(n)
        .map(|i| i.fields.clone())
        .unwrap_or_default(),
      NamedType::Union(_) => Vec::new(),
      _ => Vec::new(),
    };
    self.gen_selection_set(target, &fields, depth, allow_fragments)
  }

  fn pick_possible_fragment_type(
    &mut self,
    scope: &NamedType,
    scope_fields: &[FieldDef],
  ) -> (NamedType, Vec<FieldDef>) {
    let possible = self.schema.possible_objects(scope);
    if !possible.is_empty() && self.rng.gen_bool(1, 2) {
      let obj = (*self.rng.choose(&possible)).clone();
      return (NamedType::Object(obj.name.clone()), obj.fields);
    }
    // Interface-on-interface overlapping spread: `Node` <-> `Tagged` (overlap on `Beta`).
    if matches!(scope, NamedType::Interface(n) if n == "Node")
      && self.rng.gen_bool(1, 2)
      && let Some(tagged) = self.schema.interface("Tagged")
    {
      return (
        NamedType::Interface("Tagged".to_owned()),
        tagged.fields.clone(),
      );
    }
    if let NamedType::Object(obj_name) = scope
      && let Some(obj) = self.schema.object(obj_name)
      && !obj.implements.is_empty()
      && self.rng.gen_bool(1, 2)
    {
      let iface_name = self.rng.choose(&obj.implements).clone();
      if let Some(iface) = self.schema.interface(&iface_name) {
        return (
          NamedType::Interface(iface.name.clone()),
          iface.fields.clone(),
        );
      }
    }
    (scope.clone(), scope_fields.to_vec())
  }

  fn gen_introspection_line(&mut self) -> String {
    let alias = self.fresh_alias();
    match self.rng.gen_range(4) {
      0 => format!(
        "{alias}: __schema {{ queryType {{ name }} mutationType {{ name }} subscriptionType {{ name }} }}"
      ),
      1 => {
        let type_name = *self.rng.choose(&[
          "Alpha",
          "Beta",
          "Node",
          "Status",
          "SearchResult",
          "Choice",
          "Patch",
          "NoSuch",
        ]);
        let inc = if self.rng.gen_bool(1, 2) {
          "true"
        } else {
          "false"
        };
        format!(
          "{alias}: __type(name: \"{type_name}\") {{ name kind isOneOf possibleTypes {{ name }} interfaces {{ name }} fields(includeDeprecated: {inc}) {{ name isDeprecated deprecationReason args(includeDeprecated: {inc}) {{ name defaultValue }} }} inputFields(includeDeprecated: {inc}) {{ name defaultValue isDeprecated }} enumValues(includeDeprecated: {inc}) {{ name isDeprecated deprecationReason }} }}"
        )
      }
      2 => {
        let inc_val = if self.rng.gen_bool(1, 2) {
          Some(serde_json::json!(true))
        } else {
          None
        };
        let v_inc = self.add_var(TypeRef::named(NamedType::Boolean), None, inc_val);
        self.mark_var_used(&v_inc);
        format!(
          "{alias}: __type(name: \"Alpha\") {{ name fields(includeDeprecated: ${v_inc}) {{ name isDeprecated }} }}"
        )
      }
      _ => {
        let str_req = TypeRef::non_null(TypeRef::named(NamedType::String));
        if let Some(v) = self.pick_compatible_var(&str_req, false) {
          format!("{alias}: __type(name: ${v}) {{ name kind }}")
        } else {
          format!(
            "{alias}: __type(name: \"Filter\") {{ name kind inputFields {{ name defaultValue }} }}"
          )
        }
      }
    }
  }
}

/// GraphQL §5.8.5 `IsVariableUsageAllowed` check used by the valid generator so we never emit an
/// accidental §5.8.5 violation on a valid seed.
fn is_var_usage_allowed(
  var_ty: &TypeRef,
  var_has_default: bool,
  loc_ty: &TypeRef,
  loc_has_default: bool,
) -> bool {
  if loc_ty.is_non_null() && !var_ty.is_non_null() {
    if !var_has_default && !loc_has_default {
      return false;
    }
    if let TypeRef::NonNull(inner) = loc_ty {
      return are_types_compatible(var_ty, inner);
    }
  }
  are_types_compatible(var_ty, loc_ty)
}

fn are_types_compatible(var_ty: &TypeRef, loc_ty: &TypeRef) -> bool {
  match (var_ty, loc_ty) {
    (TypeRef::NonNull(v), TypeRef::NonNull(l)) => are_types_compatible(v, l),
    (TypeRef::NonNull(v), l) => are_types_compatible(v, l),
    (TypeRef::List(v), TypeRef::List(l)) => are_types_compatible(v, l),
    (TypeRef::Named(v), TypeRef::Named(l)) => v == l,
    _ => false,
  }
}

/// Generates a rich valid plain-GraphQL program (~70% of seeds).
fn generate_valid_program(seed: u64, rng: &mut Rng, use_fast_read: bool) -> Program {
  let schema = gen_schema(rng, None, None, false, false);
  let world = gen_world(rng, &schema);

  let op_kind = match rng.gen_range(10) {
    0..=5 => OpKind::Query,
    6..=8 if schema.mutation_fields.is_some() => OpKind::Mutation,
    9 if schema.subscription_fields.is_some() => OpKind::Subscription,
    _ => OpKind::Query,
  };

  let mut dg = DocGen::new(rng, &schema);

  let num_candidate_vars = dg.rng.gen_range(5);
  for _ in 0..num_candidate_vars {
    match dg.rng.gen_range(9) {
      0 => {
        let with_def = dg.rng.gen_bool(1, 2);
        let non_null = dg.rng.gen_bool(1, 3);
        let ty = if non_null {
          TypeRef::non_null(TypeRef::named(NamedType::Int))
        } else {
          TypeRef::named(NamedType::Int)
        };
        let def = with_def.then(|| dg.rng.gen_i32(1, 9).to_string());
        let val = if non_null && !with_def {
          Some(serde_json::json!(dg.rng.gen_i32(-5, 20)))
        } else {
          match dg.rng.gen_range(4) {
            0 => None,
            1 if !non_null => Some(serde_json::Value::Null),
            _ => Some(serde_json::json!(dg.rng.gen_i32(-5, 20))),
          }
        };
        dg.add_var(ty, def, val);
      }
      1 => {
        let with_def = dg.rng.gen_bool(1, 2);
        let ty = if with_def {
          TypeRef::named(NamedType::Boolean)
        } else {
          TypeRef::non_null(TypeRef::named(NamedType::Boolean))
        };
        let def = with_def.then(|| "false".to_owned());
        let val = if with_def && dg.rng.gen_bool(1, 3) {
          None
        } else {
          Some(serde_json::json!(dg.rng.gen_bool(1, 2)))
        };
        dg.add_var(ty, def, val);
      }
      2 => {
        let ty = if dg.rng.gen_bool(1, 2) {
          TypeRef::non_null(TypeRef::named(NamedType::String))
        } else {
          TypeRef::named(NamedType::String)
        };
        let s = *dg.rng.choose(&["Alpha", "Beta", "hello", "Node"]);
        dg.add_var(ty, None, Some(serde_json::json!(s)));
      }
      3 => {
        let ty = TypeRef::list(TypeRef::non_null(TypeRef::named(NamedType::Int)));
        let val = match dg.rng.gen_range(4) {
          0 => Some(serde_json::json!(42)),
          1 => Some(serde_json::json!([1, 2, 3])),
          2 => Some(serde_json::Value::Null),
          _ => None,
        };
        dg.add_var(ty, None, val);
      }
      4 => {
        // Multi-level list coercion in variables (`[[Int]]` receiving `5`, `[5]`, `[null]`, `[[1, 2]]`)!
        let ty = TypeRef::list(TypeRef::list(TypeRef::named(NamedType::Int)));
        let val = match dg.rng.gen_range(5) {
          0 => Some(serde_json::json!(5)),
          1 => Some(serde_json::json!([5])),
          2 => Some(serde_json::json!([null])),
          3 => Some(serde_json::json!([[1, null], []])),
          _ => None,
        };
        dg.add_var(ty, None, val);
      }
      5 => {
        let ty = TypeRef::named(NamedType::InputObject("Filter".to_owned()));
        let val = if dg.rng.gen_bool(1, 4) {
          None
        } else {
          Some(serde_json::json!({ "req": dg.rng.gen_i32(1, 10), "tag": "vtag" }))
        };
        dg.add_var(ty, None, val);
      }
      6 => {
        let ty = TypeRef::named(NamedType::Enum("Status".to_owned()));
        let st = *dg.rng.choose(&["OPEN", "CLOSED", "PENDING"]);
        dg.add_var(ty, None, Some(serde_json::json!(st)));
      }
      7 => {
        let ty = TypeRef::non_null(TypeRef::named(NamedType::Id));
        let id = *dg.rng.choose(SAMPLE_IDS);
        dg.add_var(ty, None, Some(serde_json::json!(id)));
      }
      _ => {
        if dg.schema.input_object("Choice").is_some() {
          let ty = TypeRef::named(NamedType::InputObject("Choice".to_owned()));
          let val = match dg.rng.gen_range(3) {
            0 => Some(serde_json::json!({ "byId": "id-1" })),
            1 => Some(serde_json::json!({ "byCode": 9 })),
            _ => None,
          };
          dg.add_var(ty, None, val);
        }
      }
    }
  }

  let (body, validate_only) = match op_kind {
    OpKind::Query => {
      let q_fields = dg.schema.query_fields.clone();
      let mut sel =
        dg.gen_selection_set(&NamedType::Object("Query".to_owned()), &q_fields, 0, true);
      if dg.rng.gen_bool(1, 3) {
        let intro = dg.gen_introspection_line();
        if let Some(pos) = sel.rfind('}') {
          sel.insert_str(pos, &format!("  {intro}\n"));
        }
      }
      (sel, false)
    }
    OpKind::Mutation => {
      let m_fields = dg.schema.mutation_fields.clone().expect("mutation exists");
      let mut lines = Vec::new();
      if dg.rng.gen_bool(1, 3) {
        lines.push("__typename".to_owned());
      }
      let n = 2 + dg.rng.gen_range(3);
      for _ in 0..n {
        let f = dg.rng.choose(&m_fields).clone();
        let alias = dg.fresh_alias();
        let args = dg.gen_args(&f.args);
        let dirs = dg.gen_bool_directive();
        if f.ty.inner_named().is_composite() {
          let sub = dg.gen_subselection(f.ty.inner_named(), 1, true);
          lines.push(format!("{alias}: {}{args}{dirs} {sub}", f.name));
        } else {
          lines.push(format!("{alias}: {}{args}{dirs}", f.name));
        }
      }
      (format!("{{\n  {}\n}}", lines.join("\n  ")), false)
    }
    OpKind::Subscription => {
      let s_fields = dg
        .schema
        .subscription_fields
        .clone()
        .expect("subscription exists");
      match dg.rng.gen_range(5) {
        0 => {
          // Two merged selections collecting one single root response field (§5.2.4.1 VALID!).
          ("{\n  ticks\n  ticks\n}".to_owned(), true)
        }
        1 => {
          // Single root field through a named fragment spread (§5.2.4.1 VALID!).
          let frag = format!("F{}", dg.next_frag);
          dg.next_frag += 1;
          dg.fragments.push((
            frag.clone(),
            format!("fragment {frag} on Subscription {{ ticks }}"),
          ));
          dg.used_frags.insert(frag.clone());
          (format!("{{\n  ...{frag}\n}}"), true)
        }
        _ => {
          let f = dg.rng.choose(&s_fields).clone();
          let args = dg.gen_args(&f.args);
          let line = if f.ty.inner_named().is_composite() {
            let sub = dg.gen_subselection(f.ty.inner_named(), 1, true);
            format!("{}{args} {sub}", f.name)
          } else {
            format!("{}{args}", f.name)
          };
          (format!("{{\n  {line}\n}}"), true)
        }
      }
    }
  };

  let used_vars: Vec<VarDecl> = dg.vars.into_iter().filter(|v| v.used).collect();
  let mut vars_obj = serde_json::Map::new();
  let var_decls: Vec<String> = used_vars
    .iter()
    .map(|v| {
      if let Some(jv) = &v.json_value {
        vars_obj.insert(v.name.clone(), jv.clone());
      }
      let def = v
        .default_sdl
        .as_ref()
        .map(|d| format!(" = {d}"))
        .unwrap_or_default();
      format!("${}: {}{def}{}", v.name, v.ty.to_sdl(), v.directives)
    })
    .collect();
  let var_header = if var_decls.is_empty() {
    String::new()
  } else {
    format!("({})", var_decls.join(", "))
  };

  let op_dir = if dg.rng.gen_bool(1, 5) {
    " @mark(n: 4)"
  } else {
    ""
  };

  let multi_op = !validate_only && dg.rng.gen_bool(1, 5);
  let (op_header, operation_name, extra_op) = if multi_op {
    let op_name = match op_kind {
      OpKind::Query => "RunQ",
      OpKind::Mutation => "RunM",
      OpKind::Subscription => "RunS",
    };
    (
      format!("{} {op_name}{var_header}{op_dir} ", op_kind.as_str()),
      Some(op_name.to_owned()),
      "\n\nquery HelperOp { ping }\n".to_owned(),
    )
  } else if op_kind == OpKind::Query
    && var_header.is_empty()
    && op_dir.is_empty()
    && dg.rng.gen_bool(1, 3)
  {
    (String::new(), None, String::new())
  } else if dg.rng.gen_bool(1, 2) {
    let op_name = "MainOp";
    (
      format!("{} {op_name}{var_header}{op_dir} ", op_kind.as_str()),
      if dg.rng.gen_bool(1, 2) {
        Some(op_name.to_owned())
      } else {
        None
      },
      String::new(),
    )
  } else {
    (
      format!("{}{var_header}{op_dir} ", op_kind.as_str()),
      None,
      String::new(),
    )
  };

  let mut doc = format!("{op_header}{body}{extra_op}");
  for (_, fdef) in dg.fragments {
    doc.push_str("\n\n");
    doc.push_str(&fdef);
  }

  Program {
    seed,
    schema_sdl: schema.to_sdl(),
    document: doc,
    operation_kind: op_kind,
    operation_name,
    variables_json: serde_json::Value::Object(vars_obj).to_string(),
    world,
    validate_only,
    use_fast_read,
    intended_fault: None,
  }
}
