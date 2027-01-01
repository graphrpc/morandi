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
//!
//! An extension that the orphan rule refuses gives a type nothing here: no field, and no interface.
//!
//! What was refused is not judged: below a field that is not there, and in the braces of what is on
//! no type, nothing is looked at, so that one mistake is one report. Neither is what is of a type
//! that somebody else refuses, nor an operation that he does, such as one that a dependency writes:
//!
//! - **At a field and at an operation's root** a type that did not resolve, or from which nothing
//!   can be chosen though no scalar and no enum is meant, is always the schema's mistake. It is said
//!   there, and nothing here.
//! - **At a condition** the document writes the type itself. Nothing is said where an error stands in
//!   what is written there, or in a definition that it names, by way of however many aliases;
//!   otherwise the condition is refused, once the rules have spoken: [`HeldBack`] has it until then.
//! - **Nothing is lost:** where the whole analysis would end without any error, the first thing that
//!   was passed over is refused.
//!
//! # What it costs
//!
//! `Limits::max_selection_steps` pays a step for each thing that is looked at, before it is, and
//! whatever is found in it: a selection; an argument that is given, and one that is taken; a
//! definition and an extension of a type, and each field and each interface in them; a list, a set,
//! a map and a `NonZero` around a type, and that type; a member of a union, and any other definition
//! that a help could name; the names on the path by which a module can write it, and the globs that
//! may bring it there; and what `Types`' rebuild counts of a type that is read under another's
//! arguments; and where a type is judged or built, each of its arguments, those among them that no
//! text writes, since a default fills them. [`Budget`] hands each of them out. A type's fields by
//! their names, what a type holds, which objects are of which interface, and what a module calls a
//! type are looked at once, and kept. Past the bound the definition is `resource-limit`, at its
//! name, and nothing more is held against types in it, nor in any after it. What [`HeldBack`] asks
//! at the end no step pays for: it goes once through what each condition that it has writes, and
//! once through each alias that one of them names.

use core::cell::Cell;
use std::{
  collections::{BTreeMap, BTreeSet},
  string::String,
  vec,
  vec::Vec,
};

use tokora::diagnostic::Location;

use super::{
  builtin::{ALLOC, CORE, TYPE},
  declare::Declarations,
  diagnostic::{Diagnostic, Reporter},
  id::{DefId, MemberId, ModuleId, SelectionId, Sym, TyId, TypeExprId, dense},
  instantiate::binding,
  model::{
    Collection, Contribution, DefKind, Executable, ModelBuilder, Primitive, Root, RootOperation,
    Selected, SelectedField, SelectionKind, Shape,
  },
  package::Tier,
  positions::{Class, Fits},
  raw::RawValues,
  resolve::{Scopes, Spelled},
  rules::{Accepted, accepted},
  set::ROOT,
  source::SourceMap,
  types::{Counter, Stop, Types, unions::OwnMember},
};

mod say;

/// Holds what each operation and each fragment of `builder` selects against the types it is
/// selected from, reporting into `reporter`. `sources` says which package wrote what, and `values`
/// which arguments have a default. What it passes over it notes in `held_back`.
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
) {
  if builder.executable_count() == 0 {
    return;
  }
  let budget = Budget::new(types.limits().max_selection_steps());
  let mut select = Select {
    declarations,
    scopes,
    sources,
    values,
    string: binding(declarations, builder, ALLOC, TYPE, b"string"),
    non_zero: binding(declarations, builder, CORE, TYPE, b"NonZero"),
    types,
    builder,
    reporter,
    budget,
    within: DefId::new(0),
    fields: BTreeMap::new(),
    held: BTreeMap::new(),
    fits: Fits::default(),
    objects: None,
    called: BTreeMap::new(),
    places: BTreeMap::new(),
    held_back,
    generic_roots: BTreeSet::new(),
    extends: None,
  };
  for index in 0..select.builder.executable_count() {
    let Some(executable) = select.builder.executable(index) else {
      return;
    };
    if let Err(stop) = select.definition(&executable) {
      select.stopped(executable.def, stop);
      if matches!(stop, Stop::Steps) {
        return;
      }
    }
  }
}

