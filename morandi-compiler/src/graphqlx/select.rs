//! What documents select, held against the types it is selected from.
//!
//! The phase walks the braces of each operation and of each fragment once, whatever spreads the
//! fragment, after every type occurrence has its type. It knows the type that each pair of braces
//! chooses from: the schema's root of an operation, the type that a fragment or an inline fragment
//! is on, and below a field what the field's own type holds, whose lists, sets, maps and `NonZero`
//! stay as they are. **A map's braces are its value's:** its key comes whole, and nobody names it.
//!
//! - **A field** is found by its name on that type, an object or an interface; `__typename` stands
//!   on each. A name that is no field there is `field-selections`, with the nearest one that is, or
//!   with the objects that have it where the type is an interface or a union. A field's type is
//!   read under the type arguments of the type it is selected from, so that `items` of a
//!   `Page<Product>` holds products. `__schema` and `__type` are `no-schema-introspection`: a
//!   GraphQL server is asked them by its own tools, and to a program they say nothing.
//! - **Braces** stand at a field whose value something can be chosen from, and at no other: either
//!   mistake is `leaf-field-selections`.
//! - **Arguments** are found by their names: one that the field does not take is `argument-names`,
//!   and one that the field needs and does not get `required-arguments`, at the field. A name that
//!   is given again is `argument-uniqueness` alone, whether the field takes it or not, and also
//!   where the field is none itself.
//! - **An operation** needs the schema's root of its kind, `operation-type-existence`; that a schema
//!   has no query root is said once, of the schema, by a rule. A type that is the root by its name
//!   alone, and has type parameters, is `generic-arity`, at its own name: nothing writes their
//!   arguments.
//! - **A fragment** is on an object, an interface or a union, `fragments-on-composite-types`: on no
//!   union of what is given, input objects, and on none that its type arguments make one of what is
//!   given and what is answered, since no field can have either. A list, a set or a map of objects
//!   can be a union's member, and no fragment asks for one yet: that is said as it is.
//! - **A spread and an inline fragment** stand where some object is both of the type there and of
//!   the type that they are on, or they are `fragment-spread-is-possible`: [`possible`] says which
//!   objects a type's values are of, and when nobody knows. Where the `!` of a type argument alone
//!   keeps the two apart, that is what is said: [`spelling`].
//! - **No fragment spreads itself,** at whatever depth and by way of whichever others, over every
//!   package: the fragments that all come back to one another are
//!   `fragment-spreads-must-not-form-cycles` once, at the first one's spread on the shortest way
//!   round.
//! - **Each variable that an operation declares is used,** by the operation or by a fragment that
//!   it reaches, or it is `all-variables-used`, at the variable.
//!
//! An extension that the orphan rule refuses gives a type nothing here: no field, and no interface.
//!
//! What was refused is not judged: below a field that is not there, and in the braces of what is on
//! no type, or on one that no value there is of, nothing is looked at, so that one mistake is one
//! report. Neither is what is of a type that somebody else refuses, nor an operation that he does,
//! such as one that a dependency writes:
//!
//! - **At a field and at an operation's root** a type that did not resolve, or from which nothing
//!   can be chosen though no scalar and no enum is meant, is always the schema's mistake. It is said
//!   there, and nothing here.
//! - **At a condition** the document writes the type itself. Nothing is said where an error stands in
//!   what is written there, or in a definition that it names, by way of however many aliases;
//!   otherwise the condition is refused, once the rules have spoken: [`HeldBack`] has it until then.
//! - **Where two types may share an object** by what somebody has refused, an entry or a member that
//!   names nothing, nothing is said, and neither is it of a spread that names no fragment.
//! - **Nothing is lost:** where the whole analysis would end without any error, the first thing that
//!   was passed over is refused.
//!
//! # What it costs
//!
//! `Limits::max_selection_steps` pays a step for each thing that is looked at, before it is, and
//! whatever is found in it: a selection; an argument that is given, and one that is taken; a
//! definition and an extension of a type, and each field and each interface in them; a list, a set,
//! a map and a `NonZero` around a type, and that type; a member of a union; a type that is written
//! anywhere, an instantiation that one leads to and any other definition, where two types could
//! share an object, or that a help could name; the names on the path by which a module can write
//! it, and the globs that may bring it there; and what `Types`' rebuild counts of a type that is
//! read under another's arguments; and where a type is judged or built, each of its arguments,
//! those among them that no text writes, since a default fills them. [`Budget`] hands each of them
//! out. A type's fields by their names, what a type holds, which objects are of which interface or
//! union, and what a module calls a type are looked at once, and kept. Past the bound the
//! definition is `resource-limit`, at its name, and nothing more is held against types in it, nor
//! in any after it; and no circle is looked for. The circles take one pass over the selections,
//! whose number `Limits::max_selections` bounds; and each operation pays for every fragment that it
//! reaches, with the spreads and the variables in it. What [`HeldBack`] asks at the end no step pays
//! for: it goes once through what each condition that it has writes, and once through each alias
//! that one of them names.

use core::cell::Cell;
use std::{
  collections::{BTreeMap, BTreeSet},
  string::String,
  vec,
  vec::Vec,
};

use tokora::diagnostic::Location;

use crate::kernel::scc;

use super::{
  builtin::{ALLOC, CORE, TYPE},
  declare::Declarations,
  diagnostic::{Diagnostic, Reporter},
  id::{DefId, IdRange, MemberId, ModuleId, PoolRange, SelectionId, Sym, TyId, TypeExprId, dense},
  instantiate::binding,
  model::{
    Collection, Contribution, DefKind, Executable, Keys, ModelBuilder, Primitive, Root,
    RootOperation, Selected, SelectedField, SelectionKind, Shape,
  },
  package::Tier,
  positions::{Class, Fits},
  raw::{RawValues, RawVariable},
  resolve::{Scopes, Spelled},
  rules::{Accepted, accepted},
  set::ROOT,
  source::SourceMap,
  types::{Counter, Stop, Types},
};

mod one;
mod plan;
mod possible;
mod say;
mod spelling;

use one::Ones;
pub(crate) use plan::plan;
use possible::{Meeting, Objects};
use spelling::Classes;

