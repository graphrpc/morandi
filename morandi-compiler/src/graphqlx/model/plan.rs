//! The plan of a document: what each value of an answer gets, told once for all of the document's
//! braces, with its fragments put in their places.
//!
//! An operation and a fragment choose from values, and there is a table for each step of that:
//!
//! - a [`Place`] is where a value stands that something is chosen from: where the braces of an
//!   operation or of a fragment begin, and each field below whose value has braces of its own;
//! - a [`Case`] is what the values of some types get at a place, since braces can ask one type for
//!   more than another: a place of an object has one case, and one of an interface or of a union
//!   has one for each different answer. A fragment that no object type of the program is of is in
//!   none: it may stand, since another program with the same document may have one, and chooses
//!   nothing;
//! - a [`Site`] is one field of an answer: all that is written under one key, merged;
//! - a [`Spread`] is a fragment that a case holds.
//!
//! All four are numbered in the order of the definitions, and then of a walk that comes to each place
//! before what lies below it. The cases of a place are a run of ids, and so are the sites and the
//! spreads of a case.
//!
//! A `@skip` and an `@include` of a variable are not worked out, since only a request knows what the
//! variable is: they are kept as [`When`] a site or a spread is there.
//!
//! A type has one spelling here, without the `!` of a type argument that says nothing. With
//! `type Page<T> { items: [T!]! }` GraphQL has one `PageUser` for `Page<User>` and `Page<User!>`, and
//! a plan says `Page<User>` of both. So two objects, interfaces or unions of a plan are one in
//! GraphQL exactly when their ids are equal.
//!
//! ```
//! use morandi_compiler::graphqlx::{Def, Model, plan::Below};
//!
//! /// The keys that `def` chooses from an object, and from the objects in it, each behind a dot.
//! fn keys(model: &Model, def: Def<'_>) -> Vec<String> {
//!   let mut keys = Vec::new();
//!   let mut places: Vec<_> = def.place().into_iter().map(|root| (root, String::new())).collect();
//!   while let Some((place, path)) = places.pop() {
//!     for case in model.place(place).cases() {
//!       for site in model.case(case).sites() {
//!         let site = model.site(site);
//!         let key = format!("{path}{}", site.key());
//!         if let Below::Place(below) = site.below() {
//!           places.push((below, format!("{key}.")));
//!         }
//!         keys.push(key);
//!       }
//!     }
//!   }
//!   keys
//! }
//! # let _ = keys;
//! ```

use core::{convert::Infallible, fmt};
use std::{
  collections::{BTreeMap, BTreeSet},
  vec::Vec,
};

use derive_more::{IsVariant, TryUnwrap, Unwrap};
use morandi_lexer::{Tokens, graphqlx::syntactic::SyntacticLexer};

use crate::graphqlx::{
  id::{
    CaseId, DefId, IdRange, MemberId, PlaceId, SelectionId, SiteId, SpreadId, Sym, TyId,
    TypeExprId, ValueId,
  },
  positions::run,
};

use super::{
  Contribution, Model, ObjectEntry, Places, Selection, SelectionArgument, SelectionKind, Value,
  ValueKind, VariableRef,
  planned::{CaseRow, PlaceRow, Plan, SiteRow, SpreadRow},
  table::Run,
};

