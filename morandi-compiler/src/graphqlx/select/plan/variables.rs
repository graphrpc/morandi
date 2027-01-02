//! The variables that a document uses and does not declare where it uses them: those of fragments,
//! which the operation that reaches the fragment declares.

use std::{
  collections::{BTreeMap, BTreeSet},
  vec,
  vec::Vec,
};

use crate::graphqlx::{
  coerce::{Allowed, allowed},
  id::{DefId, MemberId, Sym, TyId},
  model::{Executable, Stored},
  positions::Class,
  raw::RawVariable,
  types::Stop,
};

use super::{super::Spreads, Planner};

impl Planner<'_, '_, '_, '_, '_> {
  /// Whether each variable that `executable`, at `index` among the operations and fragments, uses
  /// is one that it has: an operation declares its own and those of the fragments that it reaches
  /// by `spreads`, each of a type that fits; and a fragment of a library uses none. What is wrong
  /// is reported, a name once for each operation; but for the type of a variable, which is refused
  /// where it is written.
  pub(super) fn variables(
    &mut self,
    executable: &Executable,
    index: u32,
    spreads: &Spreads,
  ) -> Result<bool, Stop> {
    let def = executable.def;
    let mut fine = true;
    let mut missing: BTreeSet<Sym> = BTreeSet::new();
    if executable.operation.is_none() {
      if self.select.in_root(def) {
        return Ok(true);
      }
      for variable in self.used(def)? {
        if variable.declared.is_none() {
          fine = false;
          if missing.insert(variable.name) {
            self.select.of_nobody(&variable);
          }
        }
      }
      return Ok(fine);
    }
    let mut declared: BTreeMap<Sym, Option<(MemberId, TyId)>> = BTreeMap::new();
    for variable in self.select.builder.def_members(def) {
      let ty = self.given_as(variable)?;
      fine &= ty.is_some();
      if let Some(name) = self.select.builder.member_name(variable) {
        declared
          .entry(name)
          .or_insert(ty.map(|ty: TyId| (variable, ty)));
      }
    }
    let mut reached: BTreeSet<u32> = BTreeSet::new();
    let mut next = vec![index];
    while let Some(at) = next.pop() {
      if !reached.insert(at) {
        continue;
      }
      let Some(of) = self.select.builder.executable(at as usize) else {
        continue;
      };
      // A library's operation is refused whole, and what its fragment uses is said there.
      if !self.select.in_root(of.def) {
        continue;
      }
      for variable in self.used(of.def)? {
        // One that its own definition declares is judged where its value is made.
        if variable.declared.is_some() {
          continue;
        }
        let Some(&own) = declared.get(&variable.name) else {
          fine = false;
          if missing.insert(variable.name) {
            self.select.not_declared(def, &variable);
          }
          continue;
        };
        // What one of a refused type is given to is not judged.
        if let Some((own, ty)) = own {
          fine &= self.fits(def, own, ty, &variable)?;
        }
      }
      let edges = spreads.of(at);
      self.select.budget.pay_for(edges.len())?;
      next.extend(edges.iter().rev().map(|edge| edge.to));
    }
    Ok(fine)
  }

  /// The variables that `def`, an operation or a fragment, writes in what it gives.
  fn used(&self, def: DefId) -> Result<Vec<RawVariable>, Stop> {
    let used = self.select.uses(def);
    self.select.budget.pay_for(used.len())?;
    Ok(used.to_vec())
  }

  /// The type of the variable `own`: `None` when nobody knows it, or no value can be given as one of
  /// it, which is refused where that is declared.
  fn given_as(&mut self, own: MemberId) -> Result<Option<TyId>, Stop> {
    let builder = &*self.select.builder;
    let ty = builder
      .member_ty(own)
      .and_then(|ty| builder.occurrence(ty)?.ty);
    if let Some(ty) = ty
      && self.is_known(ty)
      && self.select.fits(ty, Class::Input)?
    {
      return Ok(Some(ty));
    }
    if let Some(at) = self.select.builder.member_location(own) {
      self.select.held_back.pass_over_value(at);
    }
    Ok(None)
  }

  /// Whether the variable `own` of the operation `def`, of the type `ty`, fits where a fragment uses
  /// it, as `used` says: one that does not is reported.
  fn fits(
    &mut self,
    def: DefId,
    own: MemberId,
    ty: TyId,
    used: &RawVariable,
  ) -> Result<bool, Stop> {
    let Some(wanted) = used.wanted else {
      return Ok(true);
    };
    let builder = &*self.select.builder;
    let has_value = builder
      .member_default(own)
      .is_some_and(|value| !matches!(builder.value_stored(value), Stored::Null));
    let steps = self.select.budget.steps();
    let (types, non_zero) = (&mut *self.select.types, self.select.keys.non_zero);
    let shows = |def: DefId, index: u32| types.shows(builder, non_zero).shows(def, index);
    let answer = allowed(builder, steps, shows, ty, has_value, &wanted)?;
    if matches!(answer, Allowed::Yes) {
      return Ok(true);
    }
    self
      .select
      .does_not_fit(def, own, used, ty, &wanted, answer);
    Ok(false)
  }
}