/// What this phase finds that the plan of the documents goes on from.
#[derive(Default)]
pub(crate) struct Documents {
  /// What was asked of the types, and what is left of the budget.
  kept: Kept,
  /// Which spreads which.
  spreads: Spreads,
  /// For each operation and each fragment, by its place among them, whether it cannot be planned
  /// though no error stands in it: what it chooses from is not known, or it is on a circle. None
  /// where nothing is to be asked.
  refused: Vec<bool>,
}

/// What a phase over the documents keeps on the way, for the next.
#[derive(Default)]
struct Kept {
  budget: Budget,
  /// The fields of each type that something was selected from.
  fields: BTreeMap<DefId, Fields>,
  /// What each type that a field was found to have holds.
  held: BTreeMap<TyId, Held>,
  /// Which types stand where.
  fits: Fits,
  /// The objects that the types asked for are of.
  objects: Objects,
  /// The one spelling of each type that was asked for.
  ones: Ones,
  /// What each module that asked calls a type.
  called: BTreeMap<(ModuleId, DefId), Option<Spelled>>,
  /// The fields that need an argument which they are not given.
  lacking: BTreeSet<SelectionId>,
}

/// Holds what each operation and each fragment of `builder` selects against the types it is
/// selected from, reporting into `reporter`. `sources` says which package wrote what, and `values`
/// which arguments have a default. What it passes over it notes in `held_back`. Answers what the
/// plan goes on from, and the variables of operations that nothing uses, in id order: a rule says
/// them, so that none of the others is kept from what it says of the same operation.
#[allow(
  clippy::too_many_arguments,
  reason = "each is a phase's own answer or a store the phases share"
)]
pub(crate) fn select(
  declarations: &Declarations<'_, '_>,
  scopes: &Scopes<'_>,
  sources: &SourceMap,
  values: &RawValues<'_>,
  types: &mut Types,
  builder: &mut ModelBuilder,
  reporter: &mut Reporter,
  held_back: &mut HeldBack,
) -> (Documents, Vec<MemberId>) {
  let nothing = || (Documents::default(), Vec::new());
  let count = builder.executable_count();
  if count == 0 {
    return nothing();
  }
  let kept = Kept {
    budget: Budget::new(types.limits().max_selection_steps()),
    ..Kept::default()
  };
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
  let mut refused = vec![false; count];
  for (index, refused) in refused.iter_mut().enumerate() {
    let Some(executable) = select.builder.executable(index) else {
      return nothing();
    };
    select.known = true;
    let held = select.definition(&executable);
    if let Err(stop) = held {
      select.stopped(executable.def, stop);
      if matches!(stop, Stop::Steps) {
        return nothing();
      }
    }
    *refused = held.is_err() || !select.known;
  }
  let spreads = select.spreads();
  for (index, refused) in (0..).zip(&mut refused) {
    *refused |= !spreads.whole(index);
  }
  select.circles(&spreads, &mut refused);
  let mut unused: Vec<MemberId> = Vec::new();
  let all = select.unused(&spreads, &mut unused);
  unused.sort_unstable();
  if let Err((def, stop)) = all {
    select.stopped(def, stop);
    return (Documents::default(), unused);
  }
  let kept = Kept {
    budget: select.budget,
    fields: select.fields,
    held: select.held,
    fits: select.fits,
    objects: select.objects,
    ones: select.ones,
    called: select.called,
    lacking: select.lacking,
  };
  let documents = Documents {
    kept,
    spreads,
    refused,
  };
  (documents, unused)
}

/// What is left of `Limits::max_selection_steps`. Whatever the phase looks at it takes from here,
/// and it is paid for first, also where nothing comes of it.
struct Budget {
  steps: Cell<Counter>,
}

impl Default for Budget {
  /// A budget of no step.
  fn default() -> Self {
    Self::new(0)
  }
}

impl Budget {
  /// A budget of `max` steps.
  const fn new(max: u32) -> Self {
    Self {
      steps: Cell::new(Counter::new(max)),
    }
  }

  /// Pays for one thing to look at.
  fn pay(&self) -> Result<(), Stop> {
    self.pay_for(1)
  }

  /// Pays for `count` things to look at.
  fn pay_for(&self, count: usize) -> Result<(), Stop> {
    let mut steps = self.steps.get();
    if !steps.charge(dense(count)) {
      return Err(Stop::Steps);
    }
    self.steps.set(steps);
    Ok(())
  }

  /// `items`, each paid for before it is handed out: a `Stop` in place of the first that is not.
  fn each<I: IntoIterator>(&self, items: I) -> impl Iterator<Item = Result<I::Item, Stop>> {
    items
      .into_iter()
      .map(|item: I::Item| self.pay().map(|()| item))
  }

  /// The steps, for what counts its own.
  fn steps(&mut self) -> &mut Counter {
    self.steps.get_mut()
  }
}

/// One pair of braces on the way.
#[derive(Clone, Copy)]
struct Braces {
  /// The next selection in it.
  next: SelectionId,
  /// One past its last.
  end: SelectionId,
  /// The type it chooses from: an object, an interface or a union, written nullable.
  on: TyId,
  /// Whether it chooses the field of a subscription's root, which events answer.
  events: bool,
}

/// What a type holds under what wraps it.
#[derive(Clone, Copy)]
struct Held {
  ty: TyId,
  around: Around,
  /// Whether a `NonZero` around it is of what is no integer, which the rule on `NonZero` refuses
  /// where it is written.
  refused: bool,
}

/// What wraps a type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Around {
  /// Nothing that holds several.
  Nothing,
  /// A list or a set.
  Several,
  /// A map, wherever it stands on the way.
  Map,
}

/// What can be chosen from the values of a type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Chosen {
  /// Its fields, or those of its members.
  Something,
  /// Nothing: a value comes whole, or no answer has one, as with an input object and with a union
  /// of such.
  Nothing,
  /// Nothing, for a union that is of what is given and of what is answered. Where its declaration
  /// has both, it is the rule's on unions to refuse that one.
  Neither,
  /// What of it is not asked here, since it is somebody else's to refuse the type: whoever resolves
  /// a name that names none, or the rule on markers.
  Refused,
}

