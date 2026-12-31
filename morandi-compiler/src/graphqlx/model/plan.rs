//! The plan of a document: what each value of an answer gets, told once for all of the document's
//! braces, with its fragments put in their places.
//!
//! An operation and a fragment choose from values, and there is a table for each step of that:
//!
//! - a [`Place`] is where a value stands that something is chosen from: where the braces of an
//!   operation or of a fragment begin, and each field below whose value has braces of its own;
//! - a [`Case`] is what the values of some types get at a place, since braces can ask one type for
//!   more than another: a place of an object has one case, and one of an interface or of a union has
//!   one for each different answer;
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

use core::fmt;

use derive_more::{IsVariant, TryUnwrap, Unwrap};

use crate::graphqlx::id::{
  CaseId, DefId, IdRange, MemberId, PlaceId, SiteId, SpreadId, Sym, TyId, TypeExprId,
};

use super::{
  Model,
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
  #[cfg(feature = "test-support")]
  pub(crate) fn set_plan(&mut self, plan: Plan) {
    self.plan = plan;
  }

  /// Where the braces of `def` begin: `None` for a definition that has none, and for one that is not
  /// planned, since something it chooses was refused.
  pub(super) fn root_place(&self, def: DefId) -> Option<PlaceId> {
    let roots = &self.plan.roots;
    let at = roots
      .binary_search_by_key(&def, |&(of, _): &(DefId, PlaceId)| of)
      .ok()?;
    roots.get(at).map(|&(_, place): &(DefId, PlaceId)| place)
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

  /// The object types known to be of it, in id order. One that a newer server adds is of the rest.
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

  /// The type of its value, that of `field` under the type arguments of its place.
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
  /// Whether it is there whatever the variables are.
  #[inline]
  pub const fn is_always(&self) -> bool {
    self.ways.len == 0
  }

  /// The ways in which it is there: in any of them, each of which asks all that it lists. None where
  /// it is always there.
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
