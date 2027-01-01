//! What a document gives: the arguments of the fields it selects, and the variables in them.
//!
//! An argument's value is coerced against the type that the argument has where the field stands, as
//! any written value is. What does not fit has the codes that GraphQL's validator of documents has
//! for it, and what is refused of a value everywhere its own.
//!
//! # Variables
//!
//! A variable is one row, whatever it holds when the operation is asked. It stands where its type
//! fits the type expected, as GraphQL has it, over GraphQLx's types:
//!
//! - a list fits a list whose elements fit; and any other type fits itself alone: nothing is
//!   widened, and no lone value stands for a list. Two that differ in a `!` of a type argument which
//!   says nothing, by [`Shows`](crate::graphqlx::shows::Shows), are one type, as they are in
//!   GraphQL: with `input Filter<T> { value: T! }` a `Filter<Int!>` is a `Filter<Int>`;
//! - a type written with `!` fits both that type and the nullable one;
//! - a nullable one fits a non-null type where the variable has a default that is not `null`, or
//!   where the argument or the input field that it is given to has one. The one field of a OneOf
//!   input object is such a place, whatever its type says, since it takes no `null`.
//!
//! Which type a variable of a fragment has, only the operation that spreads the fragment knows: one
//! that the fragment does not declare is a row like any other, and what it has to fit is noted, for
//! the plan of the operations to judge. Nothing here says which member of a union it would be of,
//! so among a union's members each fits it.
//!
//! Each list and each type argument that is looked at to say whether a type fits is a step of
//! `Limits::max_value_steps`, paid before. A variable of the very type that is expected takes none.

use std::{collections::BTreeSet, format, string::String, vec::Vec};

use tokora::diagnostic::Location;

use crate::graphqlx::{
  code::validation,
  diagnostic::{Diagnostic, Excerpt},
  id::{DefId, MemberId, TyId, dense},
  model::{ModelBuilder, Shape, VariableRef},
  raw::{RawSelected, RawTree, RawVariable, Wanted},
  types::{Counter, Stop, shown},
};

use super::{
  Asks, Coercion, Ident, MemberIdent, Mode, Reading, SchemaCode, Site, Why,
  classify::{At, Class, Forbid, GivenField},
};

/// A variable whose type does not fit: [`Why::Variable`]'s payload.
#[derive(Clone, Copy)]
pub(super) struct Misfit {
  /// Its row of the variables.
  row: u32,
  /// The variable that it is.
  declared: MemberId,
  /// Whether its type would fit, were it not nullable.
  nullable: bool,
  /// What it has to fit.
  wanted: Wanted,
}

/// Whether a variable may stand where something is wanted.
#[derive(Clone, Copy)]
pub(crate) enum Allowed {
  /// Its type fits.
  Yes,
  /// Its type would fit, were it not nullable.
  NotNull,
  /// Its type does not fit.
  No,
}

/// Whether a variable of the type `own` may stand where `wanted` is wanted, `has_value` saying that
/// it has a default, and no `null`. `steps` pays for what is looked at of the two types, and `shows`
/// says whether the `!` of the argument for a definition's type parameter tells two types apart.
pub(crate) fn allowed(
  builder: &ModelBuilder,
  steps: &mut Counter,
  shows: impl FnMut(DefId, u32) -> bool,
  own: TyId,
  has_value: bool,
  wanted: &Wanted,
) -> Result<Allowed, Stop> {
  // Where it is nullable and may not be, all else of its type has to fit.
  let nullable = wanted.no_null(builder) && !builder.ty_non_null(own);
  Ok(if !fits(builder, steps, shows, own, wanted.ty)? {
    Allowed::No
  } else if !nullable || wanted.leans || has_value {
    Allowed::Yes
  } else {
    Allowed::NotNull
  })
}