/// What the phase refuses, or passes over, unless somebody else has refused it: whether somebody has
/// is read off what was reported, once the phases and the rules are through, and never worked out
/// from what they judge by, since they need not judge alike.
#[derive(Default)]
pub(crate) struct HeldBack {
  /// The conditions on a type from which nothing can be chosen.
  conditions: Vec<Condition>,
  /// What would be said of the first thing that was passed over in silence.
  silent: Option<Diagnostic>,
  /// The operations and the fragments of which nobody knows a value: what it turns on was refused,
  /// there or elsewhere.
  unknown: Vec<DefId>,
}

/// A condition on a type from which nothing can be chosen.
struct Condition {
  /// The type as it is written.
  written: TypeExprId,
  /// What is said of it.
  report: Diagnostic,
}

impl HeldBack {
  /// Notes that what is at `at` is passed over in silence.
  fn pass_over(&mut self, at: Location) {
    self.silent.get_or_insert_with(|| say::no_choice(at));
  }

  /// Notes that no value is made of the one that is given at `at`, and nothing is said of it.
  pub(crate) fn pass_over_value(&mut self, at: Location) {
    self.silent.get_or_insert_with(|| say::no_value(at));
  }

  /// Notes that nobody knows a value of `def`, an operation or a fragment.
  pub(crate) fn note_unknown(&mut self, def: DefId) {
    self.unknown.push(def);
  }

  /// Notes the condition `written`, and what is said of it.
  fn note(&mut self, written: TypeExprId, report: Diagnostic) {
    self.conditions.push(Condition { written, report });
  }
}

/// The fields of a type.
struct Fields {
  /// Each by its name: of two of one name, which is refused where they are declared, the first.
  by_name: BTreeMap<Sym, MemberId>,
  /// The names of the first, in order, for a help.
  first: Vec<Sym>,
}

/// A type that a help names.
struct Named {
  def: DefId,
  /// The path that means it in the document: `None` for one that is too long to be written.
  path: Option<String>,
}

/// An argument that a selection gives.
#[derive(Clone, Copy)]
struct Supplied {
  /// Its place among those of the selection.
  index: u32,
  name: Sym,
  /// Where its name is written.
  at: Location,
  /// Where the selection gave one of the name before.
  before: Option<Location>,
}

/// What the phase reads, what it writes, and what it keeps on the way.
struct Select<'s, 'd, 'x, 'p> {
  declarations: &'s Declarations<'d, 'x>,
  scopes: &'s Scopes<'x>,
  sources: &'s SourceMap,
  values: &'s RawValues<'p>,
  /// The definitions that the language gives a meaning of their own: `string` among them, the type
  /// of `__typename`, and `NonZero`.
  keys: Keys,
  types: &'s mut Types,
  builder: &'s mut ModelBuilder,
  reporter: &'s mut Reporter,
  budget: Budget,
  /// The operation or the fragment at hand.
  within: DefId,
  /// The fields of each type that something was selected from.
  fields: BTreeMap<DefId, Fields>,
  /// What each type that a field was found to have holds.
  held: BTreeMap<TyId, Held>,
  /// Which types stand where.
  fits: Fits,
  /// The objects that the types asked for are of.
  objects: Objects,
  /// The one spelling of each type that was asked for: two that GraphQL has once are one.
  ones: Ones,
  /// Whether all that the definition at hand chooses from is known: what was passed over is not, nor
  /// is a root that was refused at a place outside of the definition.
  known: bool,
  /// Which types are one but for the `!` of a type argument.
  classes: Classes,
  /// What each module that asked calls a type: `None` where no path there means it.
  called: BTreeMap<(ModuleId, DefId), Option<Spelled>>,
  /// Where each type stands that a message had to name so.
  places: BTreeMap<DefId, String>,
  /// The fields that need an argument which they are not given.
  lacking: BTreeSet<SelectionId>,
  /// What was passed over.
  held_back: &'s mut HeldBack,
  /// The types that are a root by their name alone and have type parameters: each is said once.
  generic_roots: BTreeSet<DefId>,
  /// Whether the root package has a schema to extend: `None` until a missing root asks.
  extends: Option<bool>,
}

/// Every spread of a fragment that is there.
#[derive(Default)]
struct Spreads {
  /// The spreads, by what writes them, and then as written.
  edges: Vec<Edge>,
  /// For each operation and each fragment, by its place among them, what it spreads.
  of: Vec<Reaches>,
}

/// What one operation or one fragment spreads.
#[derive(Clone, Copy)]
struct Reaches {
  /// Its spreads, a run of the edges.
  spreads: PoolRange,
  /// Whether each of them names a fragment.
  whole: bool,
}

impl Spreads {
  /// The spreads that the operation or the fragment at `at` writes.
  fn of(&self, at: u32) -> &[Edge] {
    self
      .of
      .get(at as usize)
      .and_then(|one: &Reaches| {
        let PoolRange { start, end } = one.spreads;
        self.edges.get(start as usize..end as usize)
      })
      .unwrap_or_default()
  }

  /// The operations and the fragments, each after the fragments that it spreads: but that one of a
  /// circle comes before what it spreads.
  fn order(&self) -> Vec<u32> {
    let mut order = Vec::new();
    let mut seen: Vec<bool> = vec![false; self.of.len()];
    // Each on the way, and its next spread.
    let mut open: Vec<(u32, usize)> = Vec::new();
    for index in 0..dense(self.of.len()) {
      let mut next = Some(index);
      loop {
        if let Some(one) = next.take()
          && let Some(seen) = seen.get_mut(one as usize)
          && !*seen
        {
          *seen = true;
          open.push((one, 0));
        }
        let Some((one, at)) = open.last_mut() else {
          break;
        };
        match self.of(*one).get(*at) {
          Some(edge) => {
            *at = at.saturating_add(1);
            next = Some(edge.to);
          }
          None => {
            order.push(*one);
            open.pop();
          }
        }
      }
    }
    order
  }

