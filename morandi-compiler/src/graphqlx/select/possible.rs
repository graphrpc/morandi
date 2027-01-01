//! Which objects the values of a type are of, and whether two types share one.
//!
//! An object is itself, and of the interfaces that it writes among what it implements, read under
//! its type arguments: `Page<Product>` can be a `Listing<Product>` and no `Listing<Stock>`. An
//! interface's objects are those that write it, a generic one once for each instantiation that the
//! program has. A union's are its flattened members that are objects, and the objects of those that
//! are interfaces. What an extension writes that the orphan rule refuses is none of it.
//!
//! **The program has an instantiation** that is written anywhere in it but in a document, and each
//! that one of these leads to: with `type Shelf<T> { page: Page<T> }`, whoever writes
//! `Shelf<Product>` has a `Page<Product>` too. Anywhere, since a schema can be made from it that
//! has such a type though no field leads there, by
//! [`Lowering::with_type`](crate::graphqlx::Lowering::with_type). A bare name in a default writes
//! one as well: with `type Card<T = i32>`, the `Card` of `item: Node = Card` is a `Card<i32>`.
//! Coercion finds those as it judges the default, so only the plan knows of them. What a document
//! alone writes is of no answer.
//!
//! **Another program may have one that this one has not,** with the same fragments in it, and a
//! type that grows has more of them than can be counted. So two interfaces share an object too
//! where a generic one is of both under some type arguments, whether the program has it or not:
//! `Page<T>`, which implements `Listing<T>` and `Node`, stands for some object that is a
//! `Listing<Product>` and a `Node`, and for none that is a `Listing<Product>` and a
//! `Listing<Stock>`. Arguments that the bounds of its parameters rule out are none: where `T` is a
//! key, no `Page<[Product]>` is of anything. All bounds are held against one set of arguments, so
//! what one of them says of a parameter holds for the others. A parameter that the two interfaces
//! and the bounds leave open is given whatever fits it. **Possible means that the bounds hold:**
//! whether such an instantiation would be legal in each of its members is not asked. Where the
//! program has none of them, all that comes of it is a fragment that stands and chooses nothing.
//!
//! **What was refused is not judged:** an object with an entry that names no interface may be of
//! any, and a union with a member that names nothing, with none, or on a circle, may have any
//! object. What is wrong is said there, and nothing here. An entry says something of its own object
//! alone: two types of which that object is neither share none for it.
//!
//! **Two spellings of one type** are one: each type here is in its [one spelling](super::one), those
//! that are asked of and those that are answered. What a generic definition writes is compared with
//! them as it is written, but for each `!` that says nothing there.
//!
//! What is found is kept: an object's interfaces, the objects of every interface, all at once when
//! one is asked for first, those of each union, and whether two types share one, which a document
//! with many fragments asks as often. Whatever is looked at is paid for before, as everywhere in the
//! phase.

use core::mem;
use std::{
  collections::{BTreeMap, BTreeSet, btree_map::Entry},
  vec,
  vec::Vec,
};

use crate::graphqlx::{
  id::{DefId, MemberId, TyId, TypeExprId, dense},
  model::{DefKind, Shape, Steps, TypeBound},
  positions::PathUse,
  rules::{Accepted, Meanings, accepted},
  types::{
    Stop,
    unions::{FlatMember, Flattened},
  },
};

use super::Select;

/// Whether some object is of two types.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Meeting {
  /// One is, or could be.
  Shared,
  /// None is.
  Never,
  /// Nobody asks, since something that the answer turns on was refused already, where it is
  /// written: an entry of an object that names no interface, a member of a union that names
  /// nothing, or a union that has none, or itself among them.
  Refused,
}

/// What an object writes that it implements.
struct Implemented {
  /// The interfaces, sorted.
  interfaces: Vec<TyId>,
  /// Whether each entry names one.
  whole: bool,
}

/// What is known of which object is of which type. Each type here is written nullable, and each
/// list is sorted.
#[derive(Default)]
pub(super) struct Objects {
  /// The interfaces of each object asked for.
  implemented: BTreeMap<TyId, Implemented>,
  /// The objects of every interface that has one, once `found`, and of each union asked for.
  of: BTreeMap<TyId, Vec<TyId>>,
  /// Whether something keeps the members of each union asked for from being known.
  unknown: BTreeMap<TyId, bool>,
  /// Whether some object is of two types, for each two that were asked about, the lesser first.
  met: BTreeMap<(TyId, TyId), Meeting>,
  /// Each instantiation that the program has, with its definition, once it is asked for.
  instantiations: Option<Vec<(DefId, TyId)>>,
  /// The generic objects that write each interface, by its definition, once `found`.
  generic: BTreeMap<DefId, Vec<DefId>>,
  /// Whether the objects of every interface are here.
  found: bool,
  /// The objects that have an entry that names no interface, once `found`.
  loose: Vec<Loose>,
}