/// What is left of `Limits::max_selection_steps`. Whatever the phase looks at it takes from here,
/// and it is paid for first, also where nothing comes of it.
struct Budget {
  steps: Cell<Counter>,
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
  /// The type it chooses from: a named one, an object, an interface or a union.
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
  /// Where the first thing is that was passed over in silence.
  silent: Option<Location>,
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
    self.silent.get_or_insert(at);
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
  /// `alloc`'s `string`, the type of `__typename`.
  string: Option<DefId>,
  /// `core`'s `NonZero`.
  non_zero: Option<DefId>,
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
  /// The objects without type parameters that write each interface, by the interface as a closed
  /// type, written nullable, for a help: `None` until one asks.
  objects: Option<BTreeMap<TyId, Vec<DefId>>>,
  /// What each module that asked calls a type: `None` where no path there means it.
  called: BTreeMap<(ModuleId, DefId), Option<Spelled>>,
  /// Where each type stands that a message had to name so.
  places: BTreeMap<DefId, String>,
  /// What was passed over.
  held_back: &'s mut HeldBack,
  /// The types that are a root by their name alone and have type parameters: each is said once.
  generic_roots: BTreeSet<DefId>,
  /// Whether the root package has a schema to extend: `None` until a missing root asks.
  extends: Option<bool>,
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
        self.held_back.pass_over(at);
        None
      }
    };
    let Some(on) = on else {
      return Ok(());
    };
    let first = Braces {
      next: SelectionId::new(executable.selections.start()),
      end: SelectionId::new(executable.selections.end()),
      on,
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
      self.held_back.pass_over(self.builder.def_location(def));
    }
    root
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
    self.held_back.note(condition, report);
    Ok(None)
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

  /// Walks the selections in `first`, the braces of one definition, and in all below them.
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
        SelectionKind::Field(field) => {
          self
            .field(id, &selection, field, here)?
            .map(|on: TyId| Braces {
              on,
              events: false,
              ..inner
            })
        }
        SelectionKind::Spread => None,
        SelectionKind::Inline(None) => Some(inner),
        SelectionKind::Inline(Some(condition)) => self
          .condition(condition)?
          .map(|on: TyId| Braces { on, ..inner }),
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
    let Some(ty) = self.member_type(member, braces, def, selection.location)? else {
      return Ok(None);
    };
    self.builder.set_selected(id, Some(member), ty);
    self.arguments(id, selection, member, braces, def)?;
    self.below(selection, field, ty)
  }

  /// `__typename`: a `string`, which takes nothing and which nothing can be chosen from.
  fn typename(&mut self, id: SelectionId, selection: &Selected) -> Result<(), Stop> {
    if let Some(string) = self.string {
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

  /// The type of `member`, a field of `def` or an argument of one, under the type arguments of the
  /// type that `braces` choose from, one of `def`. `None`, or the unresolved type, when nothing is
  /// known of it: that is reported where it is written, and passed over at `at`.
  fn member_type(
    &mut self,
    member: MemberId,
    braces: Braces,
    def: DefId,
    at: Location,
  ) -> Result<Option<TyId>, Stop> {
    let written = self
      .builder
      .member_ty(member)
      .and_then(|ty: TypeExprId| self.builder.occurrence(ty)?.ty);
    let ty = match written {
      Some(ty) => self.under(ty, braces.on, def)?,
      None => None,
    };
    let shape = ty.and_then(|ty: TyId| self.builder.ty_shape(ty));
    if matches!(shape, None | Some(Shape::Unresolved)) {
      self.held_back.pass_over(at);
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

  /// Holds the arguments that the selection `id`, one in `braces`, writes against those that
  /// `member`, the field of `def` that it chooses, takes.
  fn arguments(
    &mut self,
    id: SelectionId,
    selection: &Selected,
    member: MemberId,
    braces: Braces,
    def: DefId,
  ) -> Result<(), Stop> {
    let supplied = self.supplied(id)?;
    let taken = self.taken(member)?;
    let given: BTreeSet<Sym> = supplied.iter().map(|given: &Supplied| given.name).collect();
    for one in &supplied {
      let argument = taken.get(&one.name).copied();
      if let Some(argument) = argument {
        self.builder.set_selection_argument(id, one.index, argument);
      }
      if let Some(before) = one.before {
        self.given_again(one.name, one.at, before);
      } else if argument.is_none() {
        self.no_argument(member, def, one, &taken, &given);
      }
    }
    for (name, argument) in taken {
      if !given.contains(&name)
        && !self.values.defaults.contains_key(&argument)
        && let Some(ty) = self.member_type(argument, braces, def, selection.location)?
        && self.builder.ty_non_null(ty)
      {
        self.missing(selection, member, def, argument, ty);
      }
    }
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
    let held = self.held(ty)?;
    // One that no field can have is refused by the rule on what a member is of: where the field is
    // declared or, where type arguments make it so, at the type that they are written in.
    let chosen = if !held.refused && self.fits(held.ty, Class::Output)? {
      self.chosen(held.ty)?
    } else {
      Chosen::Refused
    };
    match (chosen, selection.braces) {
      (Chosen::Something, Some(_)) => return Ok(Some(held.ty)),
      (Chosen::Something, None) => self.no_braces(selection, field, held)?,
      (Chosen::Nothing, Some(at)) => self.leaf_braces(field, ty, at),
      (Chosen::Nothing, None) => {}
      (Chosen::Neither | Chosen::Refused, _) => self.held_back.pass_over(selection.location),
    }
    Ok(None)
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
          _ if self.non_zero == Some(def) => {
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

  /// How the definition at hand names the first objects of `on`, a type of the interface or the
  /// union `def`, that have a field named `name`, at most `most` of them: only those that it can
  /// name, and that have no type parameters.
  fn having(&mut self, on: TyId, def: DefId, name: Sym, most: usize) -> Result<Vec<Named>, Stop> {
    let objects = if self.builder.def_kind(def) == Some(DefKind::Union) {
      self.members(on, def)?
    } else {
      self.objects_of(on)?
    };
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
  /// means it. It is found once for each module that asks, and paid for then.
  fn call(&mut self, def: DefId) -> Result<Option<Named>, Stop> {
    let Some(from) = self.builder.def_module(self.within) else {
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

  /// The objects without type parameters that `on`, a type of the union `def`, has for members of its
  /// own, each member paid for.
  fn members(&mut self, on: TyId, def: DefId) -> Result<Vec<DefId>, Stop> {
    let members: Vec<TypeExprId> = self
      .budget
      .each(self.builder.so_far().unions().members(def))
      .map(|member: Result<&OwnMember, Stop>| member.map(|member: &OwnMember| member.occurrence))
      .collect::<Result<_, Stop>>()?;
    let mut objects = Vec::new();
    for member in members {
      let written = self.builder.occurrence(member).and_then(|member| member.ty);
      let Some(written) = written else {
        continue;
      };
      if let Some(ty) = self.under(written, on, def)?
        && let Some(Shape::Named(object)) = self.builder.ty_shape(ty)
        && self.is_plain_object(object)
      {
        objects.push(object);
      }
    }
    objects.sort_unstable();
    objects.dedup();
    Ok(objects)
  }

  /// Whether `def` is an object without type parameters.
  fn is_plain_object(&self, def: DefId) -> bool {
    self.builder.def_kind(def) == Some(DefKind::Object) && self.builder.type_param_count(def) == 0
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

  /// The objects without type parameters that write the interface `on`, a closed type, among what
  /// they implement, each paid for.
  fn objects_of(&mut self, on: TyId) -> Result<Vec<DefId>, Stop> {
    let on = self.nullable(on)?;
    if self.objects.is_none() {
      let mut entries: Vec<(TypeExprId, DefId)> = Vec::new();
      for object in self.budget.each(self.builder.so_far().defs()) {
        let object = object?;
        if !self.is_plain_object(object) {
          continue;
        }
        for part in self.parts(object) {
          for entry in self.budget.each(part?.implements()) {
            entries.push((*entry?, object));
          }
        }
      }
      let mut objects: BTreeMap<TyId, Vec<DefId>> = BTreeMap::new();
      for (entry, object) in entries {
        let Some(written) = self.builder.occurrence(entry).and_then(|entry| entry.ty) else {
          continue;
        };
        let interface = self.nullable(written)?;
        let of = objects.entry(interface).or_default();
        if of.last() != Some(&object) {
          of.push(object);
        }
      }
      self.objects = Some(objects);
    }
    let objects = self.objects.as_ref().and_then(|objects| objects.get(&on));
    self
      .budget
      .each(objects.into_iter().flatten().copied())
      .collect()
  }
}

#[cfg(test)]
mod tests;