  /// Whether each spread that it writes names a fragment.
  fn whole(&self, at: u32) -> bool {
    self
      .of
      .get(at as usize)
      .is_some_and(|one: &Reaches| one.whole)
  }
}

/// One spread of a fragment.
#[derive(Clone, Copy)]
struct Edge {
  /// What writes it, by its place among the operations and fragments.
  from: u32,
  /// The fragment that it names, by its.
  to: u32,
  /// The spread.
  at: SelectionId,
}

impl<'s, 'd, 'x, 'p> Select<'s, 'd, 'x, 'p> {
  /// The phase, going on from `kept`.
  #[allow(
    clippy::too_many_arguments,
    reason = "each is a phase's own answer or a store the phases share"
  )]
  fn again(
    kept: Kept,
    declarations: &'s Declarations<'d, 'x>,
    scopes: &'s Scopes<'x>,
    sources: &'s SourceMap,
    values: &'s RawValues<'p>,
    types: &'s mut Types,
    builder: &'s mut ModelBuilder,
    reporter: &'s mut Reporter,
    held_back: &'s mut HeldBack,
  ) -> Self {
    let Kept {
      budget,
      fields,
      held,
      fits,
      objects,
      ones,
      called,
      lacking,
    } = kept;
    Self {
      declarations,
      scopes,
      sources,
      values,
      keys: Keys {
        map_key: binding(declarations, builder, CORE, TYPE, b"MapKey"),
        non_zero: binding(declarations, builder, CORE, TYPE, b"NonZero"),
        string: binding(declarations, builder, ALLOC, TYPE, b"string"),
        id: binding(declarations, builder, ALLOC, TYPE, b"id"),
      },
      types,
      builder,
      reporter,
      budget,
      within: DefId::new(0),
      fields,
      held,
      fits,
      objects,
      ones,
      known: true,
      classes: Classes::default(),
      called,
      places: BTreeMap::new(),
      lacking,
      held_back,
      generic_roots: BTreeSet::new(),
      extends: None,
    }
  }
}

impl Select<'_, '_, '_, '_> {
  /// Holds the selections of `executable` against its type.
  fn definition(&mut self, executable: &Executable) -> Result<(), Stop> {
    self.within = executable.def;
    let on = match (executable.operation, executable.condition) {
      (Some(operation), _) => {
        let root = self.root(executable.def, operation);
        if let Some(root) = root {
          self.builder.set_root(executable.def, root);
        }
        root
      }
      (None, Some(condition)) => self.condition(condition)?,
      // One whose condition was not lowered: it has type parameters, or a limit was passed.
      (None, None) => {
        let at = self.builder.def_location(executable.def);
        self.pass_over(at);
        None
      }
    };
    let Some(on) = on else {
      self.known = false;
      return Ok(());
    };
    let first = Braces {
      next: SelectionId::new(executable.selections.start()),
      end: SelectionId::new(executable.selections.end()),
      on: self.nullable(on)?,
      events: executable.operation == Some(RootOperation::Subscription),
    };
    self.braces(first)
  }

  /// Whether the root package wrote `def`.
  fn in_root(&self, def: DefId) -> bool {
    let module = self.builder.def_module(def);
    module
      .and_then(|module| self.declarations.modules.get(module.get() as usize))
      .is_some_and(|entry| entry.package == ROOT)
  }

  /// The object that the schema has as its root for the operation `def`. `None`, and reported, when
  /// it has none, or a generic one that nothing gives its arguments; and `None` where a rule refuses
  /// the operation, one of another package than the root's, or the root that the schema has.
  fn root(&mut self, def: DefId, operation: RootOperation) -> Option<TyId> {
    let written = match self.builder.schema_root(operation) {
      _ if !self.in_root(def) => None,
      Some(Root::Written(root)) => self.builder.occurrence(root).and_then(|root| root.ty),
      Some(Root::Presumed(root)) => match self.plain(root) {
        Some(ty) => Some(ty),
        None => {
          self.generic_root(root);
          return None;
        }
      },
      // A schema without a query root is refused once, whatever is asked of it.
      None if operation == RootOperation::Query => None,
      None => {
        self.no_root(def, operation);
        return None;
      }
    };
    let root = written.filter(|&ty: &TyId| match self.builder.ty_shape(ty) {
      Some(Shape::Named(def)) => self.builder.def_kind(def) == Some(DefKind::Object),
      _ => false,
    });
    if root.is_none() {
      self.pass_over(self.builder.def_location(def));
    }
    root
  }

  /// Passes over what is at `at`, in silence. What the definition at hand chooses from is not known
  /// then.
  fn pass_over(&mut self, at: Location) {
    self.known = false;
    self.held_back.pass_over(at);
  }

  /// The type of `def`, written nullable, when it has no type parameters: a type of one that has
  /// some is of its arguments too.
  fn plain(&mut self, def: DefId) -> Option<TyId> {
    let generic = self.builder.type_param_count(def) > 0;
    (!generic).then(|| self.builder.intern_named(def, &[], false))
  }

  /// The type that `condition` names: `None` when nothing can be chosen from it, which is said at the
  /// end, where nobody has refused what is written.
  fn condition(&mut self, condition: TypeExprId) -> Result<Option<TyId>, Stop> {
    let Some(occurrence) = self.builder.occurrence(condition) else {
      self.known = false;
      return Ok(None);
    };
    let at = occurrence.location;
    let report = match occurrence.ty {
      None => say::no_choice(at),
      Some(ty) => match self.chosen(ty)? {
        Chosen::Something => return Ok(Some(ty)),
        Chosen::Nothing if self.holds_objects(ty)? => self.not_asked_yet(at, condition, ty),
        Chosen::Nothing => self.not_composite(at, ty),
        Chosen::Neither => self.of_neither(at, ty),
        Chosen::Refused => say::no_choice(at),
      },
    };
    self.known = false;
    self.held_back.note(condition, report);
    Ok(None)
  }