/// An object with an entry that names no interface.
#[derive(Clone, Copy)]
enum Loose {
  /// A closed type, written nullable.
  Ty(TyId),
  /// A generic definition, whose arguments nobody may have written.
  Generic(DefId),
}

impl Objects {
  /// The objects of `ty`, an interface or a union that was asked for.
  pub(super) fn of(&self, ty: TyId) -> &[TyId] {
    self.of.get(&ty).map_or(&[], |objects| objects.as_slice())
  }

  /// The interfaces that have an object, once found, and the unions that were asked for.
  pub(super) fn asked(&self) -> Vec<TyId> {
    self.of.keys().copied().collect()
  }

  /// The interfaces of `object`, one that was asked for, or any other type that was.
  pub(super) fn interfaces(&self, object: TyId) -> &[TyId] {
    self
      .implemented
      .get(&object)
      .map_or(&[], |written| written.interfaces.as_slice())
  }
}

/// The closed types on the way from those that are written to all that they lead to.
#[derive(Default)]
struct Way {
  /// Each once, written nullable, in the order in which they are come to.
  types: Vec<TyId>,
  /// The same.
  seen: BTreeSet<TyId>,
}

/// What is known of the arguments of a generic definition, by the place of the parameter.
type Arguments = BTreeMap<u32, Argument>;

/// What is known of the argument for a type parameter.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Argument {
  /// It, written nullable.
  ty: TyId,
  /// Whether it has a `!` of its own: `None` where the parameter is written `T!` alone, which is
  /// non-null under either.
  non_null: Option<bool>,
}

impl Select<'_, '_, '_, '_> {
  /// Whether some object is both of `a` and of `b`, each an object, an interface or a union,
  /// written nullable. A type is of itself, also when no object is of it. It is found once for each
  /// two types.
  pub(super) fn meet(&mut self, a: TyId, b: TyId) -> Result<Meeting, Stop> {
    if a == b {
      return Ok(Meeting::Shared);
    }
    let both = (a.min(b), a.max(b));
    if let Some(&known) = self.objects.met.get(&both) {
      return Ok(known);
    }
    let meeting = self.find_meeting(a, b)?;
    self.objects.met.insert(both, meeting);
    Ok(meeting)
  }

  /// [`meet`](Self::meet), for two types that were not asked about yet.
  fn find_meeting(&mut self, a: TyId, b: TyId) -> Result<Meeting, Stop> {
    for ty in [a, b] {
      if self.members_unknown(ty)? {
        return Ok(Meeting::Refused);
      }
    }
    let (object, def, ty) = match (self.object(a), self.object(b)) {
      (Some(_), Some(_)) => return Ok(Meeting::Never),
      (Some(def), None) => (a, def, b),
      (None, Some(def)) => (b, def, a),
      (None, None) => return self.interfaces_meet(a, b),
    };
    if self.is_of(object, def, ty)? {
      return Ok(Meeting::Shared);
    }
    let written = self.objects.implemented.get(&object);
    let loose = written.is_some_and(|written: &Implemented| !written.whole);
    if loose && self.has_interface(ty)? {
      return Ok(Meeting::Refused);
    }
    Ok(Meeting::Never)
  }

  /// Whether `ty` is an interface, or a union that has one for a member.
  fn has_interface(&mut self, ty: TyId) -> Result<bool, Stop> {
    let members = self.members(ty)?;
    Ok(
      members
        .iter()
        .any(|&member: &TyId| self.is_interface(member)),
    )
  }

  /// Whether an object that is of one of `a` and `b` has an entry that names no interface, and may
  /// have meant one of the other: nobody asks whether the two share an object then. `open` and `others`
  /// are their members that say something of an object that the program does not have.
  fn may_have_meant(
    &mut self,
    (a, open): (TyId, &[TyId]),
    (b, others): (TyId, &[TyId]),
  ) -> Result<bool, Stop> {
    if self.objects.loose.is_empty() {
      return Ok(false);
    }
    let (one, other) = (self.has_interface(a)?, self.has_interface(b)?);
    // What names nothing may have meant an interface, and no other type.
    if !one && !other {
      return Ok(false);
    }
    for at in 0..self.objects.loose.len() {
      self.budget.pay()?;
      let Some(&loose) = self.objects.loose.get(at) else {
        break;
      };
      if (other && self.has_loose(a, open, loose)?) || (one && self.has_loose(b, others, loose)?) {
        return Ok(true);
      }
    }
    Ok(false)
  }

