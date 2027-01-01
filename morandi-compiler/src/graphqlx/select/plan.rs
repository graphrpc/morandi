//! The plan of the documents: what each value of an answer gets, with the fragments put in their
//! places. It runs behind coercion, and writes the tables that [`plan`](crate::graphqlx::plan)'s
//! views read.
//!
//! # What is asked first
//!
//! - **Fields of one key are one field:** `field-selection-merging`, asked over the written fields
//!   and without a look at `@skip` and `@include`, as GraphQL asks it, so that a document is right
//!   here where it is right there; [`merge`] says how. It is said once of a key in a place, and of
//!   what a fragment brings at the fragment, not where it is spread.
//! - **A subscription has one field at its root,** no `__typename`, and nothing there under a
//!   `@skip` or an `@include`, since it is settled before a variable has a value:
//!   `single-root-field`. That it has none is said where nothing that stands there was refused.
//! - **A variable that an operation, or a fragment it reaches, uses is declared by the operation,**
//!   `all-variable-uses-defined`, and of a type that fits where the fragment uses it,
//!   `all-variable-usages-are-allowed`. A fragment of a library that uses one is refused itself: it
//!   would catch a variable by the chance of its name.
//!
//! Each is asked of what is known, so that one mistake hides no other, and is not told again as
//! another: nothing is concluded from a field that is not there, from a type or a value that nobody
//! knows, from an argument that a field takes none of or still needs, nor from a fragment that may
//! not stand where it does. Planned is then each definition that is right, in which nothing was
//! refused and every value is known, if all that it spreads is planned; but for one that chooses a
//! field from an object by way of an interface, where the object has none that can be read like
//! that: none of the name, one whose type nobody knows, one with something to choose from where
//! nothing is chosen, or the other way round, or one that does not take what it is given. That is
//! refused where the object is, and nobody knows what the answer holds.
//!
//! The rules walk when every phase is through. What one of them refuses loses its plan then, and so
//! does what spreads it.
//!
//! The types of what an answer holds are told apart as GraphQL tells them, here and below, and not
//! as they are written: [`one`](super::one) says which are one.
//!
//! # How a place is planned
//!
//! What stands at a place is of the type that is known there and of each type that braces are
//! written on: fields that are one may have braces on several. Its type is the narrowest of them.
//!
//! Of an object there is one case. Else each object type of the program that can stand there goes
//! through the braces, spreads and inline fragments among them, and the conditions are noted that
//! it meets on its way, but for one that holds by what is declared of what is known around it.
//! Types with the same conditions are one case, those with none the rest, to which each type that a
//! newer schema adds belongs. So there is one case for each different answer, and not one for each
//! type. A condition that none of them meets is in no case, and neither is what its fragment
//! chooses: it may stand, as [`possible`](super::possible) says, and nothing comes of it.
//!
//! What a case gets is what an executor collects, but that a condition on a variable is kept and
//! not worked out: a field is there in any of the ways to it, and a way asks all of the variables
//! on it, from the definition's own braces on. Of what stands below a field only that is said which
//! the field itself does not say: what each way to the field asks is left out there, what is there
//! in each of those ways is there always, and what can be in none of them is not there.
//!
//! A case that an object's own condition is written for is read by that object's fields, whose
//! types may be narrower than the interface's. Any other is read by the fields of the types that
//! the braces are written on, also where one type alone is known to be of it: a second one that a
//! newer schema has must not change what the first is read as.
//!
//! # What it costs
//!
//! What the phase before it left of `Limits::max_selection_steps` pays, and before each step as
//! there: for each of the braces that stand together in a place, for each selection that is come to,
//! however often fragments bring it, for each type that a condition is held against, for each object
//! type looked at, for each pair of a site and an object type of its case, for each variable of a
//! way that is read or kept, for each two fields of one key that are held against each other, and
//! for each list and each map of their types and each value of their arguments on the way. Past it
//! the definition is `resource-limit`, at its name, and nothing is planned: a plan is whole, or
//! there is none.

use std::{
  collections::{BTreeMap, BTreeSet},
  vec,
  vec::Vec,
};

use tokora::diagnostic::Location;

use crate::graphqlx::{
  builtin::{CORE, DIRECTIVE},
  declare::Declarations,
  diagnostic::Reporter,
  id::{
    ApplicationId, CaseId, DefId, IdRange, MemberId, PlaceId, SelectionId, SiteId, Sym, TyId,
    TypeExprId, dense,
  },
  instantiate::binding,
  model::{
    DefKind, Executable, ModelBuilder, Places, Plan, Resolution, RootOperation, Selected,
    SelectionKind, Shape, ValueKind,
    plan::{Below, Narrowed, VariableIs},
  },
  raw::RawValues,
  resolve::Scopes,
  source::SourceMap,
  types::{Stop, Types},
};

use super::{Budget, Chosen, Documents, HeldBack, Select, possible::Meeting};

mod merge;
mod variables;

pub(super) use merge::Conflict;

/// The places, the cases and the sites of a plan, and which place reads as which other.
pub(super) struct Planner<'q, 's, 'd, 'x, 'p> {
  /// What both phases ask of the types.
  pub(super) select: &'q mut Select<'s, 'd, 'x, 'p>,
  /// `core`'s `@skip` and `@include`.
  skip: Option<DefId>,
  include: Option<DefId>,
  /// What is asked for each selection that has a condition to be there.
  conditions: BTreeMap<SelectionId, Conditional>,
  /// Every set of variables met so far.
  ways: Ways,
  /// Whether each type is always of another, for the pairs asked.
  implied: BTreeMap<(TyId, TyId), bool>,
  /// The type that each fragment is on, by its place among the operations and fragments.
  on: Vec<Option<TyId>>,
  /// Whether conditions are passed over.
  blind: bool,
  /// What is written.
  plan: Plan,
  /// The one fragment that is all that each place chooses, by the place.
  lone: Vec<Option<u32>>,
  /// Where the errors stand that were reported before.
  errors: Places,
  /// The fields at which it was said that they are not one with another of their key, each with the
  /// definition that it was said of.
  told: BTreeMap<SelectionId, DefId>,
}