impl Model {
  /// The place `id` names.
  ///
  /// # Panics
  ///
  /// If `id` is not one of this model's places: an id belongs to the analysis that issued it.
  #[inline]
  pub fn place(&self, id: PlaceId) -> Place<'_> {
    past(id.get(), self.plan.places.len(), "place");
    Place { model: self, id }
  }

  /// The case `id` names.
  ///
  /// # Panics
  ///
  /// If `id` is not one of this model's cases.
  #[inline]
  pub fn case(&self, id: CaseId) -> Case<'_> {
    past(id.get(), self.plan.cases.len(), "case");
    Case { model: self, id }
  }

  /// The site `id` names.
  ///
  /// # Panics
  ///
  /// If `id` is not one of this model's sites.
  #[inline]
  pub fn site(&self, id: SiteId) -> Site<'_> {
    past(id.get(), self.plan.sites.len(), "site");
    Site { model: self, id }
  }

  /// The spread `id` names.
  ///
  /// # Panics
  ///
  /// If `id` is not one of this model's spreads.
  #[inline]
  pub fn spread(&self, id: SpreadId) -> Spread<'_> {
    past(id.get(), self.plan.spreads.len(), "spread");
    Spread { model: self, id }
  }

  /// Gives the model the plan `plan` in place of its own.
  pub(crate) fn set_plan(&mut self, plan: Plan) {
    self.plan = plan;
  }

  /// The definitions with a plan that one of `errors` stands in.
  pub(crate) fn planned_at(&self, errors: &Places) -> Vec<DefId> {
    let is_refused = |def: DefId| {
      let mut parts = self.def(def).contributions();
      parts.any(|part: Contribution<'_>| errors.any_in(part.extent()))
    };
    let planned = self.plan.roots.iter().map(|&(def, _)| def);
    planned.filter(|&def: &DefId| is_refused(def)).collect()
  }

  /// Takes their plan from the definitions `lost`, and from each that spreads a fragment without
  /// one, by way of however many others.
  pub(crate) fn withdraw_plans(&mut self, lost: Vec<DefId>) {
    if lost.is_empty() {
      return;
    }
    // Each fragment with what spreads it.
    let mut spread: Vec<(DefId, DefId)> = Vec::new();
    for &(def, _) in &self.plan.roots {
      for selection in self.def(def).selected() {
        if let SelectionKind::Spread(Some(fragment)) = self.selection(selection).kind() {
          spread.push((fragment, def));
        }
      }
    }
    spread.sort_unstable();
    let mut without: BTreeSet<DefId> = lost.iter().copied().collect();
    let mut next = lost;
    while let Some(fragment) = next.pop() {
      for &(_, by) in run(&spread, fragment.get(), |one| one.0.get()) {
        if without.insert(by) {
          next.push(by);
        }
      }
    }
    self.plan.lose(|def: DefId| without.contains(&def));
  }

  /// Where the braces of `def` begin: `None` for a definition that has none, and for one that is not
  /// planned, since something in it was refused, or in what it spreads, or the schema.
  pub(super) fn root_place(&self, def: DefId) -> Option<PlaceId> {
    self.plan.root(def)
  }

  /// The types that read the fragment `def` as its own type does: none for what is no fragment, and
  /// for one that is not planned.
  pub(super) fn readers(&self, def: DefId) -> &[TyId] {
    let readers = &self.plan.readers;
    readers
      .binary_search_by_key(&def, |&(of, _): &(DefId, Run)| of)
      .ok()
      .and_then(|at: usize| readers.get(at))
      .map_or(&[], |&(_, run)| run.of(&self.plan.reading))
  }
}

/// Refuses the id `id`, of a `what`, where a model holds only `len`.
#[inline]
fn past(id: u32, len: usize, what: &str) {
  assert!(
    (id as usize) < len,
    "{what} id {id} is past the {len} {what}s of this model"
  );
}

/// Where a value stands that something is chosen from.
///
/// `Copy`: it holds the model and an id, and everything it answers is borrowed from the model. So are
/// the other views of the plan.
#[derive(Clone, Copy)]
pub struct Place<'a> {
  model: &'a Model,
  id: PlaceId,
}

impl<'a> Place<'a> {
  /// Its id.
  #[inline]
  pub const fn id(&self) -> PlaceId {
    self.id
  }

  /// The operation or the fragment whose place it is.
  #[inline]
  pub fn of(&self) -> DefId {
    self.row().of
  }

  /// The type of the values there, written nullable and without the lists, the sets and the maps they
  /// stand in: an object, an interface or a union.
  #[inline]
  pub fn ty(&self) -> TyId {
    self.row().ty
  }

  /// The field whose value it is, or `None` where the braces of its definition begin.
  #[inline]
  pub fn under(&self) -> Option<SiteId> {
    self.row().under
  }

