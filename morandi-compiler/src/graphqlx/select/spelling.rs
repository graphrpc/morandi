//! Whether two types that no object is both of are told apart by the `!` of a type argument alone.
//!
//! `Slot<Product>` and `Slot<Product!>` are two types where `Slot` reads its parameter as `T`, and
//! GraphQL has two for them as well. What is said of two such types says so, with the spelling that
//! would stand. Where the `!` says nothing the two are one, and nobody asks here.
//!
//! Types that are one but for the `!` of their type arguments, at whatever depth, are of one
//! *class*. A list's element keeps its `!`: `[T]` and `[T!]` are two types in GraphQL too. Each type
//! is classed once, and only where something is refused, so a document that is right pays nothing.

use std::{
  collections::{BTreeMap, BTreeSet},
  vec,
  vec::Vec,
};

use crate::graphqlx::{
  id::{DefId, TyId, dense},
  model::Shape,
  types::Stop,
};

use super::{
  Select,
  possible::{Meeting, Objects},
};

/// A type without the `!` of its type arguments, and without its own.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Form {
  /// Of a definition, with the class of each argument.
  Named(DefId, Vec<u32>),
  /// A list, with the class of its element, and whether that has a `!`.
  List(u32, bool),
  /// Any other, which is of itself alone.
  Other(TyId),
}

/// The classes that were asked for.
#[derive(Default)]
pub(super) struct Classes {
  /// The class of each type.
  of: BTreeMap<TyId, u32>,
  /// Each class, by what its types have in common.
  forms: BTreeMap<Form, u32>,
  /// The interfaces that have an object, by their class: `None` until one is asked for.
  interfaces: Option<BTreeMap<u32, Vec<TyId>>>,
  /// The classes of the objects of each interface and each union, and of those of every type that is
  /// of its class.
  objects: BTreeMap<TyId, BTreeSet<u32>>,
  /// What was found of each two types.
  found: BTreeMap<(TyId, TyId), Option<Spelling>>,
}

/// That two types are told apart by the `!` of a type argument alone.
#[derive(Clone, Copy)]
pub(super) struct Spelling {
  /// How the second would be written so that it stands: `None` where nothing that is there says it.
  pub(super) instead: Option<TyId>,
}

impl Select<'_, '_, '_, '_> {
  /// Whether `here` and `there`, which share no object, would share one but for the `!` of a type
  /// argument: each an object, an interface or a union, written nullable and in its one spelling.
  /// It is found once for each two types.
  pub(super) fn apart_by_spelling(
    &mut self,
    here: TyId,
    there: TyId,
  ) -> Result<Option<Spelling>, Stop> {
    if let Some(&found) = self.classes.found.get(&(here, there)) {
      return Ok(found);
    }
    let found = self.find_spelling(here, there)?;
    self.classes.found.insert((here, there), found);
    Ok(found)
  }

  /// [`apart_by_spelling`](Self::apart_by_spelling), for two types that were not asked about yet.
  fn find_spelling(&mut self, here: TyId, there: TyId) -> Result<Option<Spelling>, Stop> {
    let class = self.class(there)?;
    if self.class(here)? == class {
      return Ok(Some(Spelling {
        instead: Some(here),
      }));
    }
    let instead = match (self.object(here), self.object(there)) {
      (Some(_), Some(_)) => return Ok(None),
      (Some(_), None) => match self.like(here, there)? {
        Some(interface) => interface,
        None => return Ok(None),
      },
      (None, Some(_)) => {
        if self.like(there, here)?.is_none() {
          return Ok(None);
        }
        self.learn(here)?;
        self.first_of(class, |objects: &Objects| objects.of(here))?
      }
      (None, None) => {
        if !self.share_a_class(here, there)? {
          return Ok(None);
        }
        let interfaces = self.interfaces_of(class)?;
        let mut instead = None;
        for interface in interfaces {
          if self.meet(here, interface)? == Meeting::Shared {
            instead = Some(interface);
            break;
          }
        }
        instead
      }
    };
    Ok(Some(Spelling { instead }))
  }

  /// Whether `object` is of `ty`, an interface or a union, but for the `!` of a type argument:
  /// `None` where it is not, and else the interface that it writes in place of `ty`, if `ty` is one.
  fn like(&mut self, object: TyId, ty: TyId) -> Result<Option<Option<TyId>>, Stop> {
    let Some(def) = self.object(object) else {
      return Ok(None);
    };
    self.learn_implemented(object, def)?;
    if self.is_interface(ty) {
      let class = self.class(ty)?;
      let interface = self.first_of(class, |objects: &Objects| objects.interfaces(object))?;
      return Ok(interface.map(Some));
    }
    let of = self.class(object)?;
    for member in self.members(ty)? {
      let class = self.class(member)?;
      if class == of {
        return Ok(Some(None));
      }
      let interface = self.first_of(class, |objects: &Objects| objects.interfaces(object))?;
      if interface.is_some() {
        return Ok(Some(None));
      }
    }
    Ok(None)
  }