  /// Whether `loose` is of `ty`, an interface or a union whose objects are found, and whose members
  /// that say something of an object that the program does not have are `open`.
  fn has_loose(&self, ty: TyId, open: &[TyId], loose: Loose) -> Result<bool, Stop> {
    let object = match loose {
      Loose::Ty(object) => return Ok(self.objects.of(ty).binary_search(&object).is_ok()),
      Loose::Generic(object) => object,
    };
    for member in self.budget.each(open) {
      let Some(Shape::Named(def)) = self.builder.ty_shape(*member?) else {
        continue;
      };
      let writes = self.objects.generic.get(&def);
      if def == object || writes.is_some_and(|by: &Vec<DefId>| by.binary_search(&object).is_ok()) {
        return Ok(true);
      }
    }
    Ok(false)
  }

  /// Whether `ty` is an interface.
  pub(super) fn is_interface(&self, ty: TyId) -> bool {
    matches!(
      self.builder.ty_shape(ty),
      Some(Shape::Named(def)) if self.builder.def_kind(def) == Some(DefKind::Interface)
    )
  }

  /// Whether some object is both of `a` and of `b`, neither of which is one.
  fn interfaces_meet(&mut self, a: TyId, b: TyId) -> Result<Meeting, Stop> {
    self.learn(a)?;
    self.learn(b)?;
    let (one, other) = (self.objects.of(a), self.objects.of(b));
    let (few, many) = if one.len() <= other.len() {
      (one, other)
    } else {
      (other, one)
    };
    for object in self.budget.each(few) {
      if many.binary_search(object?).is_ok() {
        return Ok(Meeting::Shared);
      }
    }
    let (members, others) = (self.open_members(a)?, self.open_members(b)?);
    for &one in &members {
      for &other in &others {
        if self.can_meet(one, other)? {
          return Ok(Meeting::Shared);
        }
      }
    }
    if self.may_have_meant((a, &members), (b, &others))? {
      return Ok(Meeting::Refused);
    }
    Ok(Meeting::Never)
  }

  /// Whether something keeps the members of `ty`, where it is a union, or of one among them, from
  /// being known: one that names no type, or that is a union on a circle or without any.
  fn members_unknown(&mut self, ty: TyId) -> Result<bool, Stop> {
    let Some(Shape::Named(def)) = self.builder.ty_shape(ty) else {
      return Ok(false);
    };
    if self.builder.def_kind(def) != Some(DefKind::Union) {
      return Ok(false);
    }
    if let Some(&unknown) = self.objects.unknown.get(&ty) {
      return Ok(unknown);
    }
    let flat = self
      .types
      .flat(self.builder, self.budget.steps(), Flattened::Ty(ty))?;
    let mut unknown = !self.types.flat_whole(flat);
    if !unknown {
      let mut unions: Vec<DefId> = vec![def];
      for member in self.budget.each(self.types.flat_unions(flat)) {
        if let Some(Shape::Named(def)) = self.builder.ty_shape(member?.ty) {
          unions.push(def);
        }
      }
      unions.sort_unstable();
      unions.dedup();
      for union in unions {
        if !self.names_all(union)? {
          unknown = true;
          break;
        }
      }
    }
    self.objects.unknown.insert(ty, unknown);
    Ok(unknown)
  }

  /// Whether each member that the union `def` writes names a type that is there.
  fn names_all(&self, def: DefId) -> Result<bool, Stop> {
    for part in self.parts(def) {
      for member in self.budget.each(part?.union_members()) {
        if !self.names(*member?) {
          return Ok(false);
        }
      }
    }
    Ok(true)
  }

  /// Whether the occurrence `written` names a type that is there.
  fn names(&self, written: TypeExprId) -> bool {
    let occurrence = self.builder.occurrence(written);
    occurrence
      .and_then(|written| self.builder.ty_shape(written.ty?))
      .is_some_and(|shape: Shape| !matches!(shape, Shape::Unresolved))
  }

  /// Whether some object that the program does not have is of both `a` and `b`, each an object that
  /// a union has for a member, or an interface: one that it has is found before.
  fn can_meet(&mut self, a: TyId, b: TyId) -> Result<bool, Stop> {
    self.budget.pay()?;
    match (self.object(a), self.object(b)) {
      (Some(_), Some(_)) => return Ok(a == b),
      (Some(def), None) => return self.is_of(a, def, b),
      (None, Some(def)) => return self.is_of(b, def, a),
      (None, None) => {}
    }
    let (Some(Shape::Named(one)), Some(Shape::Named(other))) =
      (self.builder.ty_shape(a), self.builder.ty_shape(b))
    else {
      return Ok(false);
    };
    let of = |interface: DefId| self.objects.generic.get(&interface);
    let (Some(objects), Some(others)) = (of(one), of(other)) else {
      return Ok(false);
    };
    let mut both: Vec<DefId> = Vec::new();
    for object in self.budget.each(objects) {
      let object = object?;
      if others.binary_search(object).is_ok() {
        both.push(*object);
      }
    }
    for object in both {
      if self.is_of_both(object, (one, a), (other, b))? {
        return Ok(true);
      }
    }
    Ok(false)
  }