  /// Its cases: the rest first, which is what a value gets that meets no condition, one of a type that
  /// a newer server adds among them. An object's place has that one alone.
  #[inline]
  pub fn cases(&self) -> IdRange<CaseId> {
    self.row().cases
  }

  /// The one fragment that is all it chooses, where what stands here reads as that fragment does by
  /// itself: the same cases, and in each the same keys, types and what may be absent, at every depth.
  #[inline]
  pub fn item(&self) -> Option<SpreadId> {
    self.row().item
  }

  fn row(&self) -> &'a PlaceRow {
    let model: &'a Model = self.model;
    &model.plan.places[self.id.get() as usize]
  }
}

impl fmt::Debug for Place<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Place")
      .field("id", &self.id)
      .field("ty", &self.ty())
      .field("under", &self.under())
      .field("cases", &self.cases())
      .finish()
  }
}

/// What the values of some types get at a place.
#[derive(Clone, Copy)]
pub struct Case<'a> {
  model: &'a Model,
  id: CaseId,
}

impl<'a> Case<'a> {
  /// Its id.
  #[inline]
  pub const fn id(&self) -> CaseId {
    self.id
  }

  /// The place whose case it is.
  #[inline]
  pub fn place(&self) -> PlaceId {
    self.row().place
  }

  /// The conditions that its types meet on their way, each `on X` as it is written: none for the rest.
  /// One that holds by what is known around it is not among them.
  #[inline]
  pub fn conditions(&self) -> &'a [TypeExprId] {
    let model: &'a Model = self.model;
    self.row().conditions.of(&model.plan.conditions)
  }

  /// The object type by whose fields it is read: that of a place of an object, and one whose own
  /// condition is written. `None` where it is read by the fields of the interfaces that its braces are
  /// written on, also where one type alone is known to be of it.
  #[inline]
  pub fn object(&self) -> Option<TyId> {
    self.row().object
  }

  /// The object types known to be of it, in id order. At a place of an object they are that one, at
  /// a place of a union its members, and where an interface stands, at the place or among those
  /// members, the objects of the program that implement it. A generic one is among these once for
  /// each instantiation that is written outside the documents, as by the bare name in
  /// `item: Node = Card`, or that one of these leads to, but for those without end that a definition
  /// that [grows](super::Def::grows) leads to. Any other type is of the rest, as one is that a newer
  /// server adds.
  #[inline]
  pub fn types(&self) -> &'a [TyId] {
    let model: &'a Model = self.model;
    self.row().types.of(&model.plan.types)
  }

  /// Its fields, one for each key, in the order in which they are first written.
  ///
  /// It is no order of an answer: where a field is written twice under two conditions, an executor may
  /// answer the second in its own place.
  #[inline]
  pub fn sites(&self) -> IdRange<SiteId> {
    self.row().sites
  }

  /// The fragments that it holds, each once, one that another brings among them.
  #[inline]
  pub fn spreads(&self) -> IdRange<SpreadId> {
    self.row().spreads
  }

  /// The sites that ask one field twice, with arguments that are not the same: for each such field
  /// its first site with each later one that asks it otherwise. A protocol in which a request has
  /// one set of arguments for a field cannot ask them at once.
  ///
  /// Two sites ask one field where it has one name, whichever types it is chosen from: each value of
  /// the case is one object, and that has one field of a name.
  pub fn twice(&self) -> impl Iterator<Item = (SiteId, SiteId)> + use<'a> {
    let model: &'a Model = self.model;
    let mut first: BTreeMap<Sym, SiteId> = BTreeMap::new();
    let mut twice = Vec::new();
    for site in self.sites() {
      let Some(field) = model.site(site).field() else {
        continue;
      };
      let name = model.member(field).sym();
      match first.get(&name) {
        None => {
          first.insert(name, site);
        }
        Some(&before) => {
          let (one, other) = (model.site(before), model.site(site));
          let same = one
            .written()
            .first()
            .zip(other.written().first())
            .is_none_or(|(&one, &other)| {
              match same_arguments(
                model,
                [one, other],
                [true; 2],
                &|_| Ok::<(), Infallible>(()),
              ) {
                Ok(same) => same != Some(false),
                Err(never) => match never {},
              }
            });
          if !same {
            twice.push((before, site));
          }
        }
      }
    }
    twice.into_iter()
  }

  fn row(&self) -> &'a CaseRow {
    let model: &'a Model = self.model;
    &model.plan.cases[self.id.get() as usize]
  }
}