/// Whether a value of `own` that is not null is always one of `wanted`.
fn fits(
  builder: &ModelBuilder,
  steps: &mut Counter,
  shows: impl FnMut(DefId, u32) -> bool,
  own: TyId,
  wanted: TyId,
) -> Result<bool, Stop> {
  let mut pay = |count: u32| steps.charge(count).then_some(()).ok_or(Stop::Steps);
  let (mut own, mut wanted) = (own, wanted);
  loop {
    if own == wanted {
      return Ok(true);
    }
    match (builder.ty_shape(own), builder.ty_shape(wanted)) {
      (Some(Shape::List(element)), Some(Shape::List(expected))) => {
        pay(1)?;
        if builder.ty_non_null(expected) && !builder.ty_non_null(element) {
          return Ok(false);
        }
        own = element;
        wanted = expected;
      }
      (Some(Shape::Named(one)), Some(Shape::Named(other))) if one == other => {
        return is_one(builder, pay, shows, own, wanted);
      }
      _ => return Ok(false),
    }
  }
}

/// Whether GraphQL has one type for `a` and `b`, types of one definition, a `!` of their own aside:
/// whether they differ in nothing but each `!` of a type argument of which `shows` says that it tells
/// no two types apart. `pay` is asked for the arguments of a type, and for what a list holds, before
/// they are looked at, and two types are compared once, however often they stand in `a` and `b`.
fn is_one(
  builder: &ModelBuilder,
  mut pay: impl FnMut(u32) -> Result<(), Stop>,
  mut shows: impl FnMut(DefId, u32) -> bool,
  a: TyId,
  b: TyId,
) -> Result<bool, Stop> {
  // Whether one of two has a `!` and the other has none.
  let otherwise = |a: TyId, b: TyId| builder.ty_non_null(a) != builder.ty_non_null(b);
  let mut seen: BTreeSet<(TyId, TyId)> = BTreeSet::new();
  let mut pending: Vec<(TyId, TyId)> = Vec::from([(a, b)]);
  while let Some((a, b)) = pending.pop() {
    if a == b || !seen.insert((a, b)) {
      continue;
    }
    match (builder.ty_shape(a), builder.ty_shape(b)) {
      (Some(Shape::List(a)), Some(Shape::List(b))) => {
        pay(1)?;
        if otherwise(a, b) {
          return Ok(false);
        }
        pending.push((a, b));
      }
      (Some(Shape::Named(def)), Some(Shape::Named(other))) if def == other => {
        let (args, others) = (builder.ty_args(a), builder.ty_args(b));
        pay(dense(args.len()))?;
        for (index, (&a, &b)) in (0..).zip(args.iter().zip(others)) {
          if otherwise(a, b) && shows(def, index) {
            return Ok(false);
          }
          pending.push((a, b));
        }
      }
      _ => return Ok(false),
    }
  }
  Ok(true)
}

impl Wanted {
  /// Whether no `null` may stand there.
  fn no_null(&self, builder: &ModelBuilder) -> bool {
    self.alone || builder.ty_non_null(self.ty)
  }

  /// The type as a message names it: with a `!` where no `null` may stand.
  pub(crate) fn shown(&self, builder: &ModelBuilder) -> String {
    let mut text = shown(builder, self.ty, false);
    if self.no_null(builder) {
      text.push('!');
    }
    text
  }
}

/// Where the value being made is given, when an argument is: what its root variable may lean on.
#[derive(Clone, Copy)]
pub(super) struct GivenTo {
  /// The argument.
  pub(super) argument: MemberId,
  /// The first node of the value.
  pub(super) root: u32,
}