/// Plans the operations and the fragments of `builder`, of which `documents` says what the phase
/// that held them against types found, and `values` what they give. What it passes over it notes in
/// `held_back`.
#[allow(
  clippy::too_many_arguments,
  reason = "each is a phase's own answer or a store the phases share"
)]
pub(crate) fn plan(
  documents: Documents,
  declarations: &Declarations<'_, '_>,
  scopes: &Scopes<'_>,
  sources: &SourceMap,
  values: &RawValues<'_>,
  types: &mut Types,
  builder: &mut ModelBuilder,
  reporter: &mut Reporter,
  held_back: &mut HeldBack,
) {
  let Documents {
    kept,
    spreads,
    mut refused,
  } = documents;
  if refused.is_empty() {
    return;
  }
  // Whichever phase reported it, one that an error stands in is not planned.
  let errors = Places::new(reporter.marks());
  for (index, refused) in refused.iter_mut().enumerate() {
    let extent = builder.executable_extent(index);
    *refused |= extent.is_some_and(|extent: Location| errors.any_in(extent));
  }
  // Nor is one with a value that nobody knows.
  for &def in &held_back.unknown {
    let index = builder.executable_index(def);
    if let Some(slot) = index.and_then(|index: usize| refused.get_mut(index)) {
      *slot = true;
    }
  }
  let (skip, include) = (
    binding(declarations, builder, CORE, DIRECTIVE, b"skip"),
    binding(declarations, builder, CORE, DIRECTIVE, b"include"),
  );
  let mut select = Select::again(
    kept,
    declarations,
    scopes,
    sources,
    values,
    types,
    builder,
    reporter,
    held_back,
  );
  let count = refused.len();
  let mut planner = Planner {
    skip,
    include,
    conditions: BTreeMap::new(),
    ways: Ways::new(),
    implied: BTreeMap::new(),
    on: vec![None; count],
    blind: false,
    plan: Plan::default(),
    lone: Vec::new(),
    errors,
    told: BTreeMap::new(),
    select: &mut select,
  };
  if let Err((def, stop)) = planner.read() {
    planner.select.stopped(def, stop);
    return;
  }
  let order = spreads.order();
  let mut whole: Vec<bool> = vec![false; count];
  // A fragment comes before what spreads it. On a circle one comes that is not judged yet.
  for &index in &order {
    let Some(executable) = planner.select.builder.executable(index as usize) else {
      continue;
    };
    let is_whole = |index: u32| whole.get(index as usize) == Some(&true);
    let known = refused.get(index as usize) == Some(&false)
      && spreads.of(index).iter().all(|edge| is_whole(edge.to));
    match planner.judge(&executable, index, &spreads) {
      Ok(right) => {
        if let Some(slot) = whole.get_mut(index as usize) {
          *slot = known && right;
        }
      }
      Err(stop) => {
        planner.select.stopped(executable.def, stop);
        return;
      }
    }
  }
  // What an object has for a field of its interface is looked for here, and not before. Where nobody
  // knows that, the definition is planned like the others and loses its plan once all of them are.
  let mut lost: Vec<DefId> = Vec::new();
  for (index, _) in whole.iter().enumerate().filter(|(_, whole)| **whole) {
    let Some(executable) = planner.select.builder.executable(index) else {
      continue;
    };
    planner.select.known = true;
    if let Err(stop) = planner.define(&executable) {
      planner.select.stopped(executable.def, stop);
      return;
    }
    if !planner.select.known {
      lost.push(executable.def);
    }
  }
  if let Err((def, stop)) = planner.items(&order).and_then(|()| planner.readers()) {
    planner.select.stopped(def, stop);
    return;
  }
  let plan = planner.plan;
  builder.set_plan(plan);
  builder.withdraw_plans(lost);
}

/// A variable, and what it has to be.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Asks {
  /// Its name.
  name: Sym,
  /// What it has to be.
  value: bool,
}

/// Sets of variables, each with what every one of them has to be. A set is known by its place; the
/// first is the empty one.
///
/// A way has a variable for each condition on it, so what is kept of a long one grows with the
/// square of its length: a set's variables are paid for before they are read or kept, each a step of
/// the phase's budget.
struct Ways {
  /// Each set, sorted.
  sets: Vec<Vec<Asks>>,
  /// Where each is.
  places: BTreeMap<Vec<Asks>, u32>,
}

/// The empty set of variables: what is there always.
const ALWAYS: u32 = 0;

impl Ways {
  /// The empty set alone.
  fn new() -> Self {
    Self {
      sets: vec![Vec::new()],
      places: BTreeMap::from([(Vec::new(), ALWAYS)]),
    }
  }

  /// The variables of the set at `at`.
  fn of(&self, at: u32) -> &[Asks] {
    self.sets.get(at as usize).map_or(&[], |set| set.as_slice())
  }

  /// Where `set`, sorted, is.
  fn keep(&mut self, budget: &Budget, set: Vec<Asks>) -> Result<u32, Stop> {
    budget.pay_for(set.len())?;
    if let Some(&at) = self.places.get(&set) {
      return Ok(at);
    }
    let at = dense(self.sets.len());
    self.sets.push(set.clone());
    self.places.insert(set, at);
    Ok(at)
  }

  /// The set at `at` with `asks`, sorted, in one pass over both: `None` when one variable had to be
  /// both.
  fn with(&mut self, budget: &Budget, at: u32, asks: &[Asks]) -> Result<Option<u32>, Stop> {
    if asks.is_empty() {
      return Ok(Some(at));
    }
    let (mut ours, mut theirs) = (self.of(at), asks);
    let count = ours.len().saturating_add(theirs.len());
    budget.pay_for(count)?;
    let mut set: Vec<Asks> = Vec::with_capacity(count);
    while let (Some((one, rest)), Some((other, others))) =
      (ours.split_first(), theirs.split_first())
    {
      let order = one.name.cmp(&other.name);
      if order.is_eq() && one.value != other.value {
        return Ok(None);
      }
      if order.is_le() {
        set.push(*one);
        ours = rest;
      } else {
        set.push(*other);
      }
      if order.is_ge() {
        theirs = others;
      }
    }
    set.extend_from_slice(ours);
    set.extend_from_slice(theirs);
    self.keep(budget, set).map(Some)
  }

  /// Whether each variable of the set at `few` is in the one at `many`.
  fn within(&self, budget: &Budget, few: u32, many: u32) -> Result<bool, Stop> {
    let (few, many) = (self.of(few), self.of(many));
    budget.pay()?;
    if few.len() > many.len() {
      return Ok(false);
    }
    budget.pay_for(few.len())?;
    Ok(few.iter().all(|one: &Asks| many.binary_search(one).is_ok()))
  }

  /// Whether one of `ways` asks nothing beside what the set at `at` asks.
  fn any_within(&self, budget: &Budget, ways: &[u32], at: u32) -> Result<bool, Stop> {
    for &one in ways {
      if self.within(budget, one, at)? {
        return Ok(true);
      }
    }
    Ok(false)
  }

  /// Whether what is there in the ways `ways` is there in each of `others` too.
  fn cover(&self, budget: &Budget, ways: &[u32], others: &[u32]) -> Result<bool, Stop> {
    for &at in others {
      if !self.any_within(budget, ways, at)? {
        return Ok(false);
      }
    }
    Ok(true)
  }

  /// The set at `many` without the one variable that the set at `few` has otherwise, when it has all
  /// the others of `few` too: what is there in either way does not turn on that variable in `many`.
  fn reduced(&mut self, budget: &Budget, few: u32, many: u32) -> Result<Option<u32>, Stop> {
    budget.pay()?;
    let (one, other) = (self.of(few), self.of(many));
    if one.len() > other.len() {
      return Ok(None);
    }
    budget.pay_for(one.len())?;
    let mut place = None;
    for one in one {
      let Ok(at) = other.binary_search_by_key(&one.name, |has: &Asks| has.name) else {
        return Ok(None);
      };
      if other.get(at) != Some(one) && place.replace(at).is_some() {
        return Ok(None);
      }
    }
    let Some(place) = place else {
      return Ok(None);
    };
    budget.pay_for(other.len())?;
    let mut set = other.to_vec();
    set.remove(place);
    self.keep(budget, set).map(Some)
  }