impl fmt::Debug for Case<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Case")
      .field("id", &self.id)
      .field("conditions", &self.conditions())
      .field("object", &self.object())
      .field("types", &self.types())
      .field("sites", &self.sites())
      .field("spreads", &self.spreads())
      .finish()
  }
}

/// One field of an answer: all that is written under one key, merged.
#[derive(Clone, Copy)]
pub struct Site<'a> {
  model: &'a Model,
  id: SiteId,
}

impl<'a> Site<'a> {
  /// Its id.
  #[inline]
  pub const fn id(&self) -> SiteId {
    self.id
  }

  /// The case whose field it is.
  #[inline]
  pub fn case(&self) -> CaseId {
    self.row().case
  }

  /// Its key in the answer: the alias, or the field's name.
  #[inline]
  pub fn key(&self) -> &'a str {
    let model: &'a Model = self.model;
    model.name(self.row().key)
  }

  /// The field: of the case's [`object`](Case::object), and else of the type whose braces it is
  /// written in. `None` for `__typename`.
  #[inline]
  pub fn field(&self) -> Option<MemberId> {
    self.row().field
  }

  /// The type of its value, that of its [`field`](Self::field) under the type arguments of the type
  /// whose field it is.
  #[inline]
  pub fn ty(&self) -> TyId {
    self.row().ty
  }

  /// When it is there.
  #[inline]
  pub fn when(&self) -> When<'a> {
    let model: &'a Model = self.model;
    When {
      plan: &model.plan,
      ways: self.row().when,
    }
  }

  /// What is chosen from its value.
  #[inline]
  pub fn below(&self) -> Below {
    self.row().below
  }

  /// The types of its case whose own field is of another type than [`ty`](Self::ty), in id order:
  /// none where the case is read by the fields of one object.
  #[inline]
  pub fn narrowed(&self) -> &'a [Narrowed] {
    let model: &'a Model = self.model;
    self.row().narrowed.of(&model.plan.narrowed)
  }

  /// Each field that is written for it, in the order in which they are come to.
  #[inline]
  pub fn written(&self) -> &'a [SelectionId] {
    let model: &'a Model = self.model;
    self.row().written.of(&model.plan.written)
  }

  /// The arguments that it is given, each with its value: what a default would fill in is not among
  /// them.
  pub fn arguments(&self) -> impl Iterator<Item = (MemberId, Bound<'a>)> + use<'a> {
    let model: &'a Model = self.model;
    let of = model.place(model.case(self.case()).place()).of();
    let taken = self.field().map_or(IdRange::new(0, 0), |field: MemberId| {
      model.member(field).arguments()
    });
    let written = self.written().first().map(|&first| model.selection(first));
    written
      .into_iter()
      .flat_map(|field: Selection<'a>| field.arguments())
      .filter_map(move |given: SelectionArgument<'a>| {
        let argument = taken
          .into_iter()
          .find(|&argument: &MemberId| model.member(argument).sym() == given.sym())?;
        let value = given.value()?;
        Some((argument, Bound { model, value, of }))
      })
  }

  fn row(&self) -> &'a SiteRow {
    let model: &'a Model = self.model;
    &model.plan.sites[self.id.get() as usize]
  }
}

impl fmt::Debug for Site<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Site")
      .field("id", &self.id)
      .field("key", &self.key())
      .field("ty", &self.ty())
      .field("when", &self.when())
      .field("below", &self.below())
      .finish()
  }
}