  /// Holds the spread of `fragment`, `selection`, against the type that `braces`, which it stands in,
  /// choose from.
  fn spread(
    &mut self,
    selection: &Selected,
    fragment: Option<DefId>,
    braces: Braces,
  ) -> Result<(), Stop> {
    let Some(fragment) = fragment else {
      // A name that names none is refused where it is resolved.
      self.pass_over(selection.location);
      return Ok(());
    };
    if let Some(ty) = self.fragment_on(fragment)? {
      self.stands(selection, braces.on, ty, Some(fragment))?;
    }
    Ok(())
  }

  /// The type that the fragment `def` is on: `None` when nothing can be chosen from it, or it is
  /// somebody else's to refuse it, which comes out at the fragment.
  fn fragment_on(&mut self, def: DefId) -> Result<Option<TyId>, Stop> {
    match self.builder.def_condition(def) {
      Some(condition) => self.named_by(condition),
      None => Ok(None),
    }
  }

  /// The type that `condition` names: `None` when nothing can be chosen from it, or it is somebody
  /// else's to refuse it. [`condition`](Self::condition) says what there is to say of it.
  fn named_by(&mut self, condition: TypeExprId) -> Result<Option<TyId>, Stop> {
    let written = self.builder.occurrence(condition);
    match written.and_then(|written| written.ty) {
      Some(ty) if self.chosen(ty)? == Chosen::Something => Ok(Some(ty)),
      _ => Ok(None),
    }
  }

  /// Whether some value of `on`, which `selection` stands on, can be of `ty`, the type that it is
  /// on, an inline fragment or the spread of `fragment`: reported where none can.
  fn stands(
    &mut self,
    selection: &Selected,
    on: TyId,
    ty: TyId,
    fragment: Option<DefId>,
  ) -> Result<bool, Stop> {
    let ty = self.nullable(ty)?;
    let (here, there) = (self.one(on)?, self.one(ty)?);
    let meeting = self.meet(here, there)?;
    match meeting {
      Meeting::Shared => {}
      Meeting::Never => {
        let spelling = self.apart_by_spelling(here, there)?;
        self.never(selection, on, ty, fragment, spelling)?;
      }
      Meeting::Refused => self.pass_over(selection.location),
    }
    Ok(meeting != Meeting::Never)
  }

  /// Whether `ty` is a list, a set or a map, and something can be chosen from what it holds.
  fn holds_objects(&mut self, ty: TyId) -> Result<bool, Stop> {
    let held = self.held(ty)?;
    Ok(held.around != Around::Nothing && self.chosen(held.ty)? == Chosen::Something)
  }

  /// What can be chosen from the values of `ty`.
  fn chosen(&mut self, ty: TyId) -> Result<Chosen, Stop> {
    let def = match self.builder.ty_shape(ty) {
      Some(Shape::Named(def)) => def,
      Some(Shape::List(_)) => return Ok(Chosen::Nothing),
      // No document has a type parameter: a list of them is refused, and nothing behind it is read.
      Some(Shape::Unresolved | Shape::Param(_)) | None => return Ok(Chosen::Refused),
    };
    if self.builder.def_marker(def) {
      return Ok(Chosen::Refused);
    }
    if !matches!(
      self.builder.def_kind(def),
      Some(DefKind::Object | DefKind::Interface | DefKind::Union)
    ) {
      return Ok(Chosen::Nothing);
    }
    Ok(if self.fits(ty, Class::Output)? {
      Chosen::Something
    } else if self.fits(ty, Class::Input)? {
      Chosen::Nothing
    } else {
      Chosen::Neither
    })
  }

  /// Whether `ty` can stand in the positions of `class`: for an output, whether it can be a field's
  /// type, or one that a field's type holds. Each argument in it is paid for, once.
  fn fits(&mut self, ty: TyId, class: Class) -> Result<bool, Stop> {
    let model = self.builder.so_far();
    let pay = |count: usize| self.budget.pay_for(count);
    let unfit = self.fits.unfit(model, ty, class, pay)?;
    Ok(unfit.is_none())
  }

  /// Walks the selections in `first`, the braces of one definition, and in all below them: what each
  /// chooses from is written nullable.
  fn braces(&mut self, first: Braces) -> Result<(), Stop> {
    let mut open: Vec<Braces> = vec![first];
    while let Some(braces) = open.last_mut() {
      if braces.next >= braces.end {
        open.pop();
        continue;
      }
      let (id, here) = (braces.next, *braces);
      let Some(selection) = self.builder.selected_at(id) else {
        return Ok(());
      };
      braces.next = selection.after;
      self.budget.pay()?;
      let inner = Braces {
        next: SelectionId::new(id.get().saturating_add(1)),
        end: selection.after,
        ..here
      };
      let below = match selection.kind {
        SelectionKind::Field(field) => match self.field(id, &selection, field, here)? {
          Some(on) => Some(Braces {
            on: self.nullable(on)?,
            events: false,
            ..inner
          }),
          None => None,
        },
        SelectionKind::Spread(fragment) => {
          self.spread(&selection, fragment, here)?;
          None
        }
        SelectionKind::Inline(None) => Some(inner),
        SelectionKind::Inline(Some(condition)) => match self.condition(condition)? {
          Some(ty) if self.stands(&selection, here.on, ty, None)? => Some(Braces {
            on: self.nullable(ty)?,
            ..inner
          }),
          _ => None,
        },
      };
      open.extend(below);
    }
    Ok(())
  }

  /// Holds the field `field`, the selection `id`, against the type that `braces`, which it stands
  /// in, choose from. Answers the type that its own braces choose from, if it has some, and may.
  fn field(
    &mut self,
    id: SelectionId,
    selection: &Selected,
    field: SelectedField,
    braces: Braces,
  ) -> Result<Option<TyId>, Stop> {
    let on = braces.on;
    let Some(Shape::Named(def)) = self.builder.ty_shape(on) else {
      return Ok(None);
    };
    match self.builder.spelling(field.name()) {
      b"__typename" => {
        self.typename(id, selection)?;
        return Ok(None);
      }
      b"__schema" | b"__type" => {
        self.asks_the_schema(selection, field);
        return Ok(None);
      }
      _ => {}
    }
    let Some(member) = self.member(def, field.name())? else {
      self.no_field(selection, field, braces, def)?;
      // Which arguments it takes nobody knows: only that a name is given again is wrong of any.
      for given in self.supplied(id)? {
        if let Some(before) = given.before {
          self.given_again(given.name, given.at, before);
        }
      }
      return Ok(None);
    };
    let Some(ty) = self.member_type(member, on, def, selection.location)? else {
      return Ok(None);
    };
    self.builder.set_selected(id, Some(member), ty);
    self.arguments(id, selection, member, on, def)?;
    self.below(selection, field, ty)
  }