  /// Whether some type arguments make `object`, a generic one, of both interfaces, each with its
  /// definition.
  fn is_of_both(
    &mut self,
    object: DefId,
    (one, a): (DefId, TyId),
    (other, b): (DefId, TyId),
  ) -> Result<bool, Stop> {
    let mut entries: Vec<(DefId, TyId)> = Vec::new();
    for entry in self.entries(object)? {
      let written = self.builder.occurrence(entry).and_then(|entry| entry.ty);
      if let Some(written) = written
        && let Some(Shape::Named(interface)) = self.builder.ty_shape(written)
      {
        entries.push((interface, written));
      }
    }
    for &(of, entry) in &entries {
      let mut arguments = Arguments::new();
      if of != one || !self.solves(entry, a, &mut arguments)? {
        continue;
      }
      for &(of, entry) in &entries {
        self.budget.pay()?;
        if of != other {
          continue;
        }
        // Each goes on from what the first says of the arguments, and not from one another.
        self.budget.pay_for(arguments.len())?;
        let mut arguments = arguments.clone();
        if self.solves(entry, b, &mut arguments)? && self.fits_bounds(object, arguments)? {
          return Ok(true);
        }
      }
    }
    Ok(false)
  }

  /// Whether some type arguments of `object`, a generic one, among them `arguments`, are what its
  /// bounds ask for. What a parameter could be given that nothing says anything of is not looked for.
  ///
  /// A bound is asked once its parameter has an argument, and may say what others are. Where it can
  /// say that in more ways than one each is followed by itself, with the bounds that are left, until
  /// one holds for all of them. So the order of the bounds changes how many steps it takes, and never
  /// the answer. Each way is paid for before it is followed.
  fn fits_bounds(&mut self, object: DefId, arguments: Arguments) -> Result<bool, Stop> {
    let bounds = self.builder.def_bounds(object).len();
    self.budget.pay_for(bounds)?;
    let mut open: Vec<(Arguments, Vec<usize>)> = vec![(arguments, (0..bounds).collect())];
    while let Some((arguments, mut left)) = open.pop() {
      let bounds = self.builder.def_bounds(object);
      let mut next = None;
      for one in self.budget.each(left.iter().enumerate()) {
        let (place, &at) = one?;
        if let Some(&bound) = bounds.get(at)
          && let Some(argument) = arguments.get(&bound.parameter())
        {
          next = Some((place, bound, argument.ty));
          break;
        }
      }
      // No bound that is left is of a parameter that has an argument.
      let Some((place, bound, argument)) = next else {
        return Ok(true);
      };
      left.remove(place);
      let ways = self.ways_to_fit(bound, argument, arguments)?;
      for way in ways.into_iter().rev() {
        self.budget.pay_for(left.len())?;
        open.push((way, left.clone()));
      }
    }
    Ok(false)
  }

  /// The ways in which `argument`, a closed type, is what `bound` asks for where the parameters of
  /// its definition are given `arguments`: each is those, with what it says of the others. There is
  /// none where it is not, and only `arguments` themselves where they are one, since any other says
  /// more. A bound that names no interface is refused where it is written, and asks for nothing.
  /// One that `argument` meets in another spelling of it alone is met: somebody can write that one.
  fn ways_to_fit(
    &mut self,
    bound: TypeBound,
    argument: TyId,
    arguments: Arguments,
  ) -> Result<Vec<Arguments>, Stop> {
    let written = self.builder.occurrence(bound.interface());
    let Some(interface) = written.and_then(|written| written.ty) else {
      return Ok(vec![arguments]);
    };
    let Some(Shape::Named(asked)) = self.builder.ty_shape(interface) else {
      return Ok(vec![arguments]);
    };
    if !self.is_interface(interface) || self.builder.ty_non_null(interface) {
      return Ok(vec![arguments]);
    }
    let def = match self.builder.ty_shape(argument) {
      Some(Shape::Named(def)) => def,
      Some(Shape::List(_)) => return Ok(Vec::new()),
      _ => return Ok(vec![arguments]),
    };
    if self.builder.ty_closed(interface) {
      // A `NonZero` that is no key is of what is no integer, and is refused for that.
      if self.keys.map_key == Some(asked) && self.keys.non_zero == Some(def) {
        return Ok(vec![arguments]);
      }
      let left = self.budget.steps().left();
      let mut steps = Steps::counted(left);
      let fits = self
        .builder
        .judge(&self.keys, argument, interface, &mut steps);
      let taken = left.saturating_sub(steps.left());
      self.budget.steps().take(taken);
      if fits.ok_or(Stop::Steps)? {
        return Ok(vec![arguments]);
      }
    }
    self.learn_implemented(argument, def)?;
    let mut candidates: Vec<TyId> = Vec::new();
    if def == asked {
      candidates.push(argument);
    }
    for declared in self.budget.each(self.objects.interfaces(argument)) {
      let &declared = declared?;
      if matches!(self.builder.ty_shape(declared), Some(Shape::Named(def)) if def == asked) {
        candidates.push(declared);
      }
    }
    let mut ways: Vec<Arguments> = Vec::new();
    for declared in candidates {
      self.budget.pay_for(arguments.len())?;
      let mut way = arguments.clone();
      if self.solves(interface, declared, &mut way)? {
        if way == arguments {
          return Ok(vec![arguments]);
        }
        ways.push(way);
      }
    }
    Ok(ways)
  }