/// A type of a case whose own field is of another type than the site says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Narrowed {
  of: TyId,
  field: MemberId,
  ty: TyId,
}

impl Narrowed {
  /// The object type `of` has the field `field`, of the type `ty`.
  #[inline]
  pub const fn new(of: TyId, field: MemberId, ty: TyId) -> Self {
    Self { of, field, ty }
  }

  /// The object type.
  #[inline]
  pub const fn of(&self) -> TyId {
    self.of
  }

  /// Its own field.
  #[inline]
  pub const fn field(&self) -> MemberId {
    self.field
  }

  /// The type of that field.
  #[inline]
  pub const fn ty(&self) -> TyId {
    self.ty
  }
}

/// What an argument is given where a site stands: a value, and whose the variables in it are.
#[derive(Clone, Copy)]
pub struct Bound<'a> {
  model: &'a Model,
  value: ValueId,
  /// The definition whose plan it stands in.
  of: DefId,
}

impl<'a> Bound<'a> {
  /// The value, as the operation or the fragment that writes the field gives it.
  #[inline]
  pub fn value(&self) -> Value<'a> {
    self.model.value(self.value)
  }

  /// The variable of the plan's definition that `used`, one of those in the value, is. `None` in
  /// the plan of a fragment that declares none of the name: the operation that spreads it does.
  pub fn variable(&self, used: VariableRef) -> Option<MemberId> {
    used.declared().or_else(|| {
      let variables = self.model.def(self.of).variables();
      variables
        .into_iter()
        .find(|&one: &MemberId| self.model.member(one).sym() == used.name())
    })
  }

  /// Whether it is the same in every request: whether no variable is in it, nor in a literal that
  /// is kept as it is written.
  pub fn is_constant(&self) -> bool {
    let model = self.model;
    let mut pending = Vec::from([self.value]);
    while let Some(value) = pending.pop() {
      match model.value(value).kind() {
        ValueKind::Variable(_) => return false,
        kind => pending.extend(kind.held()),
      }
    }
    true
  }
}

impl fmt::Debug for Bound<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Bound")
      .field("value", &self.value)
      .field("of", &self.of)
      .finish()
  }
}

/// Whether two selected fields are given the same arguments, in whatever order: `None` where they are
/// as far as both are known. One that is not `whole` may still need another argument. `pay` is asked
/// for each name, each value and the length of each text, before it is compared: what it answers ends
/// the comparison.
pub(crate) fn same_arguments<E>(
  model: &Model,
  fields: [SelectionId; 2],
  whole: [bool; 2],
  pay: &dyn Fn(usize) -> Result<(), E>,
) -> Result<Option<bool>, E> {
  for field in fields {
    pay(model.selection(field).arguments().len())?;
  }
  let [(a, all), (b, others)] = fields.map(|field| given(model, field));
  let (all, others) = (all && whole[0], others && whole[1]);
  // One that the other is not given says that they differ, unless it may still be given it.
  let more = |one: &Given, other: &Given| one.keys().any(|name| !other.contains_key(name));
  if others && more(&a, &b) || all && more(&b, &a) {
    return Ok(Some(false));
  }
  let mut known = all && others;
  for (name, &value) in &a {
    let Some(&other) = b.get(name) else {
      continue;
    };
    match same_value(model, value, other, pay)? {
      Some(false) => return Ok(Some(false)),
      same => known &= same.is_some(),
    }
  }
  Ok(known.then_some(true))
}

/// The arguments that a field is given, by their names, each with its value, where that is known.
type Given = BTreeMap<Sym, Option<ValueId>>;

/// What the selected field `id` is given, and whether each name there is one of an argument: nobody
/// knows which is meant by one that is not.
fn given(model: &Model, id: SelectionId) -> (Given, bool) {
  let mut given = Given::new();
  let mut all = true;
  for argument in model.selection(id).arguments() {
    if argument.argument().is_none() {
      all = false;
      continue;
    }
    given
      .entry(argument.sym())
      // Nor which of two values, under one name.
      .and_modify(|value: &mut Option<ValueId>| *value = None)
      .or_insert(argument.value());
  }
  (given, all)
}