  /// The first of `types`, which are found already, that is of `class`.
  fn first_of(
    &mut self,
    class: u32,
    types: impl Fn(&Objects) -> &[TyId],
  ) -> Result<Option<TyId>, Stop> {
    for at in 0..types(&self.objects).len() {
      self.budget.pay()?;
      let Some(&ty) = types(&self.objects).get(at) else {
        break;
      };
      if self.class(ty)? == class {
        return Ok(Some(ty));
      }
    }
    Ok(None)
  }

  /// Whether an object of `a` and one of `b`, neither of which is one, are of one class.
  fn share_a_class(&mut self, a: TyId, b: TyId) -> Result<bool, Stop> {
    self.learn_classes(a)?;
    self.learn_classes(b)?;
    let of = |ty: TyId| self.classes.objects.get(&ty);
    let (Some(a), Some(b)) = (of(a), of(b)) else {
      return Ok(false);
    };
    let (few, many) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    for class in self.budget.each(few) {
      if many.contains(class?) {
        return Ok(true);
      }
    }
    Ok(false)
  }

  /// Finds the classes of the objects of `ty`, an interface or a union, when they are not found yet.
  fn learn_classes(&mut self, ty: TyId) -> Result<(), Stop> {
    if self.classes.objects.contains_key(&ty) {
      return Ok(());
    }
    let mut classes: BTreeSet<u32> = BTreeSet::new();
    for member in self.members(ty)? {
      let class = self.class(member)?;
      if self.object(member).is_some() {
        classes.insert(class);
        continue;
      }
      for interface in self.interfaces_of(class)? {
        for at in 0..self.objects.of(interface).len() {
          self.budget.pay()?;
          let Some(&object) = self.objects.of(interface).get(at) else {
            break;
          };
          classes.insert(self.class(object)?);
        }
      }
    }
    self.classes.objects.insert(ty, classes);
    Ok(())
  }

  /// The interfaces of `class` that have an object, each paid for.
  fn interfaces_of(&mut self, class: u32) -> Result<Vec<TyId>, Stop> {
    if self.classes.interfaces.is_none() {
      self.learn_interfaces()?;
      let mut interfaces: BTreeMap<u32, Vec<TyId>> = BTreeMap::new();
      for ty in self.objects.asked() {
        self.budget.pay()?;
        if self.is_interface(ty) {
          interfaces.entry(self.class(ty)?).or_default().push(ty);
        }
      }
      self.classes.interfaces = Some(interfaces);
    }
    let all = self.classes.interfaces.as_ref();
    let of = all.and_then(|all| all.get(&class)).into_iter().flatten();
    self.budget.each(of.copied()).collect()
  }

  /// The class of `ty`, each type under it paid for where it is found.
  fn class(&mut self, ty: TyId) -> Result<u32, Stop> {
    let mut open = vec![ty];
    while let Some(&at) = open.last() {
      if self.classes.of.contains_key(&at) {
        open.pop();
        continue;
      }
      self.budget.pay()?;
      let before = open.len();
      let class = |ty: &TyId| self.classes.of.get(ty).copied();
      let form = match self.builder.ty_shape(at) {
        Some(Shape::Named(def)) => {
          let args = self.builder.ty_args(at);
          let mut classes: Vec<u32> = Vec::with_capacity(args.len());
          for arg in self.budget.each(args) {
            let arg = arg?;
            match class(arg) {
              Some(class) => classes.push(class),
              None => open.push(*arg),
            }
          }
          Form::Named(def, classes)
        }
        Some(Shape::List(element)) => match class(&element) {
          Some(class) => Form::List(class, self.builder.ty_non_null(element)),
          None => {
            open.push(element);
            continue;
          }
        },
        _ => Form::Other(at),
      };
      // What it is made of comes first.
      if open.len() > before {
        continue;
      }
      let next = dense(self.classes.forms.len());
      let class = *self.classes.forms.entry(form).or_insert(next);
      self.classes.of.insert(at, class);
      open.pop();
    }
    Ok(self.classes.of.get(&ty).copied().unwrap_or(u32::MAX))
  }
}