impl Coercion<'_, '_, '_> {
  /// Makes the values of what the operation or the fragment `def` selects, a selection at a time:
  /// what its arguments are given, then its applications. Where nobody knows one of the values of
  /// `def`, that is noted: they are all behind the first `before` of the model, those of its
  /// directives and its variables among them.
  pub(super) fn selections(&mut self, def: DefId, before: u32) {
    let Some(index) = self.builder.executable_index(def) else {
      return;
    };
    let Some(executable) = self.builder.executable(index) else {
      return;
    };
    for selection in executable.selections {
      while let Some(given) = self
        .raw
        .selected
        .get(self.next_selected)
        .copied()
        .filter(|given: &RawSelected| given.selection == selection)
      {
        self.next_selected = self.next_selected.saturating_add(1);
        self.selected(given);
      }
      let count = self.builder.selection_applications(selection).len();
      for at in 0..count {
        if let Some(&application) = self.builder.selection_applications(selection).get(at) {
          self.application(application);
        }
      }
    }
    if self.builder.unresolved_behind(before) {
      self.held_back.note_unknown(def);
    }
  }

  /// Makes the value of `given`, when it is given to an argument that is there and whose type is
  /// known. Where none is made, that was said, or is somebody else's to say of the type.
  fn selected(&mut self, given: RawSelected) {
    let RawSelected {
      selection,
      index,
      tree,
    } = given;
    let Some((argument, ty, at)) = self.builder.selection_argument_type(selection, index) else {
      return;
    };
    let root = self
      .raw
      .trees
      .get(tree as usize)
      .map_or(0, |tree: &RawTree| tree.root);
    let reading = self.written_reading(tree, Some(ty));
    let required = self.builder.ty_non_null(ty) && !self.raw.defaults.contains_key(&argument);
    let value = if required && self.is_null(reading) == Some(true) {
      let code = SchemaCode {
        code: validation::REQUIRED_ARGUMENTS,
        label: "an argument is missing",
      };
      let of = String::new();
      self.null_for_required(Asks { of, at, code }, tree, Some(ty))
    } else {
      self.given_to = Some(GivenTo { argument, root });
      let value = self.value(reading, Mode::Written(Site::Selected), false);
      self.given_to = None;
      value
    };
    match value {
      Some(value) => self.builder.set_selection_value(selection, index, value),
      None => self.held_back.pass_over_value(at),
    }
  }

  /// What the variable `row` of the variables, the node of `at`, becomes against its type: its own
  /// row where it fits, and where it is one that its definition does not declare.
  pub(super) fn variable(&mut self, at: At, row: u32) -> Result<Class, Stop> {
    let Some(ty) = at.ty else {
      return Ok(Class::NoValue);
    };
    // Where no value is taken a rule says what is wrong with the type.
    if !self.takes_value(Some(ty), false)? {
      return Ok(Class::Refused);
    }
    let Some(RawVariable { declared, .. }) = self.raw.variables.get(row as usize).copied() else {
      return Ok(Class::Refused);
    };
    let Some(declared) = declared else {
      return Ok(Class::Variable(row));
    };
    let Some(own) = self.member_type(declared) else {
      return Ok(Class::Refused);
    };
    if !self.takes_value(Some(own), false)? {
      return Ok(Class::Refused);
    }
    let wanted = self.wanted(at, ty);
    let has_value = self.has_value(declared);
    // What the meter leaves unpaid for is always made.
    let mut free = Counter::new(u32::MAX);
    let steps = if self.metered {
      &mut self.values
    } else {
      &mut free
    };
    let (builder, types, non_zero) = (&*self.builder, &mut *self.types, self.keys.non_zero);
    let shows = |def: DefId, index: u32| types.shows(builder, non_zero).shows(def, index);
    match allowed(builder, steps, shows, own, has_value, &wanted)? {
      Allowed::Yes => Ok(Class::Variable(row)),
      answer => Ok(Class::Unfit(Why::Variable(Misfit {
        row,
        declared,
        nullable: matches!(answer, Allowed::NotNull),
        wanted,
      }))),
    }
  }

  /// What a variable at `at`, of the type `ty` there, has to fit.
  fn wanted(&self, at: At, ty: TyId) -> Wanted {
    let (given, alone) = match at.forbid {
      Forbid::Field(GivenField { field, alone, .. }) => (Some(field), alone),
      Forbid::Nothing | Forbid::NonNull => {
        let given = self.given_to.filter(|to: &GivenTo| to.root == at.node);
        (given.map(|to: GivenTo| to.argument), false)
      }
    };
    Wanted {
      ty,
      leans: given.is_some_and(|given: MemberId| self.raw.defaults.contains_key(&given)),
      alone,
    }
  }

  /// Notes what the variable `row` of the variables, the node of `at`, has to fit, when the
  /// definition that writes it does not declare it.
  pub(super) fn note_wanted(&mut self, at: At, row: u32) {
    let Some(ty) = at.ty else {
      return;
    };
    let wanted = self.wanted(at, ty);
    if let Some(variable) = self.raw.variables.get_mut(row as usize)
      && variable.declared.is_none()
    {
      variable.wanted = Some(wanted);
    }
  }

  /// Whether the variable `declared` has a default, and no `null`: found once, however often it is
  /// used.
  fn has_value(&mut self, declared: MemberId) -> bool {
    let Some(&tree) = self.raw.defaults.get(&declared) else {
      return false;
    };
    if let Some(&known) = self.has_value.get(&declared) {
      return known;
    }
    let ty = self.member_type(declared);
    let reading = self.written_reading(tree, ty);
    let has_value = self.is_null(reading) == Some(false);
    self.has_value.insert(declared, has_value);
    has_value
  }

  /// Whether what `reading` reads is `null`, itself or as a constant: `None` where that cannot be
  /// told.
  pub(super) fn is_null(&mut self, reading: Reading) -> Option<bool> {
    let tree = self.raw_tree(reading.read())?;
    let root = At {
      node: tree.root,
      read: reading.read(),
      ty: reading.ty(),
      forbid: Forbid::Nothing,
      headed: false,
      trial: false,
      opens: false,
    };
    self.reads_as_null(root).ok()
  }

  /// What tells the variable `row` of the variables from another: its name, which is one of the
  /// operation that the request asks.
  pub(super) fn variable_ident(&self, row: u32) -> Option<MemberIdent> {
    let variable = self.raw.variables.get(row as usize)?;
    Some(MemberIdent::of(Ident::Variable(variable.name)))
  }

  /// What the variable `row` of the variables is, in the model.
  pub(super) fn variable_ref(&self, row: u32) -> Option<VariableRef> {
    let variable = self.raw.variables.get(row as usize)?;
    Some(VariableRef {
      name: variable.name,
      declared: variable.declared,
    })
  }

  /// Reports that the variable `misfit` says does not fit where it is written, at `at`.
  pub(super) fn report_misfit(&mut self, at: Location, misfit: Misfit) {
    let Misfit {
      row,
      declared,
      nullable,
      wanted,
    } = misfit;
    let (Some(variable), Some(own)) = (
      self.raw.variables.get(row as usize),
      self.member_type(declared),
    ) else {
      return;
    };
    let words = Words::of(self.builder, own, &wanted);
    let name = Excerpt(self.builder.spelling(variable.name));
    let said = words.said(&format!("`${name}`"), nullable);
    let mut report = Diagnostic::builder(validation::ALL_VARIABLE_USAGES_ARE_ALLOWED, at)
      .message(said.message)
      .primary_label(said.label);
    if let Some(declared) = self.builder.member_location(declared) {
      report = report.label(declared, said.declared);
    }
    self.reporter.report(report.help(said.help).build());
  }
}