  /// Adds the way `at` to `ways`, which stay as few as they can be told in: none of them asks all
  /// that another does, nor all but one variable that it asks and that the other wants otherwise.
  /// So what is there with a variable and without it is there whatever it is.
  fn join(&mut self, budget: &Budget, ways: &mut Vec<u32>, at: u32) -> Result<(), Stop> {
    let mut next = vec![at];
    while let Some(mut at) = next.pop() {
      let mut index = 0;
      while let Some(&one) = ways.get(index) {
        index = match self.reduced(budget, one, at)? {
          // What is left of it is held against each of them anew.
          Some(less) => {
            at = less;
            0
          }
          None => index.saturating_add(1),
        };
      }
      if self.any_within(budget, ways, at)? {
        continue;
      }
      let mut kept = Vec::with_capacity(ways.len().saturating_add(1));
      for &one in ways.iter() {
        if self.within(budget, at, one)? {
          continue;
        }
        match self.reduced(budget, at, one)? {
          Some(less) => next.push(less),
          None => kept.push(one),
        }
      }
      kept.push(at);
      *ways = kept;
    }
    Ok(())
  }

  /// What every one of `ways` asks.
  fn common(&self, budget: &Budget, ways: &[u32]) -> Result<Vec<Asks>, Stop> {
    let Some((&first, rest)) = ways.split_first() else {
      return Ok(Vec::new());
    };
    budget.pay_for(self.of(first).len())?;
    let mut common = self.of(first).to_vec();
    for &way in rest {
      let set = self.of(way);
      budget.pay_for(common.len().saturating_add(1))?;
      common.retain(|one: &Asks| set.binary_search(one).is_ok());
    }
    Ok(common)
  }
}

/// A pair of braces, the type that they choose from, and what is asked of the variables for them to
/// be there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Part {
  /// The first selection in them.
  first: SelectionId,
  /// One past the last, at every depth.
  end: SelectionId,
  /// The type, written nullable.
  scope: TyId,
  /// The variables, a set of [`Ways`].
  all: u32,
}

/// `parts`, each once: the same braces under the same conditions say nothing new.
pub(super) fn once(mut parts: Vec<Part>) -> Vec<Part> {
  let mut seen: BTreeSet<Part> = BTreeSet::new();
  parts.retain(|&part: &Part| seen.insert(part));
  parts
}

/// A field that a value comes to.
#[derive(Clone, Copy)]
pub(super) struct Field {
  /// The selection.
  id: SelectionId,
  /// The type of the braces that it is written in.
  scope: TyId,
  /// The conditions on the way to it, a set of [`Ways`].
  all: u32,
}

/// A fragment that a value comes to.
struct Come {
  /// The fragment, by its place among the operations and fragments.
  fragment: u32,
  /// The one that brings it first, among those that the value comes to.
  through: Option<u32>,
  /// The ways to it.
  ways: Vec<u32>,
}

/// All that a value comes to.
#[derive(Default)]
pub(super) struct Reached {
  /// The fields that are known, in the order in which an executor collects them.
  fields: Vec<Field>,
  /// The fragments, each once.
  spreads: Vec<Come>,
  /// The conditions that it met, but for those that hold by what is known around them.
  met: BTreeSet<TyId>,
  /// The selections under a `@skip` or an `@include`, where those are passed over.
  passed: Vec<SelectionId>,
  /// Whether nobody knows of something what it brings, or whether it comes, since it was refused, or
  /// what that turns on.
  lost: bool,
}

/// Which conditions a value meets, beside those that hold by what is known of it.
#[derive(Clone, Copy)]
enum Meets<'m> {
  /// Every one: the value is of whichever type is asked.
  All,
  /// None.
  None,
  /// Those that each value of this object type meets.
  Object(TyId),
  /// These, sorted.
  These(&'m [TyId]),
}

/// Whether a value enters what stands on a type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Enters {
  /// It does not.
  No,
  /// It does, by what is known of it.
  Known,
  /// It does, and is of that type besides.
  Met,
}

/// One pair of braces on the way.
struct Frame {
  /// The next selection, and one past the last.
  next: SelectionId,
  end: SelectionId,
  /// The type that they choose from.
  scope: TyId,
  /// The conditions on the way to them.
  all: u32,
  /// How many types were known of the value around them.
  known: usize,
  /// The fragment whose braces they are in, of those that the value came to.
  through: Option<u32>,
}

/// A place that is still to be planned.
struct Pending {
  under: Option<SiteId>,
  /// The type of the values there.
  ty: TyId,
  parts: Vec<Part>,
  /// The ways in which a value is there, from the definition's own braces on: each a set of
  /// [`Ways`].
  ways: Vec<u32>,
}

/// When a value of a place is there.
struct Above {
  /// The ways, of which none asks all that another does.
  ways: Vec<u32>,
  /// What every one of them asks.
  common: Vec<Asks>,
}

/// The object types that come to one answer.
struct Class {
  types: Vec<TyId>,
  reached: Reached,
}

