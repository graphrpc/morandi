//! Seeded declarative `ResolverWorld` generator.

use std::collections::BTreeMap;

use super::{DYADIC_FLOATS, SAMPLE_IDS, SAMPLE_STRINGS};
use crate::{
  model::{FieldPlan, NamedType, ObjInstance, ResolverWorld, SchemaSpec, TypeRef, WorldVal},
  rng::Rng,
};

/// Generates a rich declarative [`ResolverWorld`] matching `schema`, including nullable errors,
/// non-null bubbling failures, bad leaf coercions, abstract-type/list-shape runtime errors,
/// nested list elements, and serial mutation steps.
pub(super) fn gen_world(rng: &mut Rng, schema: &SchemaSpec) -> ResolverWorld {
  let mut objects = Vec::with_capacity(5);
  let alpha_indices = [0usize, 1usize];
  let beta_indices = [2usize, 3usize];
  let node_indices = [0usize, 1, 2, 3];
  let tagged_indices = [2usize, 3, 4];
  let union_indices = [0usize, 1, 2, 3, 4];

  for (idx, type_name) in ["Alpha", "Alpha", "Beta", "Beta", "Gamma"]
    .iter()
    .enumerate()
  {
    let obj_def = schema.object(type_name).expect("object exists in schema");
    let mut fields = BTreeMap::new();
    for f in &obj_def.fields {
      let plan = if f.name == "echo" || f.name == "meta" {
        if rng.gen_bool(1, 14) {
          FieldPlan::Error(format!("err_{type_name}_{}_{idx}", f.name))
        } else {
          FieldPlan::EchoArgs {
            prefix: format!("{type_name}{idx}.{}", f.name),
          }
        }
      } else {
        gen_field_plan(
          rng,
          schema,
          &f.ty,
          &format!("{type_name}{idx}.{}", f.name),
          &alpha_indices,
          &beta_indices,
          &node_indices,
          &tagged_indices,
          &union_indices,
        )
      };
      fields.insert(f.name.clone(), plan);
    }
    objects.push(ObjInstance {
      type_name: (*type_name).to_owned(),
      fields,
    });
  }

  let mut query = BTreeMap::new();
  for f in &schema.query_fields {
    let plan = match f.name.as_str() {
      "echo" | "need" => {
        if rng.gen_bool(1, 16) {
          FieldPlan::Error(format!("q_err_{}", f.name))
        } else {
          FieldPlan::EchoArgs {
            prefix: format!("Q.{}", f.name),
          }
        }
      }
      "boom" => {
        if rng.gen_bool(1, 2) {
          FieldPlan::Error("root_boom".to_owned())
        } else {
          FieldPlan::Value(WorldVal::Null)
        }
      }
      "softBoom" => FieldPlan::Error("soft_boom".to_owned()),
      _ => gen_field_plan(
        rng,
        schema,
        &f.ty,
        &format!("Q.{}", f.name),
        &alpha_indices,
        &beta_indices,
        &node_indices,
        &tagged_indices,
        &union_indices,
      ),
    };
    query.insert(f.name.clone(), plan);
  }

  let mut mutation = BTreeMap::new();
  if let Some(m_fields) = &schema.mutation_fields {
    for f in m_fields {
      let plan = match f.name.as_str() {
        "stepA" => {
          if rng.gen_bool(1, 8) {
            FieldPlan::MutationError {
              message: "mut_err_a".to_owned(),
            }
          } else {
            FieldPlan::MutationStep {
              base: rng.gen_i32(-5, 20),
            }
          }
        }
        "stepB" => {
          if rng.gen_bool(1, 7) {
            FieldPlan::MutationError {
              message: "mut_err_b".to_owned(),
            }
          } else {
            FieldPlan::MutationEcho {
              prefix: "M.stepB".to_owned(),
            }
          }
        }
        "stepC" => FieldPlan::MutationStep {
          base: rng.gen_i32(10, 50),
        },
        "touch" => {
          let target = *rng.choose(&alpha_indices);
          if rng.gen_bool(1, 6) {
            FieldPlan::Value(WorldVal::Null)
          } else {
            FieldPlan::Value(WorldVal::ObjRef(target))
          }
        }
        _ => FieldPlan::Value(WorldVal::Null),
      };
      mutation.insert(f.name.clone(), plan);
    }
  }

  ResolverWorld {
    query,
    mutation,
    objects,
  }
}