/// The types of a variable that does not fit, as a report names them.
pub(crate) struct Words {
  /// Its own.
  own: String,
  /// The one that is wanted.
  wanted: String,
  /// Whether it is the one field of a OneOf input object that takes no `null`.
  alone: bool,
}

/// What a report says of one.
pub(crate) struct Said {
  /// The message.
  pub(crate) message: String,
  /// The label where it is used.
  pub(crate) label: String,
  /// The label where it is declared.
  pub(crate) declared: String,
  /// The help.
  pub(crate) help: &'static str,
}

impl Words {
  /// Of a variable of the type `own` where `wanted` is wanted.
  pub(crate) fn of(builder: &ModelBuilder, own: TyId, wanted: &Wanted) -> Self {
    Self {
      own: shown(builder, own, true),
      wanted: wanted.shown(builder),
      alone: wanted.alone,
    }
  }

  /// What is said of a variable, which a message calls `called`: that it may be null, where it
  /// would fit but for that, as `nullable` says, or that its type is another.
  pub(crate) fn said(&self, called: &str, nullable: bool) -> Said {
    let Self { own, wanted, alone } = self;
    let message = if !nullable {
      format!("{called} is of the type `{own}`, and `{wanted}` is wanted")
    } else if *alone {
      format!("{called} may be null, and the one field of a OneOf input object takes no null")
    } else {
      format!("{called} may be null, and `{wanted}` takes no null")
    };
    let help = if nullable {
      "declare it with a `!`, or with a default that is not `null`"
    } else {
      "give what is of that type, or declare the variable of it"
    };
    Said {
      message,
      label: format!("`{wanted}` is wanted here"),
      declared: format!("declared as `{own}`"),
      help,
    }
  }
}