  /// Whether some type arguments make `pattern`, which a generic definition writes, the closed type
  /// `ty`: `arguments` has what is known of them, by the place of the parameter, and gets what is
  /// found.
  fn solves(&mut self, pattern: TyId, ty: TyId, arguments: &mut Arguments) -> Result<bool, Stop> {
    self.budget.pay()?;
    // A type that names a parameter twice at each level is compared in its distinct nodes.
    let mut seen: BTreeSet<(TyId, TyId, bool)> = BTreeSet::new();
    // Each pair with whether a `!` on either says something there.
    let mut open = vec![(self.nullable(pattern)?, ty, true)];
    while let Some((pattern, ty, says)) = open.pop() {
      if pattern == ty || !seen.insert((pattern, ty, says)) {
        continue;
      }
      let non_null = (
        self.builder.ty_non_null(pattern),
        self.builder.ty_non_null(ty),
      );
      match (self.builder.ty_shape(pattern), self.builder.ty_shape(ty)) {
        // `T!` is no nullable type, and `T` is whichever its argument is.
        (Some(Shape::Param(parameter)), Some(_)) if !says || non_null != (true, false) => {
          let found = Argument {
            ty: self.nullable(ty)?,
            non_null: (says && !non_null.0).then_some(non_null.1),
          };
          let known = arguments.entry(parameter.index).or_insert(found);
          let other = known
            .non_null
            .zip(found.non_null)
            .is_some_and(|(one, other)| one != other);
          if known.ty != found.ty || other {
            return Ok(false);
          }
          known.non_null = known.non_null.or(found.non_null);
        }
        (Some(Shape::List(one)), Some(Shape::List(other))) if !says || non_null.0 == non_null.1 => {
          self.budget.pay()?;
          open.push((one, other, true));
        }
        (Some(Shape::Named(def)), Some(Shape::Named(other)))
          if def == other && (!says || non_null.0 == non_null.1) =>
        {
          for index in 0..dense(self.builder.ty_args(pattern).len()) {
            self.budget.pay()?;
            let at = index as usize;
            let one = self.builder.ty_args(pattern).get(at).copied();
            let other = self.builder.ty_args(ty).get(at).copied();
            if let Some((one, other)) = one.zip(other) {
              let shows = self.shows(def, index);
              open.push((one, other, shows));
            }
          }
        }
        _ => return Ok(false),
      }
    }
    Ok(true)
  }

  /// The definition of `ty`, when it is an object.
  pub(super) fn object(&self, ty: TyId) -> Option<DefId> {
    match self.builder.ty_shape(ty) {
      Some(Shape::Named(def)) if self.builder.def_kind(def) == Some(DefKind::Object) => Some(def),
      _ => None,
    }
  }

  /// Whether each value of `object`, an object or an interface type of `def`, is of `ty`, an
  /// interface or a union.
  pub(super) fn is_of(&mut self, object: TyId, def: DefId, ty: TyId) -> Result<bool, Stop> {
    self.learn_implemented(object, def)?;
    let Some(Shape::Named(of)) = self.builder.ty_shape(ty) else {
      return Ok(false);
    };
    if self.builder.def_kind(of) != Some(DefKind::Union) {
      return Ok(self.implements(object, ty));
    }
    let flat = self
      .types
      .flat(self.builder, self.budget.steps(), Flattened::Ty(ty))?;
    if self.types.flat_place(flat, object).is_some() {
      return Ok(true);
    }
    for at in 0..self.types.flat_interfaces(flat).len() {
      self.budget.pay()?;
      let Some(member) = self.types.flat_interfaces(flat).get(at) else {
        continue;
      };
      let interface = self.one(member.ty)?;
      if self.implements(object, interface) {
        return Ok(true);
      }
    }
    // A member that is spelled otherwise.
    if !self.builder.ty_args(object).is_empty() {
      for member in self.members(ty)? {
        if self.one(member)? == object {
          return Ok(true);
        }
      }
    }
    Ok(false)
  }