  /// `__typename`: a `string`, which takes nothing and which nothing can be chosen from.
  fn typename(&mut self, id: SelectionId, selection: &Selected) -> Result<(), Stop> {
    if let Some(string) = self.keys.string {
      let ty = self.builder.intern_named(string, &[], true);
      self.builder.set_selected(id, None, ty);
    }
    for given in self.supplied(id)? {
      match given.before {
        Some(before) => self.given_again(given.name, given.at, before),
        None => self.typename_takes_none(given.name, given.at),
      }
    }
    if let Some(at) = selection.braces {
      self.typename_has_none(at);
    }
    Ok(())
  }

  /// The field of `def`, an object or an interface, that is named `name`.
  fn member(&mut self, def: DefId, name: Sym) -> Result<Option<MemberId>, Stop> {
    let fields = self.fields_of(def)?;
    Ok(fields.by_name.get(&name).copied())
  }

  /// The fields of `def`: none for one that is no object and no interface.
  fn fields_of(&mut self, def: DefId) -> Result<&Fields, Stop> {
    if !self.fields.contains_key(&def) {
      let mut fields = Fields {
        by_name: BTreeMap::new(),
        first: Vec::new(),
      };
      if matches!(
        self.builder.def_kind(def),
        Some(DefKind::Object | DefKind::Interface)
      ) {
        for part in self.parts(def) {
          for member in self.budget.each(part?.members()) {
            let member = member?;
            let Some(name) = self.builder.member_name(member) else {
              continue;
            };
            if fields.by_name.contains_key(&name) {
              continue;
            }
            fields.by_name.insert(name, member);
            if fields.first.len() <= say::FIELDS_SHOWN {
              fields.first.push(name);
            }
          }
        }
      }
      self.fields.insert(def, fields);
    }
    Ok(&self.fields[&def])
  }