/// Whether `a` and `b` are one value, however each is written, as `1` and `[1]` are for a list: `None`
/// where they are as far as both are known. What a default filled in is not the same as what is
/// written, though it be of one value, since a server is asked what is written. `pay` is asked for
/// what is compared, before.
fn same_value<E>(
  model: &Model,
  a: Option<ValueId>,
  b: Option<ValueId>,
  pay: &dyn Fn(usize) -> Result<(), E>,
) -> Result<Option<bool>, E> {
  let (Some(a), Some(b)) = (a, b) else {
    return Ok(None);
  };
  let mut known = true;
  let text = |octets: usize| pay(octets / TEXT_STEP);
  pay(1)?;
  let mut pending = Vec::from([(a, b)]);
  while let Some((a, b)) = pending.pop() {
    let same = match (model.value(a).kind(), model.value(b).kind()) {
      (ValueKind::List(one), ValueKind::List(other))
      | (ValueKind::Set(one), ValueKind::Set(other)) => {
        one.len() == other.len() && {
          pay(one.len())?;
          pending.extend(one.iter().copied().zip(other.iter().copied()));
          true
        }
      }
      (ValueKind::Map(one), ValueKind::Map(other)) => {
        one.len() == other.len() && {
          pay(one.len().saturating_mul(2))?;
          for (&(key, value), &(other_key, other_value)) in one.iter().zip(other) {
            pending.extend([(key, other_key), (value, other_value)]);
          }
          true
        }
      }
      (ValueKind::Object(one), ValueKind::Object(other)) => {
        one.len() == other.len() && {
          pay(one.len())?;
          one
            .iter()
            .zip(other)
            .all(|(one, other): (&ObjectEntry, &ObjectEntry)| {
              pending.push((one.value(), other.value()));
              one.field() == other.field() && one.name().is_some() == other.name().is_some()
            })
        }
      }
      (ValueKind::Variant(one), ValueKind::Variant(other)) => {
        pay(1)?;
        pending.extend(one.value().zip(other.value()));
        one.member() == other.member() && one.value().is_some() == other.value().is_some()
      }
      (ValueKind::Variable(one), ValueKind::Variable(other)) => one.name() == other.name(),
      (ValueKind::Int(one), ValueKind::Int(other)) => {
        text(one.magnitude().len())?;
        one.is_negative() == other.is_negative() && one.magnitude() == other.magnitude()
      }
      (ValueKind::Float(one), ValueKind::Float(other)) => {
        one.to_f64().to_bits() == other.to_f64().to_bits()
      }
      (ValueKind::String(one), ValueKind::String(other)) => {
        text(one.len())?;
        one == other
      }
      (ValueKind::Bytes(one), ValueKind::Bytes(other)) => {
        text(one.len())?;
        one == other
      }
      (ValueKind::Literal(one), ValueKind::Literal(other)) => {
        // Two of one value can be of any two lengths, by what stands between their tokens.
        text(one.text().len().saturating_add(other.text().len()))?;
        one.kind() == other.kind() && same_tokens(one.text(), other.text())
      }
      (ValueKind::Unresolved, _) | (_, ValueKind::Unresolved) => {
        known = false;
        true
      }
      (one, other) => one == other,
    };
    if !same {
      return Ok(Some(false));
    }
  }
  Ok(known.then_some(true))
}

/// How many octets of a text are compared in one step.
pub(crate) const TEXT_STEP: usize = 64;

/// Whether two literals are of the same tokens, whatever stands between those.
fn same_tokens(a: &str, b: &str) -> bool {
  if a == b {
    return true;
  }
  let one = Tokens::<SyntacticLexer<'_>>::new(a).map(|token| token.data);
  let other = Tokens::<SyntacticLexer<'_>>::new(b).map(|token| token.data);
  one.eq(other)
}