#[allow(clippy::too_many_arguments)]
fn gen_field_plan(
  rng: &mut Rng,
  schema: &SchemaSpec,
  ty: &TypeRef,
  label: &str,
  alpha_indices: &[usize],
  beta_indices: &[usize],
  node_indices: &[usize],
  tagged_indices: &[usize],
  union_indices: &[usize],
) -> FieldPlan {
  let err_chance = if ty.is_non_null() { (1, 20) } else { (1, 10) };
  if rng.gen_bool(err_chance.0, err_chance.1) {
    return FieldPlan::Error(format!("err_{label}"));
  }
  FieldPlan::Value(gen_world_val(
    rng,
    schema,
    ty,
    alpha_indices,
    beta_indices,
    node_indices,
    tagged_indices,
    union_indices,
    0,
  ))
}

#[allow(clippy::too_many_arguments)]
fn gen_world_val(
  rng: &mut Rng,
  schema: &SchemaSpec,
  ty: &TypeRef,
  alpha_indices: &[usize],
  beta_indices: &[usize],
  node_indices: &[usize],
  tagged_indices: &[usize],
  union_indices: &[usize],
  depth: usize,
) -> WorldVal {
  match ty {
    TypeRef::NonNull(inner) => {
      if rng.gen_bool(1, 25) {
        return WorldVal::Null;
      }
      gen_world_val_non_null(
        rng,
        schema,
        inner,
        alpha_indices,
        beta_indices,
        node_indices,
        tagged_indices,
        union_indices,
        depth,
      )
    }
    other => {
      if rng.gen_bool(1, 5) {
        return WorldVal::Null;
      }
      gen_world_val_non_null(
        rng,
        schema,
        other,
        alpha_indices,
        beta_indices,
        node_indices,
        tagged_indices,
        union_indices,
        depth,
      )
    }
  }
}

#[allow(clippy::too_many_arguments)]
fn gen_world_val_non_null(
  rng: &mut Rng,
  schema: &SchemaSpec,
  ty: &TypeRef,
  alpha_indices: &[usize],
  beta_indices: &[usize],
  node_indices: &[usize],
  tagged_indices: &[usize],
  union_indices: &[usize],
  depth: usize,
) -> WorldVal {
  match ty {
    TypeRef::NonNull(inner) => gen_world_val_non_null(
      rng,
      schema,
      inner,
      alpha_indices,
      beta_indices,
      node_indices,
      tagged_indices,
      union_indices,
      depth,
    ),
    TypeRef::List(elem) => {
      // Rarely return a non-list value to test §6.4.3 step 3 list error handling!
      if depth == 0 && rng.gen_bool(1, 50) {
        return WorldVal::Int(999);
      }
      let len = if depth >= 2 { 0 } else { rng.gen_range(4) };
      let mut items = Vec::with_capacity(len);
      for _ in 0..len {
        items.push(gen_world_val(
          rng,
          schema,
          elem,
          alpha_indices,
          beta_indices,
          node_indices,
          tagged_indices,
          union_indices,
          depth + 1,
        ));
      }
      WorldVal::List(items)
    }
    TypeRef::Named(named) => match named {
      NamedType::Int => WorldVal::Int(rng.gen_i32(-20, 40)),
      NamedType::Float => {
        if rng.gen_bool(1, 35) {
          WorldVal::Float(f64::NAN)
        } else {
          WorldVal::Float(*rng.choose(DYADIC_FLOATS))
        }
      }
      NamedType::String => WorldVal::Str((*rng.choose(SAMPLE_STRINGS)).to_owned()),
      NamedType::Boolean => WorldVal::Bool(rng.gen_bool(1, 2)),
      NamedType::Id => WorldVal::Str((*rng.choose(SAMPLE_IDS)).to_owned()),
      NamedType::Enum(name) => {
        if rng.gen_bool(1, 35) {
          WorldVal::Enum("INVALID_ENUM_MEMBER".to_owned())
        } else if let Some(edef) = schema.enum_def(name) {
          WorldVal::Enum(rng.choose(&edef.values).clone())
        } else {
          WorldVal::Null
        }
      }
      NamedType::Object(name) => match name.as_str() {
        "Alpha" => WorldVal::ObjRef(*rng.choose(alpha_indices)),
        "Beta" => WorldVal::ObjRef(*rng.choose(beta_indices)),
        _ => WorldVal::ObjRef(4),
      },
      NamedType::Interface(name) => {
        // Rarely return a non-implementing object to test §6.4.3 ResolveAbstractType refusal!
        if name == "Node" && rng.gen_bool(1, 45) {
          return WorldVal::ObjRef(4); // Gamma does not implement Node!
        }
        if name == "Tagged" {
          WorldVal::ObjRef(*rng.choose(tagged_indices))
        } else {
          WorldVal::ObjRef(*rng.choose(node_indices))
        }
      }
      NamedType::Union(_) => WorldVal::ObjRef(*rng.choose(union_indices)),
      NamedType::InputObject(_) => WorldVal::Null,
    },
  }
}