  /// Whether `object`, whose interfaces are found, writes `interface` among them.
  fn implements(&self, object: TyId, interface: TyId) -> bool {
    self
      .objects
      .implemented
      .get(&object)
      .is_some_and(|written| written.interfaces.binary_search(&interface).is_ok())
  }

  /// Finds the interfaces of `object`, an object type of `def`, when they are not found yet.
  pub(super) fn learn_implemented(&mut self, object: TyId, def: DefId) -> Result<(), Stop> {
    if self.objects.implemented.contains_key(&object) {
      return Ok(());
    }
    let entries = self.entries(def)?;
    let mut interfaces: Vec<TyId> = Vec::with_capacity(entries.len());
    let mut whole = true;
    for entry in entries {
      let written = self.builder.occurrence(entry).and_then(|entry| entry.ty);
      whole = whole && written.is_some_and(|ty: TyId| self.is_interface(ty));
      if let Some(written) = written
        && let Some(interface) = self.under(written, object, def)?
      {
        let interface = self.nullable(interface)?;
        interfaces.push(self.one(interface)?);
      }
    }
    interfaces.sort_unstable();
    interfaces.dedup();
    let written = Implemented { interfaces, whole };
    self.objects.implemented.insert(object, written);
    Ok(())
  }

  /// What the object `def` writes that it implements, in order, each entry paid for.
  fn entries(&self, def: DefId) -> Result<Vec<TypeExprId>, Stop> {
    let mut entries = Vec::new();
    for part in self.parts(def) {
      for entry in self.budget.each(part?.implements()) {
        entries.push(*entry?);
      }
    }
    Ok(entries)
  }

  /// Finds the objects of `ty`, an interface or a union, when they are not found yet.
  pub(super) fn learn(&mut self, ty: TyId) -> Result<(), Stop> {
    let Some(Shape::Named(def)) = self.builder.ty_shape(ty) else {
      return Ok(());
    };
    match self.builder.def_kind(def) {
      Some(DefKind::Interface) => self.learn_interfaces(),
      Some(DefKind::Union) if !self.objects.of.contains_key(&ty) => self.learn_union(ty),
      _ => Ok(()),
    }
  }

  /// Finds the objects of every interface.
  pub(super) fn learn_interfaces(&mut self) -> Result<(), Stop> {
    if self.objects.found {
      return Ok(());
    }
    // Every object as a closed type.
    let mut objects: Vec<(DefId, TyId)> = Vec::new();
    let mut generic: BTreeMap<DefId, Vec<DefId>> = BTreeMap::new();
    let mut loose: Vec<Loose> = Vec::new();
    for def in (0..self.builder.def_count()).map(DefId::new) {
      self.budget.pay()?;
      if self.builder.def_kind(def) != Some(DefKind::Object) {
        continue;
      }
      if self.builder.type_param_count(def) == 0 {
        objects.push((def, self.builder.intern_named(def, &[], false)));
        continue;
      }
      let mut whole = true;
      for entry in self.entries(def)? {
        let written = self.builder.occurrence(entry).and_then(|entry| entry.ty);
        whole = whole && written.is_some_and(|ty: TyId| self.is_interface(ty));
        if let Some(Shape::Named(interface)) = written.and_then(|ty| self.builder.ty_shape(ty)) {
          let objects = generic.entry(interface).or_default();
          if objects.last() != Some(&def) {
            objects.push(def);
          }
        }
      }
      if !whole {
        loose.push(Loose::Generic(def));
      }
    }
    if !generic.is_empty() {
      objects.extend(self.instantiations_of(DefKind::Object)?);
    }
    let mut pairs: Vec<(TyId, TyId)> = Vec::new();
    // One object can be spelled in many ways, and its interfaces are copied for one of them.
    let mut told: BTreeSet<TyId> = BTreeSet::new();
    for (def, object) in objects {
      let object = self.one(object)?;
      if !told.insert(object) {
        continue;
      }
      self.learn_implemented(object, def)?;
      if let Some(written) = self.objects.implemented.get(&object) {
        if !written.whole {
          loose.push(Loose::Ty(object));
        }
        for &interface in &written.interfaces {
          self.types.tick();
          pairs.push((interface, object));
        }
      }
    }
    pairs.sort_unstable();
    for (interface, object) in pairs {
      self.objects.of.entry(interface).or_default().push(object);
    }
    self.objects.generic = generic;
    self.objects.loose = loose;
    self.objects.found = true;
    Ok(())
  }