/// What is chosen from the value of a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, IsVariant, Unwrap, TryUnwrap)]
#[unwrap(ref, ref_mut)]
#[try_unwrap(ref, ref_mut)]
#[non_exhaustive]
pub enum Below {
  /// It comes whole: a scalar, an enum, or a list, a set or a map of them.
  Nothing,
  /// The place where its value stands, or where what its lists, sets and maps hold does.
  Place(PlaceId),
}

/// A fragment that a case holds.
#[derive(Clone, Copy)]
pub struct Spread<'a> {
  model: &'a Model,
  id: SpreadId,
}

impl<'a> Spread<'a> {
  /// Its id.
  #[inline]
  pub const fn id(&self) -> SpreadId {
    self.id
  }

  /// The case that holds it.
  #[inline]
  pub fn case(&self) -> CaseId {
    self.row().case
  }

  /// The fragment.
  #[inline]
  pub fn fragment(&self) -> DefId {
    self.row().fragment
  }

  /// The spread whose fragment brings it, or `None` where it is spread in the braces of the place's
  /// own definition.
  #[inline]
  pub fn through(&self) -> Option<SpreadId> {
    self.row().through
  }

  /// When it is there.
  #[inline]
  pub fn when(&self) -> When<'a> {
    let model: &'a Model = self.model;
    When {
      plan: &model.plan,
      ways: self.row().when,
    }
  }

  fn row(&self) -> &'a SpreadRow {
    let model: &'a Model = self.model;
    &model.plan.spreads[self.id.get() as usize]
  }
}

impl fmt::Debug for Spread<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Spread")
      .field("id", &self.id)
      .field("fragment", &self.fragment())
      .field("through", &self.through())
      .field("when", &self.when())
      .finish()
  }
}

/// When a site or a spread is there: always, or as the variables of a request say.
///
/// It is said of what holds it: where a site is there only when `$a` is, nothing below it says that
/// again.
#[derive(Clone, Copy)]
pub struct When<'a> {
  plan: &'a Plan,
  ways: Run,
}

impl<'a> When<'a> {
  /// Whether it is there whatever the variables are, as far as one way says so, or two that differ
  /// in one variable. Where it takes more of them, as with the six in which some two of three
  /// variables are alike, it is `false`, and [`ways`](Self::ways) has them all.
  #[inline]
  pub const fn is_always(&self) -> bool {
    self.ways.len == 0
  }

  /// The ways in which it is there: in any of them, each of which asks all that it lists. Two that
  /// ask the same, but for one variable that the one wants and the other does not, are one without
  /// it. None where it is always there.
  #[inline]
  pub fn ways(&self) -> impl ExactSizeIterator<Item = &'a [VariableIs]> + use<'a> {
    let plan: &'a Plan = self.plan;
    let ways: &'a [Run] = self.ways.of(&plan.ways);
    ways.iter().map(|way: &Run| way.of(&plan.asked))
  }
}

impl fmt::Debug for When<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if self.is_always() {
      return f.write_str("Always");
    }
    f.debug_set().entries(self.ways()).finish()
  }
}

/// A variable, and what it has to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VariableIs {
  name: Sym,
  declared: Option<MemberId>,
  value: bool,
}

impl VariableIs {
  /// The variable `name`, which is `declared` where the plan's own definition declares it, is `value`.
  #[inline]
  pub const fn new(name: Sym, declared: Option<MemberId>, value: bool) -> Self {
    Self {
      name,
      declared,
      value,
    }
  }

  /// The variable's name, without its `$`.
  #[inline]
  pub const fn name(&self) -> Sym {
    self.name
  }

  /// The variable, of the operation or of the fragment whose plan it stands in. `None` in the plan of
  /// a fragment that declares none of the name: the operation that spreads the fragment does.
  #[inline]
  pub const fn declared(&self) -> Option<MemberId> {
    self.declared
  }

  /// What it has to be: `true` for an `@include`, `false` for a `@skip`.
  #[inline]
  pub const fn value(&self) -> bool {
    self.value
  }
}
