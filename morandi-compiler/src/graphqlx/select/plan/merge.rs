//! Whether the fields of one key are one field: draft 5.3.2, asked of groups and not of pairs,
//! which multiply. Two questions, each asked once of each set of fields that stand together:
//!
//! 1. **Of one shape** are all the fields of one key, whatever type each is written on, and so are
//!    all that stand below them, together. Two types have one shape when their lists, their maps,
//!    their `!` and their leaves are the same; of two that something is chosen from, what is chosen
//!    says the rest.
//! 2. **One field with one set of arguments** are those of one key that one value can have, and so
//!    are all that stand below them, together. One value can have those that are written on its own
//!    object type and those that are written on an interface or on a union.
//!
//! A condition is passed over, also one that is known: so the answer is GraphQL's. And two of which
//! something is not known are one, as far as that goes.
//!
//! Two fields have one set of arguments when what they are given is of one value, however it is
//! written; or when it is written alike, which is all that GraphQL asks. That is more: on two types
//! that no value is both of, `1` can be given to an `Int` and to a `Float`.
//!
//! Of three, two can be one with the third and not with each other: `16777217` is one with the same
//! that is given to an `f64`, as it is written, and, where it is given to an `f32`, with `16777216`,
//! of whose value it is there. But either carries over by itself from one field to the next. So all
//! of a group are one where all are of one value, or all are written alike; else some field is of
//! the first one's value and written otherwise, some other is written as that and of another value,
//! and those two are not one.
//!
//! Where the fields of one key in a place are not one, that is said of two of them, and what stands
//! below is asked of those together that are one. It is said at the one that the definition at hand
//! writes, if the other comes by a fragment, and at no field twice: a conflict in a fragment would
//! else be told wherever the fragment is spread.

use std::{
  collections::{BTreeMap, BTreeSet},
  vec,
  vec::Vec,
};

use tokora::diagnostic::Location;

use crate::graphqlx::{
  id::{DefId, SelectionId, Sym, TyId, ValueId},
  model::{
    Collection, DefKind, ModelBuilder, Selected, SelectedField, SelectionArgument, SelectionKind,
    Shape,
    plan::{TEXT_STEP, same_arguments},
  },
  positions::Class,
  raw::{RawKind, RawTree},
  types::Stop,
};

use super::{Field, Meets, Part, Planner, once};

/// How one field of a key stands to another.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Same {
  /// They are one.
  One,
  /// They are one by how they are written alone: what they are given is of two values.
  Alike,
  /// They are one as far as that is known, and the other may be another than the rest.
  Open,
  /// They are not one.
  Two,
}

/// A field with its place in its group.
type Placed = (usize, Field);

/// Two written fields of one key that cannot be one.
#[derive(Clone, Copy)]
pub(in crate::graphqlx::select) struct Conflict {
  /// The one at which it is said.
  pub(in crate::graphqlx::select) here: SelectionId,
  /// The other.
  pub(in crate::graphqlx::select) there: SelectionId,
  /// Whether their values are of two shapes: else they are two fields, or one with two sets of
  /// arguments.
  pub(in crate::graphqlx::select) shapes: bool,
}