  /// The instantiations that the program has of each definition of `kind`, each with its
  /// definition.
  fn instantiations_of(&mut self, kind: DefKind) -> Result<Vec<(DefId, TyId)>, Stop> {
    let all = match self.objects.instantiations.take() {
      Some(all) => all,
      None => self.instantiations()?,
    };
    let of = self
      .budget
      .each(&all)
      .filter(|one: &Result<&(DefId, TyId), Stop>| {
        one.map_or(true, |&(def, _)| self.builder.def_kind(def) == Some(kind))
      })
      .map(|one: Result<&(DefId, TyId), Stop>| one.copied())
      .collect();
    self.objects.instantiations = Some(all);
    of
  }

  /// Every closed instantiation of a generic definition, written nullable, that is written outside
  /// the documents, by a bare name too, or that one of these leads to: by an argument, those that
  /// defaults fill among them, or by what its definition writes, under its arguments. Of a
  /// definition that grows one that nobody writes leads on as well, but of those that are come to
  /// behind it none does, or there would be no end of them.
  fn instantiations(&mut self) -> Result<Vec<(DefId, TyId)>, Stop> {
    let documents = self.builder.executable_extents();
    let mut way = Way::default();
    for written in (0..self.builder.type_expr_count()).map(TypeExprId::new) {
      self.budget.pay()?;
      let Some(written) = self.builder.occurrence(written) else {
        continue;
      };
      if let Some(ty) = written.ty
        && self.builder.ty_closed(ty)
        && !documents.hold(written.location)
      {
        self.come_to(ty, &mut way)?;
      }
    }
    // No value in a document leans on a type's defaults, so none of these names stands in one.
    for index in 0..self.types.path_uses.len() {
      self.budget.pay()?;
      if let Some(&PathUse { ty, .. }) = self.types.path_uses.get(index) {
        self.come_to(ty, &mut way)?;
      }
    }
    // Those that are written come first.
    let written = way.types.len();
    let mut patterns: BTreeMap<DefId, Vec<TyId>> = BTreeMap::new();
    let mut found: Vec<(DefId, TyId)> = Vec::new();
    // Of definitions that grow, those that nobody writes. They lead on when all others have.
    let mut growing: Vec<(DefId, TyId)> = Vec::new();
    let mut at: usize = 0;
    for behind in [false, true] {
      for (def, ty) in mem::take(&mut growing) {
        self.lead(def, ty, &mut patterns, &mut way)?;
      }
      while let Some(&ty) = way.types.get(at) {
        let is_written = at < written;
        at += 1;
        let def = match self.builder.ty_shape(ty) {
          Some(Shape::Named(def)) => def,
          Some(Shape::List(element)) => {
            self.budget.pay()?;
            self.come_to(element, &mut way)?;
            continue;
          }
          _ => continue,
        };
        found.push((def, ty));
        for index in 0..self.builder.ty_args(ty).len() {
          self.budget.pay()?;
          if let Some(&argument) = self.builder.ty_args(ty).get(index) {
            self.come_to(argument, &mut way)?;
          }
        }
        if is_written || !self.builder.def_grows(def) {
          self.lead(def, ty, &mut patterns, &mut way)?;
        } else if !behind {
          growing.push((def, ty));
        }
      }
    }
    Ok(found)
  }

  /// Puts on the `way` what `def` writes, under the arguments of `ty`, a type of it. What `def`
  /// writes is kept in `patterns`.
  fn lead(
    &mut self,
    def: DefId,
    ty: TyId,
    patterns: &mut BTreeMap<DefId, Vec<TyId>>,
    way: &mut Way,
  ) -> Result<(), Stop> {
    let patterns = match patterns.entry(def) {
      Entry::Occupied(kept) => kept.into_mut(),
      Entry::Vacant(slot) => slot.insert(self.patterns(def)?),
    };
    for &pattern in patterns.iter() {
      self.budget.pay()?;
      if let Some(ty) = self.under(pattern, ty, def)? {
        self.come_to(ty, way)?;
      }
    }
    Ok(())
  }

  /// Puts `ty`, a closed type, on the `way` when it is a list or has type arguments, and was not come
  /// to before: no other leads to an instantiation.
  fn come_to(&mut self, ty: TyId, way: &mut Way) -> Result<(), Stop> {
    let leads = match self.builder.ty_shape(ty) {
      Some(Shape::List(_)) => true,
      Some(Shape::Named(def)) => self.builder.type_param_count(def) > 0,
      _ => false,
    };
    if leads {
      let ty = self.nullable(ty)?;
      if way.seen.insert(ty) {
        way.types.push(ty);
      }
    }
    Ok(())
  }

