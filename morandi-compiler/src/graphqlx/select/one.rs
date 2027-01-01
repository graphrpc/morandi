//! Which types GraphQL has once, though a program spells them in several ways.
//!
//! `type Page<T> { items: [T!]! }` reads its parameter as `T!` alone, so [`Shows`] makes one
//! `PageUser` of `Page<User>` and `Page<User!>`: a server gives the values of both that one name,
//! and a fragment on either is a fragment on it.
//!
//! What an answer gets, and where a fragment can stand, is asked of types as GraphQL tells them
//! apart: each is taken in **one spelling, without each `!` of an argument that says nothing,** at
//! any depth. Two are one when their ids are equal, and nothing compares them otherwise.

use std::{collections::BTreeMap, vec, vec::Vec};

use crate::graphqlx::{
  id::{DefId, TyId},
  model::{ModelBuilder, Shape},
  shows::Shows,
  types::{Stop, TyCursor},
};

use super::{Budget, Select};

/// The one spelling of each type that was asked for.
#[derive(Default)]
pub(super) struct Ones {
  /// Which arguments' `!` tells two types apart, once a type that has arguments was asked for.
  shows: Option<Shows>,
  /// The spelling of each type that is made of others, by the type.
  known: BTreeMap<TyId, TyId>,
}

impl Ones {
  /// The one spelling of `ty`. What a type is made of is looked at once, and each part is paid for.
  fn of(
    &mut self,
    builder: &mut ModelBuilder,
    budget: &Budget,
    non_zero: Option<DefId>,
    ty: TyId,
  ) -> Result<TyId, Stop> {
    if !is_made(builder, ty) {
      return Ok(ty);
    }
    if let Some(&known) = self.known.get(&ty) {
      return Ok(known);
    }
    let mut frames = vec![TyCursor { ty, next: 0 }];
    while let Some(frame) = frames.last_mut() {
      let node = frame.ty;
      let part = match builder.ty_shape(node) {
        Some(Shape::Named(_)) => builder.ty_args(node).get(frame.next as usize).copied(),
        Some(Shape::List(element)) => (frame.next == 0).then_some(element),
        Some(Shape::Param(_) | Shape::Unresolved) | None => None,
      };
      if let Some(part) = part {
        frame.next = frame.next.saturating_add(1);
        budget.pay()?;
        if is_made(builder, part) && !self.known.contains_key(&part) {
          frames.push(TyCursor { ty: part, next: 0 });
        }
        continue;
      }
      frames.pop();
      let one = self.made(builder, budget, non_zero, node)?;
      self.known.insert(node, one);
    }
    Ok(self.part(ty))
  }

  /// Which arguments' `!` tells two types apart.
  fn shows(&mut self, builder: &ModelBuilder, non_zero: Option<DefId>) -> &Shows {
    self
      .shows
      .get_or_insert_with(|| Shows::of(builder.so_far(), non_zero))
  }

  /// The spelling of `part`, when it is known, or is made of nothing.
  fn part(&self, part: TyId) -> TyId {
    self.known.get(&part).copied().unwrap_or(part)
  }

  /// The one spelling of `node`, which is made of others whose spellings are known.
  fn made(
    &mut self,
    builder: &mut ModelBuilder,
    budget: &Budget,
    non_zero: Option<DefId>,
    node: TyId,
  ) -> Result<TyId, Stop> {
    let non_null = builder.ty_non_null(node);
    let def = match builder.ty_shape(node) {
      Some(Shape::List(element)) => {
        let one = self.part(element);
        return Ok(if one == element {
          node
        } else {
          builder.intern_list(one, non_null)
        });
      }
      Some(Shape::Named(def)) => def,
      Some(Shape::Param(_) | Shape::Unresolved) | None => return Ok(node),
    };
    // The element of a set and the key of a map are never written without their `!`.
    let keyed = builder.def_collection(def).is_some();
    let written = builder.ty_args(node).to_vec();
    let mut args: Vec<TyId> = Vec::with_capacity(written.len());
    for (index, &argument) in (0..).zip(&written) {
      let mut one = self.part(argument);
      let says = self.shows(builder, non_zero).shows(def, index);
      if builder.ty_non_null(one) && !says && !(keyed && index == 0) {
        budget.pay_for(builder.ty_args(one).len())?;
        one = builder.intern_nullness(one, false);
      }
      args.push(one);
    }
    Ok(if args == written {
      node
    } else {
      builder.intern_named(def, &args, non_null)
    })
  }
}

/// Whether `ty` is made of others: a list, and a type that has arguments. Any other has one
/// spelling.
fn is_made(builder: &ModelBuilder, ty: TyId) -> bool {
  matches!(builder.ty_shape(ty), Some(Shape::List(_))) || !builder.ty_args(ty).is_empty()
}

impl Select<'_, '_, '_, '_> {
  /// `ty` in the one spelling of all types that GraphQL does not tell apart from it.
  pub(super) fn one(&mut self, ty: TyId) -> Result<TyId, Stop> {
    let (builder, budget) = (&mut *self.builder, &self.budget);
    self.ones.of(builder, budget, self.keys.non_zero, ty)
  }

  /// Whether the `!` of the argument for `def`'s type parameter `index` tells two types apart.
  pub(super) fn shows(&mut self, def: DefId, index: u32) -> bool {
    let shows = self.ones.shows(self.builder, self.keys.non_zero);
    shows.shows(def, index)
  }
}