  /// What `def` is made of, each paid for: its definition and its extensions, but for those that the
  /// orphan rule refuses, which give it nothing.
  fn parts(&self, def: DefId) -> impl Iterator<Item = Result<Contribution<'_>, Stop>> {
    let model = self.builder.so_far();
    self.budget.each(model.def(def).contributions()).filter(
      move |part: &Result<Contribution<'_>, Stop>| match part {
        Ok(part) => accepted(model, self.sources, def, part) != Accepted::Refused,
        Err(_) => true,
      },
    )
  }

  /// The type of `member`, a field of `def` or an argument of one, under the type arguments of `on`,
  /// a type of `def`. `None`, or the unresolved type, when nothing is known of it: that is reported
  /// where it is written, and passed over at `at`.
  fn member_type(
    &mut self,
    member: MemberId,
    on: TyId,
    def: DefId,
    at: Location,
  ) -> Result<Option<TyId>, Stop> {
    let written = self
      .builder
      .member_ty(member)
      .and_then(|ty: TypeExprId| self.builder.occurrence(ty)?.ty);
    let ty = match written {
      Some(ty) => self.under(ty, on, def)?,
      None => None,
    };
    let shape = ty.and_then(|ty: TyId| self.builder.ty_shape(ty));
    if matches!(shape, None | Some(Shape::Unresolved)) {
      self.pass_over(at);
    }
    Ok(ty)
  }

  /// `ty`, a type that `def` writes, under the type arguments of `on`, a type of `def`.
  fn under(&mut self, ty: TyId, on: TyId, def: DefId) -> Result<Option<TyId>, Stop> {
    if self.builder.ty_closed(ty) {
      return Ok(Some(ty));
    }
    self
      .types
      .derived
      .rebuild(self.builder, self.budget.steps(), false, ty, on, def)
  }

  /// The arguments that the selection `id` gives, in written order, each paid for.
  fn supplied(&self, id: SelectionId) -> Result<Vec<Supplied>, Stop> {
    let mut first: BTreeMap<Sym, Location> = BTreeMap::new();
    let mut supplied = Vec::new();
    let given = self.budget.each(self.builder.selection_arguments(id));
    for (index, given) in (0..).zip(given) {
      let (name, at) = given?;
      let before = first.get(&name).copied();
      first.entry(name).or_insert(at);
      supplied.push(Supplied {
        index,
        name,
        at,
        before,
      });
    }
    Ok(supplied)
  }

  /// The arguments that the field `member` takes, by their names, each paid for: of two of one
  /// name, which is refused where they are declared, the first.
  fn taken(&self, member: MemberId) -> Result<BTreeMap<Sym, MemberId>, Stop> {
    let mut taken = BTreeMap::new();
    for argument in self.budget.each(self.builder.member_arguments(member)) {
      let argument = argument?;
      if let Some(name) = self.builder.member_name(argument) {
        taken.entry(name).or_insert(argument);
      }
    }
    Ok(taken)
  }

  /// Holds the arguments that the selection `id`, one of a value of `on`, writes against those that
  /// `member`, the field of `def` that it chooses, takes.
  fn arguments(
    &mut self,
    id: SelectionId,
    selection: &Selected,
    member: MemberId,
    on: TyId,
    def: DefId,
  ) -> Result<(), Stop> {
    let supplied = self.supplied(id)?;
    let taken = self.taken(member)?;
    let given: BTreeSet<Sym> = supplied.iter().map(|given: &Supplied| given.name).collect();
    for one in &supplied {
      let argument = taken.get(&one.name).copied();
      if let Some(argument) = argument {
        let ty = self.member_type(argument, on, def, one.at)?;
        self
          .builder
          .set_selection_argument(id, one.index, argument, ty);
      }
      if let Some(before) = one.before {
        self.given_again(one.name, one.at, before);
      } else if argument.is_none() {
        self.no_argument(member, def, one, &taken, &given);
      }
    }
    // What is chosen does not turn on the type of one that is not given.
    let known = self.known;
    for (name, argument) in taken {
      if !given.contains(&name)
        && !self.values.defaults.contains_key(&argument)
        && let Some(ty) = self.member_type(argument, on, def, selection.location)?
        && self.builder.ty_non_null(ty)
      {
        self.missing(selection, member, def, argument, ty);
        self.lacking.insert(id);
      }
    }
    self.known = known;
    Ok(())
  }

  /// The type that the braces of the field `field`, whose value is of `ty`, choose from.
  /// `None` where it has none, and, reported, where it has some and may not, and where it has none
  /// and must.
  fn below(
    &mut self,
    selection: &Selected,
    field: SelectedField,
    ty: TyId,
  ) -> Result<Option<TyId>, Stop> {
    let (held, chosen) = self.chosen_of(ty)?;
    match (chosen, selection.braces) {
      (Chosen::Something, Some(_)) => return Ok(Some(held.ty)),
      (Chosen::Something, None) => self.no_braces(selection, field, held)?,
      (Chosen::Nothing, Some(at)) => self.leaf_braces(field, ty, at),
      (Chosen::Nothing, None) => {}
      (Chosen::Neither | Chosen::Refused, _) => self.pass_over(selection.location),
    }
    Ok(None)
  }

  /// What a field of type `ty` holds, and what can be chosen from it.
  fn chosen_of(&mut self, ty: TyId) -> Result<(Held, Chosen), Stop> {
    let held = self.held(ty)?;
    // One that no field can have is refused by the rule on what a member is of: where the field is
    // declared or, where type arguments make it so, at the type that they are written in.
    let chosen = if !held.refused && self.fits(held.ty, Class::Output)? {
      self.chosen(held.ty)?
    } else {
      Chosen::Refused
    };
    Ok((held, chosen))
  }

  /// What `ty` holds under its lists, its sets, its maps, whose values count, and `NonZero`: each of
  /// them paid for, once for each type.
  fn held(&mut self, ty: TyId) -> Result<Held, Stop> {
    if let Some(&held) = self.held.get(&ty) {
      return Ok(held);
    }
    let mut held = Held {
      ty,
      around: Around::Nothing,
      refused: false,
    };
    loop {
      self.budget.pay()?;
      let Some(next) = self.wrapped(held) else {
        break;
      };
      held = next;
    }
    self.held.insert(ty, held);
    Ok(held)
  }

  /// What the outermost list, set, map or `NonZero` of `held` holds, and what is around that:
  /// `None` where there is none.
  fn wrapped(&self, held: Held) -> Option<Held> {
    let mut refused = held.refused;
    let (next, around) = match self.builder.ty_shape(held.ty)? {
      Shape::List(element) => (element, Around::Several),
      Shape::Named(def) => {
        let args = self.builder.ty_args(held.ty);
        match self.builder.def_collection(def) {
          Some(Collection::Map) => (*args.get(1)?, Around::Map),
          Some(Collection::Set) => (*args.first()?, Around::Several),
          _ if self.keys.non_zero == Some(def) => {
            let argument = *args.first()?;
            refused = refused || !self.is_integer(argument);
            (argument, held.around)
          }
          _ => return None,
        }
      }
      Shape::Param(_) | Shape::Unresolved => return None,
    };
    let around = if held.around == Around::Map {
      Around::Map
    } else {
      around
    };
    Some(Held {
      ty: next,
      around,
      refused,
    })
  }

  /// Whether `ty` is an integer primitive.
  fn is_integer(&self, ty: TyId) -> bool {
    match self.builder.ty_shape(ty) {
      Some(Shape::Named(def)) => matches!(
        self.builder.so_far().def(def).intrinsic(),
        Some(Primitive::Int(_))
      ),
      _ => false,
    }
  }

  /// How the definition at hand names the first objects of `on`, an interface or a union, that have
  /// a field named `name`, at most `most` of them: only those that it can name, and that have no
  /// type parameters.
  fn having(&mut self, on: TyId, name: Sym, most: usize) -> Result<Vec<Named>, Stop> {
    let on = self.one(on)?;
    self.learn(on)?;
    let mut objects: Vec<DefId> = Vec::new();
    for object in self.budget.each(self.objects.of(on)) {
      if let Some(Shape::Named(def)) = self.builder.ty_shape(*object?)
        && self.builder.type_param_count(def) == 0
      {
        objects.push(def);
      }
    }
    objects.sort_unstable();
    let mut named = Vec::new();
    for object in objects {
      if named.len() == most {
        break;
      }
      if self.may_name(object) && self.member(object, name)?.is_some() {
        named.extend(self.call(object)?);
      }
    }
    Ok(named)
  }

  /// The tier that the package of the definition `def` is declared at.
  fn tier(&self, def: DefId) -> Option<Tier> {
    let module = self.builder.def_module(def)?;
    let package = self.builder.so_far().module(module).package();
    self.builder.package_tier(package)
  }

  /// Whether the package of the definition at hand is of a tier that holds all that the package of
  /// `def` is: a type of a higher one may need more than it has.
  fn may_name(&self, def: DefId) -> bool {
    self.tier(def) <= self.tier(self.within)
  }

  /// What the module of the definition at hand calls the type `def`: `None` where no path there
  /// means it.
  fn call(&mut self, def: DefId) -> Result<Option<Named>, Stop> {
    self.call_within(self.within, def)
  }

  /// What the module of the definition `within` calls the type `def`: `None` where no path there
  /// means it. It is found once for each module that asks, and paid for then.
  fn call_within(&mut self, within: DefId, def: DefId) -> Result<Option<Named>, Stop> {
    let Some(from) = self.builder.def_module(within) else {
      return Ok(None);
    };
    if !self.called.contains_key(&(from, def)) {
      let steps = self.scopes.spelling_steps(self.builder, from, def);
      self.budget.pay_for(steps)?;
      let path = self.scopes.spelled(self.builder, from, def);
      self.called.insert((from, def), path);
    }
    let spelled = self.called.get(&(from, def)).and_then(Option::as_ref);
    Ok(spelled.map(|spelled: &Spelled| Named {
      def,
      path: match spelled {
        Spelled::Path(path) => Some(path.clone()),
        Spelled::Longer => None,
      },
    }))
  }

  /// `ty`, written nullable, each of its arguments paid for where that has to be made.
  fn nullable(&mut self, ty: TyId) -> Result<TyId, Stop> {
    if !self.builder.ty_non_null(ty) {
      return Ok(ty);
    }
    for argument in self.budget.each(self.builder.ty_args(ty)) {
      argument?;
    }
    Ok(self.builder.intern_nullness(ty, false))
  }

  /// Every spread of a fragment that is there, by the operation or the fragment that writes it.
  fn spreads(&self) -> Spreads {
    let mut spreads = Spreads::default();
    for from in 0..self.builder.executable_count() {
      let first = dense(spreads.edges.len());
      let mut whole = true;
      let within = self.builder.executable(from).map(|one| one.selections);
      for at in within.unwrap_or(IdRange::new(0, 0)) {
        let Some(selection) = self.builder.selected_at(at) else {
          continue;
        };
        let SelectionKind::Spread(fragment) = selection.kind else {
          continue;
        };
        match fragment.and_then(|fragment: DefId| self.builder.executable_index(fragment)) {
          Some(to) => spreads.edges.push(Edge {
            from: dense(from),
            to: dense(to),
            at,
          }),
          None => whole = false,
        }
      }
      let end = dense(spreads.edges.len());
      spreads.of.push(Reaches {
        spreads: PoolRange { start: first, end },
        whole,
      });
    }
    spreads
  }

  /// Adds to `unused` the variables that an operation declares, and that neither the operation nor a
  /// fragment that it reaches by `spreads` uses, one operation after another: where the steps run out
  /// in one, those of the operations before it are there. Where a spread on the way names no fragment, or
  /// something there that may hold a variable was refused before it was read, nothing is known, and
  /// none is added.
  fn unused(&self, spreads: &Spreads, unused: &mut Vec<MemberId>) -> Result<(), (DefId, Stop)> {
    let count = self.builder.executable_count();
    // The last operation that each was reached from, one past its place.
    let mut reached: Vec<u32> = vec![0; count];
    for index in 0..count {
      let Some(Executable {
        def,
        operation: Some(_),
        ..
      }) = self.builder.executable(index)
      else {
        continue;
      };
      let mut left: BTreeMap<Sym, Vec<MemberId>> = BTreeMap::new();
      for variable in self.builder.def_members(def) {
        if let Some(name) = self.builder.member_name(variable) {
          left.entry(name).or_default().push(variable);
        }
      }
      let mark = dense(index).saturating_add(1);
      let mut whole = true;
      let mut next = vec![dense(index)];
      while !left.is_empty()
        && let Some(at) = next.pop()
      {
        match reached.get_mut(at as usize) {
          Some(slot) if *slot != mark => *slot = mark,
          _ => continue,
        }
        let Some(of) = self.builder.executable(at as usize) else {
          continue;
        };
        for variable in self.budget.each(self.uses(of.def)) {
          left.remove(&variable.map_err(|stop: Stop| (def, stop))?.name);
        }
        for spread in self.budget.each(spreads.of(at)) {
          next.push(spread.map_err(|stop: Stop| (def, stop))?.to);
        }
        whole &= spreads.whole(at) && !self.values.unread.contains(&of.def);
      }
      if whole {
        unused.extend(left.into_values().flatten());
      }
    }
    Ok(())
  }

  /// The variables that `def`, an operation or a fragment, writes in what it gives.
  fn uses(&self, def: DefId) -> &'_ [RawVariable] {
    let all = &self.values.variables;
    let first = all.partition_point(|variable: &RawVariable| variable.def < def);
    let rest = all.get(first..).unwrap_or_default();
    let len = rest.partition_point(|variable: &RawVariable| variable.def == def);
    rest.get(..len).unwrap_or_default()
  }

  /// Reports the fragments that all come back to one another by `spreads`, once for all of them,
  /// by whichever spreads: also by one that can bring nothing where it stands, as GraphQL has it.
  /// Each of them is marked in `refused`.
  fn circles(&mut self, spreads: &Spreads, refused: &mut [bool]) {
    if spreads.edges.is_empty() {
      return;
    }
    let count = self.builder.executable_count();
    let row = |node: u32| spreads.of(node);
    let group = scc::components(count, |node: usize, successors: &mut Vec<u32>| {
      successors.extend(row(dense(node)).iter().map(|edge: &Edge| edge.to));
    });
    let of = |node: u32| group.get(node as usize).copied();
    // From the least fragment of each circle, breadth first within it, until a spread leads back:
    // how each fragment was reached.
    let mut reached: Vec<Option<Edge>> = vec![None; count];
    let mut said: Vec<Vec<Edge>> = Vec::new();
    let mut circular: Vec<bool> = vec![false; count];
    for least in 0..dense(count) {
      if of(least) != Some(least) {
        continue;
      }
      let mut next = vec![least];
      let mut back = None;
      while back.is_none() && !next.is_empty() {
        let mut after = Vec::new();
        for node in next {
          for &edge in row(node) {
            if edge.to == least {
              back = back.or(Some(edge));
            } else if of(edge.to) == Some(least)
              && let Some(slot) = reached.get_mut(edge.to as usize)
              && slot.is_none()
            {
              *slot = Some(edge);
              after.push(edge.to);
            }
          }
        }
        next = after;
      }
      let Some(mut edge) = back else {
        continue;
      };
      let mut way = vec![edge];
      while edge.from != least
        && let Some(before) = reached.get(edge.from as usize).copied().flatten()
      {
        edge = before;
        way.push(edge);
      }
      way.reverse();
      said.push(way);
      if let Some(circular) = circular.get_mut(least as usize) {
        *circular = true;
      }
    }
    for (group, refused) in group.iter().zip(refused) {
      *refused |= circular.get(*group as usize) == Some(&true);
    }
    for way in said {
      self.spreads_itself(&way);
    }
  }
}

#[cfg(test)]
mod tests;