  /// The types that `def` writes for its fields and their arguments, for what it implements, for
  /// its members and in its values, each once: but for those that name no type parameter, which are
  /// written as they are.
  fn patterns(&self, def: DefId) -> Result<Vec<TyId>, Stop> {
    let model = self.builder.so_far();
    let meanings = Meanings::declared(self.declarations, self.builder);
    let mut patterns: Vec<TyId> = Vec::new();
    let mut writes = |written: TypeExprId| {
      let ty = self.builder.occurrence(written).and_then(|one| one.ty);
      patterns.extend(ty.filter(|&ty: &TyId| !self.builder.ty_closed(ty)));
    };
    for (index, part) in (0..).zip(self.budget.each(model.def(def).contributions())) {
      let part = part?;
      let judged = accepted(model, self.sources, def, &part);
      if judged == Accepted::Refused {
        continue;
      }
      for member in self.budget.each(part.members()) {
        let member: MemberId = member?;
        if let Some(ty) = self.builder.member_ty(member) {
          writes(ty);
        }
        for argument in self.budget.each(self.builder.member_arguments(member)) {
          if let Some(ty) = self.builder.member_ty(argument?) {
            writes(ty);
          }
        }
      }
      let others = part.implements().iter().chain(part.union_members());
      for other in self.budget.each(others) {
        writes(*other?);
      }
      let values = self
        .values
        .followed_heads(model, meanings, judged, def, index);
      for head in self.budget.each(values) {
        writes(head?);
      }
    }
    patterns.sort_unstable();
    patterns.dedup();
    Ok(patterns)
  }

  /// Every interface as a closed type, written nullable and in id order: of a generic one each
  /// instantiation that the program has.
  pub(super) fn interfaces(&mut self) -> Result<Vec<TyId>, Stop> {
    let mut found: Vec<TyId> = Vec::new();
    let mut generic = false;
    for def in (0..self.builder.def_count()).map(DefId::new) {
      self.budget.pay()?;
      if self.builder.def_kind(def) == Some(DefKind::Interface) {
        let plain = self.plain(def);
        generic = generic || plain.is_none();
        found.extend(plain);
      }
    }
    if generic {
      for (_, ty) in self.instantiations_of(DefKind::Interface)? {
        found.push(self.one(ty)?);
      }
    }
    found.sort_unstable();
    found.dedup();
    Ok(found)
  }

  /// Finds the objects of the union `ty`.
  fn learn_union(&mut self, ty: TyId) -> Result<(), Stop> {
    let mut objects: Vec<TyId> = Vec::new();
    for member in self.members(ty)? {
      let member = self.one(member)?;
      let Some(Shape::Named(def)) = self.builder.ty_shape(member) else {
        continue;
      };
      match self.builder.def_kind(def) {
        Some(DefKind::Object) => objects.push(member),
        Some(DefKind::Interface) => {
          self.learn_interfaces()?;
          for object in self.budget.each(self.objects.of(member)) {
            objects.push(*object?);
          }
        }
        _ => {}
      }
    }
    objects.sort_unstable();
    objects.dedup();
    self.objects.of.insert(ty, objects);
    Ok(())
  }

  /// The members of `ty` that say something of an object that the program does not have: each
  /// object of a generic definition, and each interface that a generic object writes. An object of
  /// any other is among the objects of `ty` already.
  fn open_members(&mut self, ty: TyId) -> Result<Vec<TyId>, Stop> {
    let mut members = self.members(ty)?;
    for member in &mut members {
      *member = self.one(*member)?;
    }
    members.retain(|&member: &TyId| {
      let Some(Shape::Named(def)) = self.builder.ty_shape(member) else {
        return false;
      };
      match self.builder.def_kind(def) {
        Some(DefKind::Object) => self.builder.type_param_count(def) > 0,
        Some(DefKind::Interface) => self.objects.generic.contains_key(&def),
        _ => false,
      }
    });
    Ok(members)
  }

  /// The flattened members of `ty`, a union, each nullable; an interface is its own.
  pub(super) fn members(&mut self, ty: TyId) -> Result<Vec<TyId>, Stop> {
    let Some(Shape::Named(def)) = self.builder.ty_shape(ty) else {
      return Ok(Vec::new());
    };
    if self.builder.def_kind(def) != Some(DefKind::Union) {
      return Ok(vec![ty]);
    }
    let flat = self
      .types
      .flat(self.builder, self.budget.steps(), Flattened::Ty(ty))?;
    self
      .budget
      .each(self.types.flat_members(flat))
      .map(|member: Result<&FlatMember, Stop>| member.map(|member: &FlatMember| member.ty))
      .collect()
  }
}