impl Planner<'_, '_, '_, '_, '_> {
  /// Whether the fields of one key are one in the braces `whole` of `def`, at every depth: of those
  /// that are not, two are reported. Conditions are to be passed over.
  pub(super) fn merges(&mut self, def: DefId, whole: Part) -> Result<bool, Stop> {
    debug_assert!(self.blind, "a condition says nothing about merging");
    let mut fine = true;
    let mut many = false;
    for shapes in [true, false] {
      // Where each key has one field, neither question has anything to ask.
      if !shapes && !many {
        break;
      }
      // Braces that stand together are asked once. So there is an end to those of a fragment that
      // spreads itself.
      let mut asked: BTreeSet<Vec<Part>> = BTreeSet::new();
      let mut pending = vec![vec![whole]];
      while let Some(parts) = pending.pop() {
        self.select.budget.pay_for(parts.len())?;
        let mut together = parts.clone();
        together.sort_unstable();
        if !asked.insert(together) {
          continue;
        }
        let reached = self.reach(&[], &parts, Meets::All)?;
        let mut below = Vec::new();
        for group in self.by_key(&reached.fields) {
          many |= group.len() > 1;
          // It is said once of a key in a place.
          let mut said = group
            .iter()
            .any(|field| self.told.get(&field.id) == Some(&def));
          let groups = if shapes {
            vec![group]
          } else {
            self.one_value(&group)?
          };
          for group in groups {
            let ones = self.ones(def, group, shapes, &mut said)?;
            fine &= ones.len() < 2;
            for one in ones {
              below.extend(self.below_of(&one)?);
            }
          }
        }
        below.reverse();
        pending.append(&mut below);
      }
    }
    Ok(fine)
  }

  /// `group`, fields of one key in `def`, as those that are one: of one shape when `shapes`, and else
  /// one field with one set of arguments. It is all of it where nothing says that two are not; of
  /// the first two of which something does, that is told, unless it was `said` of the key.
  fn ones(
    &mut self,
    def: DefId,
    group: Vec<Field>,
    shapes: bool,
    said: &mut bool,
  ) -> Result<Vec<Vec<Field>>, Stop> {
    if group.len() < 2 {
      return Ok(vec![group]);
    }
    let ty = |field: &Field| self.selected(field.id).map(|selected| selected.ty());
    let next = group.iter().skip(1);
    let many = shapes
      && group
        .iter()
        .zip(next)
        .any(|(one, next)| ty(one) != ty(next));
    let mut ones: Vec<Vec<Field>> = Vec::new();
    let mut rest: Vec<Placed> = Vec::with_capacity(group.len());
    for (at, &field) in group.iter().enumerate() {
      // What is wrong where it is declared is held against nothing.
      if many && self.is_misdeclared(field.id)? {
        ones.push(vec![field]);
      } else {
        rest.push((at, field));
      }
    }
    let mut apart = !ones.is_empty();
    // Those that were put to others for how they are written alone.
    let mut alike: Vec<Placed> = Vec::new();
    // Each is held against the first. One of which more may be known than of that is held against
    // the others too, so that what was refused in one field hides nothing of two others: against
    // all but those of the first one's value, which say no more than it does.
    while let Some((&first, others)) = rest.split_first() {
      let put = alike.len();
      self
        .select
        .budget
        .pay_for(put.saturating_add(others.len()))?;
      let (mut one, mut written, mut next) = (vec![first], Vec::new(), Vec::new());
      let mut spelled: Option<Placed> = None;
      for (at, &other) in alike.iter().chain(others).enumerate() {
        let same = self.same(first.1.id, other.1.id, shapes)?;
        match same {
          Same::Alike => spelled = spelled.or(Some(other)),
          Same::Two => {
            apart = true;
            *said = *said || self.tell(def, first, other, shapes)?;
          }
          Same::One | Same::Open => {}
        }
        match same {
          _ if at < put => {}
          Same::One => one.push(other),
          Same::Alike => written.push(other),
          Same::Open | Same::Two => next.push(other),
        }
      }
      let otherwise = match spelled {
        Some(spelled) => self.otherwise(&one)?.map(|other: Placed| (spelled, other)),
        None => None,
      };
      let with = if let Some((spelled, other)) = otherwise {
        // These two are not one. So those that are only written as the first is are left with the
        // rest, and held against what is there.
        apart = true;
        *said = *said || self.tell(def, spelled, other, shapes)?;
        &mut next
      } else {
        alike.extend_from_slice(&written);
        &mut one
      };
      with.append(&mut written);
      with.sort_unstable_by_key(|&(at, _): &Placed| at);
      ones.push(one.into_iter().map(|(_, field)| field).collect());
      rest = next;
    }
    Ok(if apart { ones } else { vec![group] })
  }

  /// The first of `fields`, of which each is one with the one before all by its value, that is
  /// written otherwise than that.
  fn otherwise(&self, fields: &[Placed]) -> Result<Option<Placed>, Stop> {
    let Some(((_, first), others)) = fields.split_first() else {
      return Ok(None);
    };
    for other in self.select.budget.each(others) {
      let &(at, other) = other?;
      if !self.is_written_alike(first.id, other.id)? {
        return Ok(Some((at, other)));
      }
    }
    Ok(None)
  }

  /// Says of `one` and `other`, fields of one key in `def`, that they are not one, at the one that
  /// `def` writes itself, where the other comes by a fragment, and else at the later: unless it was
  /// said of one of them at a fragment. Answers whether it did.
  fn tell(&mut self, def: DefId, one: Placed, other: Placed, shapes: bool) -> Result<bool, Stop> {
    let ((_, first), (_, other)) = if one.0 < other.0 {
      (one, other)
    } else {
      (other, one)
    };
    if self.told.contains_key(&first.id) || self.told.contains_key(&other.id) {
      return Ok(false);
    }
    let model = self.select.builder.so_far();
    let is_own = |field: Field| model.selection(field.id).owner() == def;
    let (here, there) = if is_own(first) && !is_own(other) {
      (first.id, other.id)
    } else {
      (other.id, first.id)
    };
    self.told.insert(here, def);
    self.select.two_answers(Conflict {
      here,
      there,
      shapes,
    })?;
    Ok(true)
  }

  /// The braces of all of `group`, together: none when none of them has any.
  fn below_of(&mut self, group: &[Field]) -> Result<Option<Vec<Part>>, Stop> {
    let mut parts = Vec::new();
    for &field in group {
      parts.extend(self.part_below(field)?);
    }
    Ok((!parts.is_empty()).then(|| once(parts)))
  }

  /// `group`, the fields of one key, as those that one value can have: for each object type that
  /// some are written on, those with the ones on interfaces and unions, and else these alone.
  fn one_value(&mut self, group: &[Field]) -> Result<Vec<Vec<Field>>, Stop> {
    // The parts keep the order of the group.
    let mut all: Vec<Placed> = Vec::new();
    let mut own: BTreeMap<TyId, Vec<Placed>> = BTreeMap::new();
    for (at, &field) in group.iter().enumerate() {
      if self.select.object(field.scope).is_some() {
        own.entry(field.scope).or_default().push((at, field));
      } else {
        all.push((at, field));
      }
    }
    if own.len() < 2 {
      return Ok(vec![group.to_vec()]);
    }
    let mut parts = Vec::with_capacity(own.len());
    for (_, mut fields) in own {
      self
        .select
        .budget
        .pay_for(fields.len().saturating_add(all.len()))?;
      fields.extend_from_slice(&all);
      fields.sort_unstable_by_key(|&(at, _)| at);
      parts.push(fields.into_iter().map(|(_, field)| field).collect());
    }
    Ok(parts)
  }

  /// What the selected field `id` is.
  fn selected(&self, id: SelectionId) -> Option<SelectedField> {
    match self.select.builder.selected_at(id)? {
      Selected {
        kind: SelectionKind::Field(selected),
        ..
      } => Some(selected),
      _ => None,
    }
  }

  /// Whether the field that `id` selects is of a type that is wrong where the field is declared: no
  /// field can be of it, or an interface wants another there.
  fn is_misdeclared(&mut self, id: SelectionId) -> Result<bool, Stop> {
    let Some(field) = self.selected(id) else {
      return Ok(false);
    };
    if !self.select.fits(field.ty(), Class::Output)? {
      if let Some(selection) = self.select.builder.selected_at(id) {
        self.select.held_back.pass_over(selection.location);
      }
      return Ok(true);
    }
    let declared = field.field();
    let at = declared.and_then(|field| self.select.builder.member_location(field));
    Ok(at.is_some_and(|at: Location| self.errors.any_in(at)))
  }

  /// How `b` stands to `a`, two selected fields of one key: of one shape when `shapes`, and else one
  /// field with one set of arguments.
  fn same(&mut self, a: SelectionId, b: SelectionId, shapes: bool) -> Result<Same, Stop> {
    if shapes {
      self.same_shape(a, b)
    } else {
      self.same_field(a, b)
    }
  }

  /// Whether the values of the fields `a` and `b` are of one shape, what is chosen from them aside:
  /// open where nobody knows of `a`, and `b` may be of another than the rest.
  fn same_shape(&mut self, a: SelectionId, b: SelectionId) -> Result<Same, Stop> {
    let (Some(a), Some(b)) = (self.selected(a), self.selected(b)) else {
      return Ok(Same::Two);
    };
    if !self.is_known(b.ty()) {
      return Ok(Same::One);
    }
    if !self.is_known(a.ty()) {
      return Ok(Same::Open);
    }
    let one = self.of_one_shape(a.ty(), b.ty())?;
    Ok(if one { Same::One } else { Same::Two })
  }

  /// Whether the types `a` and `b` are of one shape.
  fn of_one_shape(&mut self, a: TyId, b: TyId) -> Result<bool, Stop> {
    let (mut a, mut b) = (self.select.one(a)?, self.select.one(b)?);
    let builder = &*self.select.builder;
    let budget = &self.select.budget;
    while a != b {
      budget.pay()?;
      if builder.ty_non_null(a) != builder.ty_non_null(b) {
        return Ok(false);
      }
      match (builder.ty_shape(a), builder.ty_shape(b)) {
        (Some(Shape::List(one)), Some(Shape::List(other))) => {
          a = one;
          b = other;
        }
        (Some(Shape::Named(one)), Some(Shape::Named(other))) => {
          if is_composite(builder, one) && is_composite(builder, other) {
            return Ok(true);
          }
          let (args, others) = (builder.ty_args(a), builder.ty_args(b));
          let collection = builder.def_collection(one).filter(|_| one == other);
          match (collection, args, others) {
            // Of two sets of one kind the elements say the rest, and of two maps of one kind and with
            // one type of keys the values.
            (Some(Collection::Set), &[element], &[other_element]) => {
              a = element;
              b = other_element;
            }
            (Some(Collection::Map), &[key, value], &[other_key, other_value])
              if key == other_key =>
            {
              a = value;
              b = other_value;
            }
            _ => {
              budget.pay_for(args.len())?;
              return Ok(one == other && args == others);
            }
          }
        }
        _ => return Ok(false),
      }
    }
    Ok(true)
  }

  /// Whether `a` and `b`, two selected fields, are one field with one set of arguments.
  fn same_field(&mut self, a: SelectionId, b: SelectionId) -> Result<Same, Stop> {
    let (Some(one), Some(other)) = (self.selected(a), self.selected(b)) else {
      return Ok(Same::Two);
    };
    if one.name() != other.name() {
      return Ok(Same::Two);
    }
    let whole = [a, b].map(|id| !self.select.lacking.contains(&id));
    let (model, budget) = (self.select.builder.so_far(), &self.select.budget);
    let same = same_arguments(model, [a, b], whole, &|count| budget.pay_for(count))?;
    Ok(match same {
      Some(true) => Same::One,
      None => Same::Open,
      Some(false) if self.is_written_alike(a, b)? => Same::Alike,
      Some(false) => Same::Two,
    })
  }

  /// Whether what the selected fields `a` and `b` are given is written alike, the arguments in
  /// whatever order.
  fn is_written_alike(&self, a: SelectionId, b: SelectionId) -> Result<bool, Stop> {
    let (model, raw) = (self.select.builder.so_far(), self.select.values);
    let [one, other] = [a, b].map(|id| model.selection(id).arguments());
    self.select.budget.pay_for(one.len())?;
    if one.len() != other.len() {
      return Ok(false);
    }
    let others: BTreeMap<Sym, (u32, SelectionArgument<'_>)> = (0..)
      .zip(other)
      .map(|(at, given)| (given.sym(), (at, given)))
      .collect();
    for (at, given) in (0..).zip(one) {
      let Some(&(place, other)) = others.get(&given.sym()) else {
        return Ok(false);
      };
      let (Some(one), Some(two)) = (raw.given(a, at), raw.given(b, place)) else {
        return Ok(false);
      };
      if !self.are_alike(one, two)? || self.has_constant(given)? || self.has_constant(other)? {
        return Ok(false);
      }
    }
    Ok(true)
  }

  /// Whether the values `a` and `b` are written alike, an object's fields in whatever order.
  fn are_alike(&self, a: &RawTree, b: &RawTree) -> Result<bool, Stop> {
    let (raw, budget) = (self.select.values, &self.select.budget);
    let held = |at: u32| {
      budget
        .each(raw.held(at))
        .collect::<Result<Vec<u32>, Stop>>()
    };
    let mut pending = vec![(a.root, b.root)];
    while let Some((one, other)) = pending.pop() {
      budget.pay()?;
      let node = |at: u32| raw.nodes.get(at as usize).copied();
      let (Some(node), Some(its)) = (node(one), node(other)) else {
        return Ok(false);
      };
      match (node.kind, its.kind) {
        (RawKind::List, RawKind::List)
        | (RawKind::Set, RawKind::Set)
        | (RawKind::Map, RawKind::Map) => {
          let (items, others) = (held(one)?, held(other)?);
          if items.len() != others.len() {
            return Ok(false);
          }
          pending.extend(items.into_iter().zip(others));
        }
        (RawKind::Object(first), RawKind::Object(first_other)) => {
          let (values, others) = (held(one)?, held(other)?);
          if values.len() != others.len() {
            return Ok(false);
          }
          let mut by_name: BTreeMap<&[u8], u32> = BTreeMap::new();
          for (name, value) in raw.names(first_other, b.source).zip(others) {
            budget.pay_for(name.len() / TEXT_STEP)?;
            by_name.insert(name, value);
          }
          for (name, value) in raw.names(first, a.source).zip(values) {
            budget.pay_for(name.len() / TEXT_STEP)?;
            let Some(&other) = by_name.get(name) else {
              return Ok(false);
            };
            pending.push((value, other));
          }
        }
        _ => {
          let (text, other) = (raw.text(a.source, node.span), raw.text(b.source, its.span));
          budget.pay_for(text.len() / TEXT_STEP)?;
          if text != other {
            return Ok(false);
          }
        }
      }
    }
    Ok(true)
  }

  /// Whether a constant is named in what `given` is given: its value is sent, and not its name.
  fn has_constant(&self, given: SelectionArgument<'_>) -> Result<bool, Stop> {
    let (model, budget) = (self.select.builder.so_far(), &self.select.budget);
    let mut pending: Vec<ValueId> = given.value().into_iter().collect();
    while let Some(value) = pending.pop() {
      let value = model.value(value);
      if value.written() && value.expr().is_some() {
        return Ok(true);
      }
      for held in budget.each(value.kind().held()) {
        pending.push(held?);
      }
    }
    Ok(false)
  }
}

/// Whether something is chosen from the values of `def`.
fn is_composite(builder: &ModelBuilder, def: DefId) -> bool {
  matches!(
    builder.def_kind(def),
    Some(DefKind::Object | DefKind::Interface | DefKind::Union)
  )
}