impl Planner<'_, '_, '_, '_, '_> {
  /// Reads which selections have a condition, and the type that each fragment is on, where it is
  /// known. Of a stop, it answers at which definition.
  fn read(&mut self) -> Result<(), (DefId, Stop)> {
    for index in 0..self.on.len() {
      let Some(executable) = self.select.builder.executable(index) else {
        continue;
      };
      if executable.operation.is_none() {
        let def = executable.def;
        let on = self
          .select
          .fragment_on(def)
          .and_then(|on: Option<TyId>| on.map(|on: TyId| self.chosen_from(on)).transpose())
          .map_err(|stop: Stop| (def, stop))?;
        if let Some(slot) = self.on.get_mut(index) {
          *slot = on;
        }
      }
      for id in executable.selections {
        let count = self.select.builder.selection_applications(id).len();
        let mut asks: Vec<Asks> = Vec::new();
        let (mut first, mut never) = (None, false);
        for at in 0..count {
          let application = self
            .select
            .builder
            .selection_applications(id)
            .get(at)
            .copied();
          let Some(application) = application else {
            continue;
          };
          let Some(asked) = self.condition(application) else {
            continue;
          };
          first = first.or(Some(application));
          match asked {
            Condition::Always => {}
            Condition::Never => never = true,
            Condition::If(one) => asks.push(one),
          }
        }
        if let Some(first) = first {
          asks.sort_unstable();
          asks.dedup();
          // Or one is once wanted and once not.
          never |= asks
            .iter()
            .zip(asks.iter().skip(1))
            .any(|(one, next): (&Asks, &Asks)| one.name == next.name);
          let asks = (!never).then_some(asks);
          self.conditions.insert(id, Conditional { first, asks });
        }
      }
    }
    Ok(())
  }

  /// What `application` asks for its selection to be there, when it is a `@skip` or an `@include`, by
  /// its argument `if`: a program can declare the directive with others, in any order. Nothing, where
  /// that was refused.
  fn condition(&mut self, application: ApplicationId) -> Option<Condition> {
    self.select.types.tick();
    let model = self.select.builder.so_far();
    let applied = model.application(application);
    let Resolution::Resolved(directive) = applied.directive() else {
      return None;
    };
    let wanted = if self.include == Some(directive) {
      true
    } else if self.skip == Some(directive) {
      false
    } else {
      return None;
    };
    let given = applied.arguments().iter().find(|given| {
      let builder = &*self.select.builder;
      let name = builder.member_name(given.argument());
      name.is_some_and(|name: Sym| builder.spelling(name) == b"if")
    });
    Some(match given.map(|given| model.value(given.value()).kind()) {
      Some(ValueKind::Bool(value)) if value != wanted => Condition::Never,
      Some(ValueKind::Variable(variable)) => Condition::If(Asks {
        name: variable.name(),
        value: wanted,
      }),
      _ => Condition::Always,
    })
  }

  /// The conditions on the selection `id` beside those of `all`: `None` where it is never there.
  fn when(&mut self, id: SelectionId, all: u32) -> Result<Option<u32>, Stop> {
    if self.blind {
      return Ok(Some(all));
    }
    let Some(condition) = self.conditions.get(&id) else {
      return Ok(Some(all));
    };
    match &condition.asks {
      None => Ok(None),
      Some(asks) => self.ways.with(&self.select.budget, all, asks),
    }
  }

  /// Whether each value of `on` is one of `to`, one of a type that nobody knows yet among them.
  fn implies(&mut self, on: TyId, to: TyId) -> Result<bool, Stop> {
    if on == to {
      return Ok(true);
    }
    if let Some(&implied) = self.implied.get(&(on, to)) {
      return Ok(implied);
    }
    let implied = match self.select.builder.ty_shape(on) {
      Some(Shape::Named(def))
        if matches!(
          self.select.builder.def_kind(def),
          Some(DefKind::Object | DefKind::Interface)
        ) =>
      {
        self.select.is_of(on, def, to)?
      }
      _ => false,
    };
    self.implied.insert((on, to), implied);
    Ok(implied)
  }

  /// Whether a value of which `known` is known, and that meets `meets`, enters what stands on `to`:
  /// a condition that it meets is noted in `reached`, and for what is asked of a whole document also
  /// where nobody knows whether it does.
  fn enters(
    &mut self,
    known: &[TyId],
    to: TyId,
    meets: Meets<'_>,
    reached: &mut Reached,
  ) -> Result<Enters, Stop> {
    if matches!(meets, Meets::All) {
      return Ok(Enters::Known);
    }
    for &on in known {
      self.select.budget.pay()?;
      if self.implies(on, to)? {
        return Ok(Enters::Known);
      }
    }
    let enters = match meets {
      Meets::All => true,
      Meets::None => false,
      Meets::Object(object) => self.implies(object, to)?,
      Meets::These(these) => these.binary_search(&to).is_ok(),
    };
    if !enters {
      if let (true, Meets::Object(object)) = (self.blind, meets) {
        reached.lost |= self.select.meet(object, to)? == Meeting::Refused;
      }
      return Ok(Enters::No);
    }
    reached.met.insert(to);
    Ok(Enters::Met)
  }

  /// All that a value comes to in `parts`, of which `known` is known, and that meets `meets`.
  fn reach(&mut self, known: &[TyId], parts: &[Part], meets: Meets<'_>) -> Result<Reached, Stop> {
    let mut reached = Reached::default();
    // Where each fragment is among those come to, and with which conditions it was entered: none is
    // entered twice alike.
    let mut come: BTreeMap<u32, u32> = BTreeMap::new();
    let mut entered: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut types = known.to_vec();
    let mut open: Vec<Frame> = Vec::new();
    for part in parts {
      types.truncate(known.len());
      open.push(Frame {
        next: part.first,
        end: part.end,
        scope: part.scope,
        all: part.all,
        known: types.len(),
        through: None,
      });
      // None are read of braces in which there were too many.
      reached.lost |= part.first >= part.end;
      types.push(part.scope);
      while let Some(frame) = open.last_mut() {
        if frame.next >= frame.end {
          types.truncate(frame.known);
          open.pop();
          continue;
        }
        let (id, scope, through) = (frame.next, frame.scope, frame.through);
        let all = frame.all;
        let Some(selection) = self.select.builder.selected_at(id) else {
          open.pop();
          continue;
        };
        frame.next = selection.after;
        self.select.budget.pay()?;
        if self.blind && self.conditions.contains_key(&id) {
          reached.passed.push(id);
        }
        let Some(all) = self.when(id, all)? else {
          continue;
        };
        let below = |scope: TyId, through: Option<u32>, known: usize| Frame {
          next: SelectionId::new(id.get().saturating_add(1)),
          end: selection.after,
          scope,
          all,
          known,
          through,
        };
        match selection.kind {
          SelectionKind::Field(field) => {
            if field.field().is_some() || self.is_known(field.ty()) {
              reached.fields.push(Field { id, scope, all });
            } else {
              reached.lost = true;
            }
          }
          // It may not stand there.
          _ if self.is_marked(id) => reached.lost = true,
          SelectionKind::Inline(None) => {
            open.push(below(scope, through, types.len()));
          }
          SelectionKind::Inline(Some(condition)) => {
            let Some(to) = self.condition_ty(condition)? else {
              reached.lost = true;
              continue;
            };
            let enters = self.enters(&types, to, meets, &mut reached)?;
            if enters == Enters::No {
              continue;
            }
            open.push(below(to, through, types.len()));
            // What is known already says as much.
            if enters == Enters::Met {
              types.push(to);
            }
          }
          SelectionKind::Spread(fragment) => {
            let index = fragment.and_then(|def: DefId| self.select.builder.executable_index(def));
            let Some((index, fragment, to)) = index.and_then(|index: usize| {
              Some((
                dense(index),
                self.select.builder.executable(index)?,
                self.on.get(index).copied().flatten()?,
              ))
            }) else {
              reached.lost = true;
              continue;
            };
            let enters = self.enters(&types, to, meets, &mut reached)?;
            if enters == Enters::No {
              continue;
            }
            reached.lost |= fragment.selections.is_empty();
            let at = *come.entry(index).or_insert_with(|| {
              reached.spreads.push(Come {
                fragment: index,
                through,
                ways: Vec::new(),
              });
              dense(reached.spreads.len()).saturating_sub(1)
            });
            if let Some(spread) = reached.spreads.get_mut(at as usize) {
              self.ways.join(&self.select.budget, &mut spread.ways, all)?;
            }
            if !entered.insert((index, all)) {
              continue;
            }
            open.push(Frame {
              next: SelectionId::new(fragment.selections.start()),
              end: SelectionId::new(fragment.selections.end()),
              scope: to,
              all,
              known: types.len(),
              through: Some(at),
            });
            if enters == Enters::Met {
              types.push(to);
            }
          }
        }
      }
    }
    Ok(reached)
  }

  /// Whether an error stands in what the selection `id` selects, or in what that is given.
  fn is_marked(&self, id: SelectionId) -> bool {
    let head = self.select.builder.selection_head(id);
    head.is_some_and(|head: Location| self.errors.any_in(head))
  }

  /// Whether anything is known of `ty`: one that holds a type that nobody knows is that one.
  fn is_known(&self, ty: TyId) -> bool {
    !matches!(
      self.select.builder.ty_shape(ty),
      None | Some(Shape::Unresolved)
    )
  }

  /// The type that `condition`, an inline fragment's, names, as something is chosen from it: `None`
  /// when nothing can be, or nobody knows.
  fn condition_ty(&mut self, condition: TypeExprId) -> Result<Option<TyId>, Stop> {
    match self.select.named_by(condition)? {
      Some(ty) => self.chosen_from(ty).map(Some),
      None => Ok(None),
    }
  }

  /// `ty`, a type that something is chosen from: written nullable, in its one spelling.
  fn chosen_from(&mut self, ty: TyId) -> Result<TyId, Stop> {
    let ty = self.select.nullable(ty)?;
    self.select.one(ty)
  }

  /// The braces of `executable`, on the type that they choose from: `None` when it is not known.
  fn whole(&mut self, executable: &Executable) -> Result<Option<Part>, Stop> {
    let on = if executable.operation.is_some() {
      self.select.builder.def_root(executable.def)
    } else {
      self.select.fragment_on(executable.def)?
    };
    let Some(on) = on else {
      return Ok(None);
    };
    Ok(Some(Part {
      first: SelectionId::new(executable.selections.start()),
      end: SelectionId::new(executable.selections.end()),
      scope: self.chosen_from(on)?,
      all: ALWAYS,
    }))
  }

  /// The braces of the field `field`, of its own type: `None` when it has none.
  fn part_below(&mut self, field: Field) -> Result<Option<Part>, Stop> {
    let Some(Selected {
      kind: SelectionKind::Field(selected),
      braces: Some(_),
      after,
      ..
    }) = self.select.builder.selected_at(field.id)
    else {
      return Ok(None);
    };
    Ok(Some(Part {
      first: SelectionId::new(field.id.get().saturating_add(1)),
      end: after,
      scope: self.held(selected.ty())?,
      all: field.all,
    }))
  }

  /// What `ty` holds under its lists, its sets, its maps and `NonZero`, as something is chosen from
  /// it.
  fn held(&mut self, ty: TyId) -> Result<TyId, Stop> {
    let held = self.select.held(ty)?.ty;
    self.chosen_from(held)
  }

  /// `fields` by their keys, each key where it is first written.
  fn by_key(&self, fields: &[Field]) -> Vec<Vec<Field>> {
    let mut places: BTreeMap<Sym, usize> = BTreeMap::new();
    let mut groups: Vec<Vec<Field>> = Vec::new();
    for &field in fields {
      let Some(Selected {
        kind: SelectionKind::Field(selected),
        ..
      }) = self.select.builder.selected_at(field.id)
      else {
        continue;
      };
      let place = *places.entry(selected.key()).or_insert_with(|| {
        groups.push(Vec::new());
        groups.len().saturating_sub(1)
      });
      if let Some(group) = groups.get_mut(place) {
        group.push(field);
      }
    }
    groups
  }

  /// Whether `executable`, at `index` among the operations and fragments, is right as a whole, as
  /// far as it is known: what is not is reported.
  fn judge(
    &mut self,
    executable: &Executable,
    index: u32,
    spreads: &super::Spreads,
  ) -> Result<bool, Stop> {
    self.select.within = executable.def;
    let declared = self.variables(executable, index, spreads)?;
    let Some(whole) = self.whole(executable)? else {
      return Ok(false);
    };
    self.blind = true;
    let merged = self.merges(executable.def, whole);
    self.blind = false;
    let merged = merged?;
    let alone = match executable.operation {
      Some(RootOperation::Subscription) => self.alone(executable, whole)?,
      _ => true,
    };
    Ok(declared && merged && alone)
  }

  /// Whether the braces `whole` of the subscription `executable` hold one field, which is not
  /// `__typename`, and nothing under a condition: what is over is reported, and each condition; and
  /// that there is none, where nothing was refused that could bring one. What stands on a type that
  /// the root is not of is never come to.
  fn alone(&mut self, executable: &Executable, whole: Part) -> Result<bool, Stop> {
    let root = whole.scope;
    self.blind = true;
    let reached = self.reach(&[root], &[whole], Meets::Object(root));
    self.blind = false;
    let reached = reached?;
    for id in &reached.passed {
      if let Some(condition) = self.conditions.get(id) {
        self.select.under_condition(executable.def, condition.first);
      }
    }
    let groups = self.by_key(&reached.fields);
    let named = |select: &Select<'_, '_, '_, '_>, field: &Field| {
      matches!(
        select.builder.selected_at(field.id).map(|one: Selected| one.kind),
        Some(SelectionKind::Field(selected))
          if select.builder.spelling(selected.name()) == b"__typename"
      )
    };
    let over = groups.iter().enumerate().find_map(|(at, group)| {
      let field = group.first()?;
      (at > 0 || named(self.select, field)).then_some(*field)
    });
    let fine = groups.len() == 1 && over.is_none();
    if over.is_some() || (groups.is_empty() && !reached.lost) {
      let over = over.map(|field: Field| field.id);
      self.select.not_one(executable.def, over, groups.len());
    }
    Ok(fine && reached.passed.is_empty())
  }

  /// Plans `executable`: every place, from its braces down.
  fn define(&mut self, executable: &Executable) -> Result<(), Stop> {
    let Some(whole) = self.whole(executable)? else {
      return Ok(());
    };
    let mut variables: BTreeMap<Sym, MemberId> = BTreeMap::new();
    for member in self.select.builder.def_members(executable.def) {
      if let Some(name) = self.select.builder.member_name(member) {
        variables.entry(name).or_insert(member);
      }
    }
    let mut pending = vec![Pending {
      under: None,
      ty: whole.scope,
      parts: vec![whole],
      ways: vec![ALWAYS],
    }];
    while let Some(next) = pending.pop() {
      let mut below = self.place(executable.def, next, &variables)?;
      below.reverse();
      pending.append(&mut below);
    }
    Ok(())
  }

  /// The narrowest of `types`: the one that is of all the others, or else one that none of them is
  /// narrower than.
  fn narrowest(&mut self, types: &[TyId]) -> Result<Option<usize>, Stop> {
    let mut best: Option<usize> = None;
    for (at, &ty) in types.iter().enumerate() {
      best = match best.and_then(|best: usize| types.get(best).copied().zip(Some(best))) {
        None => Some(at),
        Some((wide, best)) => {
          let narrower = wide != ty && self.implies(ty, wide)?;
          Some(if narrower { at } else { best })
        }
      };
    }
    Ok(best)
  }

  /// Plans the place `next` of the definition `def`, whose variables are `variables`: its row, its
  /// cases and their sites. Answers what lies below them, in order.
  fn place(
    &mut self,
    def: DefId,
    next: Pending,
    variables: &BTreeMap<Sym, MemberId>,
  ) -> Result<Vec<Pending>, Stop> {
    let Pending {
      under,
      ty,
      parts,
      ways,
    } = next;
    let common = self.ways.common(&self.select.budget, &ways)?;
    let above = Above { ways, common };
    let mut known = vec![ty];
    let mut seen: BTreeSet<TyId> = BTreeSet::from([ty]);
    for part in &parts {
      if seen.insert(part.scope) {
        known.push(part.scope);
      }
    }
    let ty = self
      .narrowest(&known)?
      .and_then(|at: usize| known.get(at).copied())
      .unwrap_or(ty);
    let place = self.plan.push_place(def, ty, under);
    let lone = self.all_of_one(&parts)?;
    self.lone.push(lone);
    let mut below = Vec::new();
    if let Some(of) = self.select.object(ty) {
      let reached = self.reach(&known, &parts, Meets::Object(ty))?;
      self.case(
        place,
        Some((ty, of)),
        &[],
        &[ty],
        reached,
        &above,
        variables,
        &mut below,
      )?;
      return Ok(below);
    }
    let rest = self.reach(&known, &parts, Meets::None)?;
    let conditions = self.conditions_in(&parts)?;
    // The object types that meet the same of the conditions, whether they come to them or not.
    let mut alike: BTreeMap<Vec<u32>, Vec<TyId>> = BTreeMap::new();
    for object in self.objects_of(&known)? {
      let mut meets: Vec<u32> = Vec::new();
      for (at, &(to, _)) in (0..).zip(&conditions) {
        self.select.budget.pay()?;
        if self.implies(object, to)? {
          meets.push(at);
        }
      }
      alike.entry(meets).or_default().push(object);
    }
    let placed: BTreeMap<TyId, u32> = conditions.iter().map(|&(to, _)| to).zip(0..).collect();
    // Those that come to the same of them are one case. In the order in which the conditions are
    // written.
    let mut types_of_rest: Vec<TyId> = Vec::new();
    let mut classes: BTreeMap<Vec<u32>, Class> = BTreeMap::new();
    for (meets, mut types) in alike {
      let mut these: Vec<TyId> = meets
        .iter()
        .filter_map(|&at: &u32| conditions.get(at as usize).map(|&(to, _)| to))
        .collect();
      these.sort_unstable();
      let reached = self.reach(&known, &parts, Meets::These(&these))?;
      let mut met: Vec<u32> = reached
        .met
        .iter()
        .filter_map(|to: &TyId| placed.get(to).copied())
        .collect();
      met.sort_unstable();
      if met.is_empty() {
        types_of_rest.append(&mut types);
        continue;
      }
      classes
        .entry(met)
        .or_insert_with(|| Class {
          types: Vec::new(),
          reached,
        })
        .types
        .append(&mut types);
    }
    types_of_rest.sort_unstable();
    self.case(
      place,
      None,
      &[],
      &types_of_rest,
      rest,
      &above,
      variables,
      &mut below,
    )?;
    for (met, class) in classes {
      let Class { mut types, reached } = class;
      types.sort_unstable();
      let mut written: Vec<TypeExprId> = Vec::with_capacity(met.len());
      let mut object = None;
      for at in met {
        if let Some(&(to, at)) = conditions.get(at as usize) {
          written.push(at);
          object = object.or(self.select.object(to).map(|of: DefId| (to, of)));
        }
      }
      self.case(
        place, object, &written, &types, reached, &above, variables, &mut below,
      )?;
    }
    Ok(below)
  }

  /// The type conditions in `parts`, those of fragments among them, each once, where it is written
  /// first: in the order in which they are come to.
  fn conditions_in(&mut self, parts: &[Part]) -> Result<Vec<(TyId, TypeExprId)>, Stop> {
    let mut found: Vec<(TyId, TypeExprId)> = Vec::new();
    let mut seen: BTreeSet<TyId> = BTreeSet::new();
    let mut entered: BTreeSet<DefId> = BTreeSet::new();
    let mut open: Vec<(SelectionId, SelectionId)> = Vec::new();
    for part in parts {
      open.push((part.first, part.end));
      while let Some((next, end)) = open.last_mut() {
        if *next >= *end {
          open.pop();
          continue;
        }
        let id = *next;
        let Some(selection) = self.select.builder.selected_at(id) else {
          open.pop();
          continue;
        };
        *next = selection.after;
        self.select.budget.pay()?;
        let (condition, within) = match selection.kind {
          SelectionKind::Field(_) => continue,
          SelectionKind::Inline(condition) => (
            condition,
            (
              SelectionId::new(id.get().saturating_add(1)),
              selection.after,
            ),
          ),
          SelectionKind::Spread(fragment) => {
            let Some(fragment) = fragment.filter(|&fragment: &DefId| entered.insert(fragment))
            else {
              continue;
            };
            let Some(executable) = self
              .select
              .builder
              .executable_index(fragment)
              .and_then(|index: usize| self.select.builder.executable(index))
            else {
              continue;
            };
            let within: IdRange<SelectionId> = executable.selections;
            (
              executable.condition,
              (
                SelectionId::new(within.start()),
                SelectionId::new(within.end()),
              ),
            )
          }
        };
        if let Some(condition) = condition
          && let Some(to) = self.condition_ty(condition)?
          && seen.insert(to)
        {
          found.push((to, condition));
        }
        open.push(within);
      }
    }
    Ok(found)
  }

  /// The object types that are of each of `known`, none of which is an object.
  fn objects_of(&mut self, known: &[TyId]) -> Result<Vec<TyId>, Stop> {
    let mut objects: Option<Vec<TyId>> = None;
    for &ty in known {
      self.select.learn(ty)?;
      let Select {
        objects: found,
        budget,
        ..
      } = &*self.select;
      let of = found.of(ty);
      objects = Some(match objects {
        None => {
          budget.pay_for(of.len())?;
          of.to_vec()
        }
        Some(mut objects) => {
          budget.pay_for(objects.len())?;
          objects.retain(|object: &TyId| of.binary_search(object).is_ok());
          objects
        }
      });
    }
    Ok(objects.unwrap_or_default())
  }

  /// The one fragment that is all that `parts` choose, under no condition that is not on the way to
  /// them already.
  fn all_of_one(&mut self, parts: &[Part]) -> Result<Option<u32>, Stop> {
    let mut found: Option<u32> = None;
    for part in parts {
      let Some(Selected {
        kind: SelectionKind::Spread(Some(fragment)),
        after,
        ..
      }) = self.select.builder.selected_at(part.first)
      else {
        return Ok(None);
      };
      if after != part.end || self.when(part.first, part.all)? != Some(part.all) {
        return Ok(None);
      }
      let index = self.select.builder.executable_index(fragment).map(dense);
      if index.is_none() || found.is_some_and(|one: u32| Some(one) != index) {
        return Ok(None);
      }
      found = index;
    }
    Ok(found)
  }

  /// Writes a case of `place`, whose values are there as `above` says: the one of the object types
  /// `types`, which meet the conditions `written` on their way, read by the fields of `object` where
  /// it is one object's, and what it comes to, `reached`. What lies below its sites goes to `below`.
  #[allow(
    clippy::too_many_arguments,
    reason = "each is a part of the one row that is written"
  )]
  fn case(
    &mut self,
    place: PlaceId,
    object: Option<(TyId, DefId)>,
    written: &[TypeExprId],
    types: &[TyId],
    reached: Reached,
    above: &Above,
    variables: &BTreeMap<Sym, MemberId>,
    below: &mut Vec<Pending>,
  ) -> Result<(), Stop> {
    let case = self
      .plan
      .push_case(place, object.map(|(ty, _)| ty), written, types);
    for group in self.by_key(&reached.fields) {
      let Some(site) = self.merged(&group, object, types)? else {
        continue;
      };
      let when = self.asked(&site.ways, above, variables)?;
      let when: Vec<&[VariableIs]> = when.iter().map(Vec::as_slice).collect();
      let id = self
        .plan
        .push_site(case, site.key, site.field, site.ty, &when);
      self.plan.set_written(id, &site.written);
      self.plan.set_narrowed(id, &site.narrowed);
      if !site.below.is_empty() {
        below.push(Pending {
          under: Some(id),
          ty: self.held(site.ty)?,
          parts: site.below,
          ways: site.ways,
        });
      }
    }
    let mut ids = Vec::with_capacity(reached.spreads.len());
    for spread in reached.spreads {
      let Some(executable) = self.select.builder.executable(spread.fragment as usize) else {
        continue;
      };
      let when = self.asked(&spread.ways, above, variables)?;
      let when: Vec<&[VariableIs]> = when.iter().map(Vec::as_slice).collect();
      let through = spread
        .through
        .and_then(|at: u32| ids.get(at as usize).copied());
      ids.push(self.plan.push_spread(case, executable.def, through, &when));
    }
    Ok(())
  }

  /// `ways`, of what stands at a place whose values are there as `above` says, as the plan keeps
  /// them, over the definition's variables `variables`: none for what is there whenever the value
  /// is, and else each without what every way to the value asks.
  fn asked(
    &self,
    ways: &[u32],
    above: &Above,
    variables: &BTreeMap<Sym, MemberId>,
  ) -> Result<Vec<Vec<VariableIs>>, Stop> {
    let budget = &self.select.budget;
    if self.ways.cover(budget, ways, &above.ways)? {
      return Ok(Vec::new());
    }
    let mut asked = Vec::with_capacity(ways.len());
    for &way in ways {
      let asks = self.ways.of(way);
      budget.pay_for(asks.len())?;
      asked.push(
        asks
          .iter()
          .filter(|asks: &&Asks| above.common.binary_search(asks).is_err())
          .map(|asks: &Asks| {
            VariableIs::new(asks.name, variables.get(&asks.name).copied(), asks.value)
          })
          .collect(),
      );
    }
    Ok(asked)
  }

  /// The one field that `group`, the fields of one key, are, read by the fields of `object`, or
  /// else by those of the types that they are written on, of which each of `types` may have its
  /// own: `None`, and the definition is not known, where nobody knows one of those.
  fn merged(
    &mut self,
    group: &[Field],
    object: Option<(TyId, DefId)>,
    types: &[TyId],
  ) -> Result<Option<Merged>, Stop> {
    let mut ways: Vec<u32> = Vec::new();
    let mut written: Vec<(MemberId, TyId)> = Vec::new();
    let mut first = None;
    for field in group {
      self.ways.join(&self.select.budget, &mut ways, field.all)?;
      let Some(Selected {
        kind: SelectionKind::Field(selected),
        location,
        ..
      }) = self.select.builder.selected_at(field.id)
      else {
        continue;
      };
      first = first.or(Some((selected, location)));
      if let Some(member) = selected.field() {
        written.push((member, selected.ty()));
      }
    }
    let Some((first, at)) = first else {
      return Ok(None);
    };
    let mut below = Vec::new();
    for &field in group {
      below.extend(self.part_below(field)?);
    }
    let read = match object {
      _ if written.is_empty() => None,
      Some((object, def)) => {
        let Some((member, own)) = self.own(object, def, first.name(), at)? else {
          return Ok(None);
        };
        if !written.iter().any(|&(_, ty)| ty == own)
          && !self.is_chosen_alike(own, !below.is_empty(), at)?
        {
          return Ok(None);
        }
        // What it is given was made for the first of them.
        let first = written.first().zip(group.first());
        if let Some((&(by, _), first)) = first
          && by != member
          && !self.takes_alike(member, object, def, first.id, at)?
        {
          return Ok(None);
        }
        Some((member, self.select.one(own)?))
      }
      None => {
        let mut held: Vec<TyId> = Vec::with_capacity(written.len());
        for &(_, ty) in &written {
          held.push(self.held(ty)?);
        }
        let narrowest = self.narrowest(&held)?;
        match narrowest.and_then(|at: usize| written.get(at).copied()) {
          Some((member, ty)) => Some((member, self.select.one(ty)?)),
          None => None,
        }
      }
    };
    let mut narrowed: Vec<Narrowed> = Vec::new();
    if object.is_none()
      && let Some((_, ty)) = read
    {
      for &of in types {
        self.select.budget.pay()?;
        let Some(def) = self.select.object(of) else {
          continue;
        };
        let Some((member, own)) = self.own(of, def, first.name(), at)? else {
          return Ok(None);
        };
        let own = self.select.one(own)?;
        if own != ty {
          if !self.is_chosen_alike(own, !below.is_empty(), at)? {
            return Ok(None);
          }
          narrowed.push(Narrowed::new(of, member, own));
        }
      }
    }
    Ok(Some(Merged {
      key: first.key(),
      field: read.map(|(member, _)| member),
      ty: read.map_or(first.ty(), |(_, ty)| ty),
      ways,
      written: group.iter().map(|field: &Field| field.id).collect(),
      narrowed,
      below: once(below),
    }))
  }

  /// The field named `name` of `object`, an object type of `def`, and its type: `None`, and the
  /// definition is not known, where it has none, which was refused where the object is, since an
  /// interface that it writes has that field. Nor is the definition known where nobody knows the
  /// type. `at` is where the field is chosen.
  fn own(
    &mut self,
    object: TyId,
    def: DefId,
    name: Sym,
    at: Location,
  ) -> Result<Option<(MemberId, TyId)>, Stop> {
    let member = self.select.member(def, name)?;
    let ty = match member {
      Some(member) => self.select.member_type(member, object, def, at)?,
      None => None,
    };
    let own = member.zip(ty);
    if own.is_none() {
      self.select.pass_over(at);
    }
    Ok(own)
  }

  /// Whether a value of `ty`, an object's own type of a field that is chosen at `at` from a type
  /// which has it otherwise, has something to choose from as it has to: where there are `braces`, and
  /// nowhere else. The definition is not known where it is not so, and the field was refused where
  /// the object is.
  fn is_chosen_alike(&mut self, ty: TyId, braces: bool, at: Location) -> Result<bool, Stop> {
    let (_, chosen) = self.select.chosen_of(ty)?;
    let alike = match chosen {
      Chosen::Something => braces,
      Chosen::Nothing => !braces,
      Chosen::Neither | Chosen::Refused => false,
    };
    if !alike {
      self.select.pass_over(at);
    }
    Ok(alike)
  }

  /// Whether `member`, the own field of `object`, an object type of `def`, takes what the selection
  /// `id`, which stands at `at`, gives an interface's field of the name: each argument, of the same
  /// type. The definition is not known where it does not, and the field was refused where the object
  /// is.
  fn takes_alike(
    &mut self,
    member: MemberId,
    object: TyId,
    def: DefId,
    id: SelectionId,
    at: Location,
  ) -> Result<bool, Stop> {
    let given = self.select.builder.so_far().selection(id).arguments();
    self.select.budget.pay_for(given.len())?;
    let given: Vec<(Sym, Option<TyId>)> = given.map(|one| (one.sym(), one.ty())).collect();
    if given.is_empty() {
      return Ok(true);
    }
    let taken = self.select.taken(member)?;
    for (name, ty) in given {
      let own = match taken.get(&name) {
        Some(&argument) => self.select.member_type(argument, object, def, at)?,
        None => None,
      };
      let alike = match own.zip(ty) {
        Some((own, ty)) => self.select.one(own)? == self.select.one(ty)?,
        None => false,
      };
      if !alike {
        self.select.pass_over(at);
        return Ok(false);
      }
    }
    Ok(true)
  }

  /// Says of each place that chooses one fragment and no more whether it reads as that fragment
  /// does by itself: the same cases, and in each the same keys, types and what may be absent, at
  /// every depth. `order` has each fragment before what spreads it.
  fn items(&mut self, order: &[u32]) -> Result<(), (DefId, Stop)> {
    for &index in order {
      let Some(executable) = self.select.builder.executable(index as usize) else {
        continue;
      };
      let def = executable.def;
      let Some(places) = self.plan.places_of(def) else {
        continue;
      };
      // What lies below a place comes behind it, and is asked first.
      for place in (places.start()..places.end()).rev().map(PlaceId::new) {
        let Some(fragment) = self.lone.get(place.get() as usize).copied().flatten() else {
          continue;
        };
        let fragment = self
          .select
          .builder
          .executable(fragment as usize)
          .map(|one: Executable| one.def);
        let own = fragment.and_then(|fragment: DefId| self.plan.root(fragment));
        let spread = fragment.and_then(|fragment: DefId| self.plan.spread_of(place, fragment));
        let (Some(own), Some(spread)) = (own, spread) else {
          continue;
        };
        if own != place && self.alike(place, own).map_err(|stop: Stop| (def, stop))? {
          self.plan.set_item(place, spread);
        }
      }
    }
    Ok(())
  }

  /// Whether what stands at `place` reads as what stands at `other` does.
  fn alike(&mut self, place: PlaceId, other: PlaceId) -> Result<bool, Stop> {
    let mut pending = vec![(place, other)];
    while let Some((place, other)) = pending.pop() {
      self.select.budget.pay()?;
      // Two that both read as one fragment read alike.
      let item = self.plan.item_of(place);
      if place == other || (item.is_some() && item == self.plan.item_of(other)) {
        continue;
      }
      let (Some((ty, cases)), Some((other_ty, other_cases))) =
        (self.plan.place(place), self.plan.place(other))
      else {
        return Ok(false);
      };
      // A name that comes with the value, or that the program knows already.
      let named = self.select.object(ty).is_none() == self.select.object(other_ty).is_none();
      if cases.len() != other_cases.len() {
        return Ok(false);
      }
      for (case, other) in cases.into_iter().zip(other_cases) {
        let (Some((conditions, _, sites)), Some((others, _, other_sites))) =
          (self.plan.case(case), self.plan.case(other))
        else {
          return Ok(false);
        };
        if sites.len() != other_sites.len() || conditions.len() != others.len() {
          return Ok(false);
        }
        self
          .select
          .budget
          .pay_for(conditions.len().saturating_add(sites.len() as usize))?;
        let builder = &*self.select.builder;
        let written = |at: &TypeExprId| builder.occurrence(*at).and_then(|written| written.ty);
        if !conditions
          .iter()
          .map(written)
          .eq(others.iter().map(written))
        {
          return Ok(false);
        }
        for (site, other) in sites.into_iter().zip(other_sites) {
          let (Some((site, _)), Some((other, _))) = (self.plan.site(site), self.plan.site(other))
          else {
            return Ok(false);
          };
          let builder = &*self.select.builder;
          let name =
            |field: Option<MemberId>| field.and_then(|field: MemberId| builder.member_name(field));
          let same = site.key == other.key
            && name(site.field) == name(other.field)
            && site.ty == other.ty
            && site.always == other.always
            && (site.field.is_some() || named);
          match (same, site.below, other.below) {
            (true, Below::Nothing, Below::Nothing) => {}
            (true, Below::Place(place), Below::Place(other)) => pending.push((place, other)),
            _ => return Ok(false),
          }
        }
      }
    }
    Ok(true)
  }

  /// Says which types read each fragment that is planned as its own type does.
  fn readers(&mut self) -> Result<(), (DefId, Stop)> {
    // Every interface as a closed type, with those that it writes among what it implements.
    let mut interfaces: Option<Vec<TyId>> = None;
    for index in 0..self.on.len() {
      let Some(executable) = self.select.builder.executable(index) else {
        continue;
      };
      let def = executable.def;
      let Some(place) = self
        .plan
        .root(def)
        .filter(|_| executable.operation.is_none())
      else {
        continue;
      };
      let interfaces = match &mut interfaces {
        Some(interfaces) => interfaces,
        slot => slot.insert(self.select.interfaces().map_err(|stop: Stop| (def, stop))?),
      };
      let types = self
        .readers_of(place, interfaces)
        .map_err(|stop: Stop| (def, stop))?;
      self.plan.set_readers(def, &types);
    }
    Ok(())
  }

  /// The types that read what stands at `place`, a fragment's own, as the type there does: that
  /// type first; and, where it is an interface or a union of which each value gets one answer, each
  /// object whose own fields are of the types that are read there, unless the object's name is
  /// asked, which it says itself; and those of `interfaces` whose values are always of that type.
  fn readers_of(&mut self, place: PlaceId, interfaces: &[TyId]) -> Result<Vec<TyId>, Stop> {
    let Some((ty, cases)) = self.plan.place(place) else {
      return Ok(Vec::new());
    };
    let mut readers = vec![ty];
    let Some((_, types, sites)) = self.plan.case(CaseId::new(cases.start())) else {
      return Ok(readers);
    };
    if cases.len() != 1 || self.select.object(ty).is_some() {
      return Ok(readers);
    }
    let budget = &self.select.budget;
    budget.pay_for(types.len())?;
    let mut objects: BTreeSet<TyId> = types.iter().copied().collect();
    for site in budget.each(sites) {
      let Some((site, narrowed)) = self.plan.site(site?) else {
        continue;
      };
      if site.field.is_none() {
        objects.clear();
      }
      for narrowed in budget.each(narrowed) {
        objects.remove(&narrowed?.of());
      }
    }
    readers.extend(objects);
    for &interface in interfaces {
      self.select.budget.pay()?;
      if interface != ty && self.implies(interface, ty)? {
        readers.push(interface);
      }
    }
    Ok(readers)
  }
}

/// What is asked for a selection that has a `@skip` or an `@include` to be there.
struct Conditional {
  /// The first of them: a selection can have any number of other applications before it.
  first: ApplicationId,
  /// What they all ask of the variables: `None` where it is never there.
  asks: Option<Vec<Asks>>,
}

/// What a `@skip` or an `@include` says of its selection.
enum Condition {
  /// It is there.
  Always,
  /// It is not.
  Never,
  /// It is there if the variable is as asked.
  If(Asks),
}

/// The fields of one key as one.
struct Merged {
  key: Sym,
  /// The field and the type of its value: none for `__typename`.
  field: Option<MemberId>,
  ty: TyId,
  /// The ways to it.
  ways: Vec<u32>,
  /// Each written one.
  written: Vec<SelectionId>,
  narrowed: Vec<Narrowed>,
  below: Vec<Part>,
}

#[cfg(test)]
mod tests;
