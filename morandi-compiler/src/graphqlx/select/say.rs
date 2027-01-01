//! What the phase of the selections says of a mistake: the type under the name that the schema has
//! for it, with its arguments, `Page<Product>`; what was declared elsewhere as a label there; and
//! as a help what to write. **A help proposes only what would be right where it is said:** a type
//! that the definition at hand can name, and an argument that is not given already.

use std::{
  collections::{BTreeMap, BTreeSet},
  format,
  string::String,
  vec,
  vec::Vec,
};

use tokora::diagnostic::Location;

use crate::graphqlx::{
  code::{DiagnosticKind, validation},
  coerce::{Allowed, Words},
  diagnostic::{Diagnostic, Excerpt, Message, Reporter, generic_root},
  id::{ApplicationId, DefId, MemberId, SelectionId, Sym, TyId, TypeExprId, dense},
  model::{
    AliasTypeExpr, Collection, DefKind, Model, ModelBuilder, NamedTypeExpr, RootOperation,
    Selected, SelectedField, SelectionKind, Shape, TypeExprKind, Written,
  },
  raw::{RawTree, RawVariable, Wanted},
  resolve,
  rules::has_schema,
  types::{Limit, Spent, Stop, shown, shown_by, unions::Flattened},
};

use super::{
  Around, Braces, Condition, Edge, Held, HeldBack, Named, Select, Supplied, plan::Conflict,
  spelling::Spelling,
};

/// How many fields of a type a help lists.
pub(super) const FIELDS_SHOWN: usize = 6;

/// How many types a help names, when more than that would do.
const TYPES_SHOWN: usize = 2;

/// How many arguments of a field a message writes.
const ARGUMENTS_SHOWN: usize = 4;

/// How many fragments between a message names.
const FRAGMENTS_SHOWN: usize = 4;

/// Which objects have a field that the type at hand has not.
struct Having {
  /// What a help says of them.
  help: String,
  /// The names in it.
  names: Vec<String>,
}

impl Select<'_, '_, '_, '_> {
  /// The operation `def` asks a root that the schema has not.
  pub(super) fn no_root(&mut self, def: DefId, operation: RootOperation) {
    let builder = &*self.builder;
    let keyword = operation.as_str();
    // An extension adds to a schema that there is, and a definition names a query root, unless an
    // extension does already.
    let sources = self.sources;
    let extends = *self
      .extends
      .get_or_insert_with(|| has_schema(builder.so_far(), sources));
    let item = if extends {
      "extend schema {"
    } else if builder.schema_root(RootOperation::Query).is_some() {
      "schema {"
    } else {
      "schema { query: .."
    };
    self.reporter.report(
      Diagnostic::builder(
        validation::OPERATION_TYPE_EXISTENCE,
        builder.def_location(def),
      )
      .message(format!(
        "`{}` is a {keyword}, and the schema has no {keyword} root",
        Excerpt(builder.def_name(def))
      ))
      .primary_label("the schema has no such root")
      .help(format!(
        "name the object that is its root, `{item} {keyword}: .. }}`"
      ))
      .build(),
    );
  }

  /// The schema has `def` as a root by its name alone, and `def` has type parameters.
  pub(super) fn generic_root(&mut self, def: DefId) {
    if !self.generic_roots.insert(def) {
      return;
    }
    let kind = DiagnosticKind::GenericArity;
    let Message { text, help } = generic_root(self.builder.def_name(def));
    self.reporter.report(
      Diagnostic::builder(kind.code(), self.builder.def_location(def))
        .severity(kind.severity())
        .message(text)
        .primary_label(kind.title())
        .help(help)
        .build(),
    );
  }

  /// A fragment is on `ty`, named at `at`, and nothing can be chosen from its values: a union is one
  /// of what is given.
  pub(super) fn not_composite(&self, at: Location, ty: TyId) -> Diagnostic {
    let builder = &*self.builder;
    let union = match builder.ty_shape(ty) {
      Some(Shape::Named(def)) => builder.def_kind(def) == Some(DefKind::Union),
      _ => false,
    };
    let (why, label) = if union {
      ("no answer has one", "a union of what is given")
    } else {
      (
        "nothing can be chosen from its values",
        "no object, no interface and no union",
      )
    };
    no_condition(at, &shown(builder, ty, false), why, label)
  }

  /// A fragment is on `ty`, named at `at`, a union that is of what is given and of what is answered.
  pub(super) fn of_neither(&self, at: Location, ty: TyId) -> Diagnostic {
    no_condition(
      at,
      &shown(self.builder, ty, false),
      "no answer has one",
      "a union of what is given and of what is answered",
    )
  }

  /// A fragment is on what `written`, at `at`, names: `ty`, a list, a set or a map of objects. A
  /// union can hold such a member, and no form asks for it yet.
  pub(super) fn not_asked_yet(&self, at: Location, written: TypeExprId, ty: TyId) -> Diagnostic {
    let builder = &*self.builder;
    let collection = match builder.ty_shape(ty) {
      Some(Shape::Named(def)) => builder.def_collection(def),
      _ => None,
    };
    let (label, what) = match collection {
      Some(Collection::Map) => ("a map of objects", "map"),
      Some(Collection::Set) => ("a set of objects", "set"),
      _ => ("a list of objects", "list"),
    };
    let name = as_written(builder, written, ty);
    let ty = shown(builder, ty, false);
    let names = if name == ty {
      format!("`{name}`")
    } else {
      format!("`{name}`, which is `{ty}`")
    };
    Diagnostic::builder(validation::FRAGMENTS_ON_COMPOSITE_TYPES, at)
      .message(format!(
        "a fragment cannot be on {names}: a member of a union that is no object cannot be asked \
         for yet"
      ))
      .primary_label(label)
      .help(format!(
        "leave it out, or let the union hold an object with a field for the {what}"
      ))
      .build()
  }

  /// The field `field` is `__schema` or `__type`.
  pub(super) fn asks_the_schema(&mut self, selection: &Selected, field: SelectedField) {
    self.reporter.report(
      Diagnostic::builder(validation::NO_SCHEMA_INTROSPECTION, selection.location)
        .message(format!(
          "`{}` asks for the schema, which a program has already",
          Excerpt(self.builder.spelling(field.name()))
        ))
        .primary_label("no field of a document")
        .help("a tool that explores a server asks this by itself: leave it out here")
        .build(),
    );
  }

  /// `__typename` is given the argument `name`, at `at`.
  pub(super) fn typename_takes_none(&mut self, name: Sym, at: Location) {
    self.reporter.report(
      Diagnostic::builder(validation::ARGUMENT_NAMES, at)
        .message(format!(
          "`__typename` takes no argument `{}`",
          Excerpt(self.builder.spelling(name))
        ))
        .primary_label("no such argument")
        .build(),
    );
  }

  /// `__typename` has braces, at `at`.
  pub(super) fn typename_has_none(&mut self, at: Location) {
    self.reporter.report(
      Diagnostic::builder(validation::LEAF_FIELD_SELECTIONS, at)
        .message("`__typename` is a name, and nothing can be chosen from it")
        .primary_label("nothing to choose")
        .help("remove the braces")
        .build(),
    );
  }

  /// The type that `braces` choose from, one of `def`, has no field `field`.
  pub(super) fn no_field(
    &mut self,
    selection: &Selected,
    field: SelectedField,
    braces: Braces,
    def: DefId,
  ) -> Result<(), Stop> {
    let kind = self.builder.def_kind(def);
    let mut on = shown(self.builder, braces.on, false);
    let help = match kind {
      Some(DefKind::Interface | DefKind::Union) => self.chosen_below(braces.on, field)?,
      _ => None,
    };
    let help = match help {
      Some(Having { help, names }) => {
        // Another type of the same name has one: each goes by its path then.
        if names.contains(&on) {
          on = self.by_path(braces.on, false)?;
        }
        Some(help)
      }
      None => match self.near_field(field, braces, def) {
        Some(near) => Some(near),
        None if kind == Some(DefKind::Union) => self.of_members(braces.on)?.map(String::from),
        None => None,
      },
    };
    let mut report = Diagnostic::builder(validation::FIELD_SELECTIONS, selection.location)
      .message(format!(
        "`{on}` has no field `{}`",
        Excerpt(self.builder.spelling(field.name()))
      ))
      .primary_label("no such field");
    if let Some(help) = help {
      report = report.help(help);
    }
    self.reporter.report(report.build());
    Ok(())
  }

  /// Which objects of `on`, an interface or a union, have the field `field`, as a help says it:
  /// `None` where the definition at hand can name none that has one.
  fn chosen_below(&mut self, on: TyId, field: SelectedField) -> Result<Option<Having>, Stop> {
    let having = self.having(on, field.name(), TYPES_SHOWN.saturating_add(1))?;
    let builder = &*self.builder;
    let name = |named: &Named| match &named.path {
      Some(path) => path.clone(),
      None => format!("{}", Excerpt(builder.def_name(named.def))),
    };
    let have = match &having[..] {
      [] => return Ok(None),
      [first] => format!("`{}` has one", name(first)),
      [first, second] => format!("`{}` and `{}` have one", name(first), name(second)),
      [first, second, ..] => format!("`{}`, `{}` and others have one", name(first), name(second)),
    };
    // One whose path is too long to be written stands in a module that is not this one.
    let path = having.iter().find_map(|named: &Named| named.path.as_ref());
    let help = match path {
      Some(path) => format!("{have}: choose it in `... on {path} {{ .. }}`"),
      None => format!("{have}: choose it in an inline fragment on that type"),
    };
    let names = having.iter().take(TYPES_SHOWN).map(name).collect();
    Ok(Some(Having { help, names }))
  }

  /// The field of `def` whose name is nearest to `field`'s, as a help says it.
  fn near_field(&self, field: SelectedField, braces: Braces, def: DefId) -> Option<String> {
    let builder = &*self.builder;
    // What a subscription's root answers is one event, and `__typename` is none; and it is a
    // `string`, which a package of the lowest tier has not.
    let typename = self
      .keys
      .string
      .is_some_and(|string: DefId| self.may_name(string));
    let typename = (typename && !braces.events).then_some(&b"__typename"[..]);
    let mut candidates = self
      .fields
      .get(&def)
      .into_iter()
      .flat_map(|fields| fields.by_name.keys())
      .map(|&name: &Sym| builder.spelling(name))
      .chain(typename);
    self
      .scopes
      .nearest(builder.spelling(field.name()), &mut candidates)
      .map(|near: &[u8]| format!("did you mean `{}`?", Excerpt(near)))
  }

  /// What can be chosen from `on`, a union, in place of a field that it has not, as a help says it.
  fn of_members(&mut self, on: TyId) -> Result<Option<&'static str>, Stop> {
    let on = self.nullable(on)?;
    let flat = self
      .types
      .flat(self.builder, self.budget.steps(), Flattened::Ty(on))?;
    let (mut fields, mut others) = (false, false);
    for member in self.budget.each(self.types.flat_members(flat)) {
      let kind = match self.builder.ty_shape(member?.ty) {
        Some(Shape::Named(def)) => self.builder.def_kind(def),
        _ => None,
      };
      match kind {
        Some(DefKind::Object | DefKind::Interface | DefKind::Union) => fields = true,
        _ => others = true,
      }
    }
    Ok(match (fields, others) {
      (true, false) => {
        Some("a union has no field of its own: choose from its members, each in an inline fragment")
      }
      (true, true) => Some(
        "a union has no field of its own: choose from its members that are objects, each in an \
         inline fragment",
      ),
      (false, true) => Some(
        "a union has no field of its own, and no member of this one is an object: none can be \
         asked for yet",
      ),
      // One on a circle, or with no member: refused where it is declared.
      (false, false) => None,
    })
  }

  /// The types `one` and `other` as a message names them beside each other, each with its own `!`
  /// where `whole` asks for it: by their names, or by their paths where those read alike.
  fn beside(&mut self, one: TyId, other: TyId, whole: bool) -> Result<(String, String), Stop> {
    let (here, there) = (
      shown(self.builder, one, whole),
      shown(self.builder, other, whole),
    );
    if here != there {
      return Ok((here, there));
    }
    Ok((self.by_path(one, whole)?, self.by_path(other, whole)?))
  }

  /// `ty` as a message names it beside another type of the same name, with its own `!` where `whole`
  /// asks for it: each definition in it by the path that means it where the definition at hand
  /// stands, or else by where it stands itself.
  fn by_path(&mut self, ty: TyId, whole: bool) -> Result<String, Stop> {
    self
      .by_path_within(self.within, ty, whole)
      .map(|(path, _): (String, bool)| path)
  }

  /// `ty`, with its own `!` where `whole` asks for it, and with each definition in it by the path
  /// that means it where the definition `within` stands, or else by where it stands itself; and
  /// whether it can be written so there: each has such a path, and nothing of the type is cut off.
  fn by_path_within(
    &mut self,
    within: DefId,
    ty: TyId,
    whole: bool,
  ) -> Result<(String, bool), Stop> {
    let mut defs: BTreeSet<DefId> = BTreeSet::new();
    shown_by(self.builder, ty, whole, |def: DefId| {
      defs.insert(def);
      String::new()
    });
    let mut paths: BTreeMap<DefId, String> = BTreeMap::new();
    let mut all = true;
    for def in defs {
      let called = self.call_within(within, def)?;
      let path = match called.and_then(|named: Named| named.path) {
        Some(path) => path,
        None => {
          all = false;
          self.place(def)?
        }
      };
      paths.insert(def, path);
    }
    let (path, uncut) = shown_by(self.builder, ty, whole, |def: DefId| {
      paths.get(&def).cloned().unwrap_or_default()
    });
    Ok((path, all && uncut))
  }

  /// Where `def` stands, as a message names it that can write no path of it: found once, and paid for
  /// then.
  fn place(&mut self, def: DefId) -> Result<String, Stop> {
    if let Some(place) = self.places.get(&def) {
      return Ok(place.clone());
    }
    self
      .budget
      .pay_for(self.scopes.path_steps(self.builder, def))?;
    let place = self.scopes.place(self.builder, def);
    self.places.insert(def, place.clone());
    Ok(place)
  }

  /// No object is both of `on`, the type that `selection`, an inline fragment or the spread of
  /// `fragment`, stands on, and of `ty`, the type that it is on. Where `spelling` says so the two are
  /// told apart by how they are written, and may be one in a schema: that is said as it is.
  pub(super) fn never(
    &mut self,
    selection: &Selected,
    on: TyId,
    ty: TyId,
    fragment: Option<DefId>,
    spelling: Option<Spelling>,
  ) -> Result<(), Stop> {
    let (here, there) = self.beside(on, ty, false)?;
    let instead = match spelling.and_then(|spelling: Spelling| spelling.instead) {
      // It is written where the type is: in the braces at hand, or where the fragment stands.
      Some(instead) => {
        let within = fragment.unwrap_or(self.within);
        let (path, written) = self.by_path_within(within, instead, false)?;
        written.then_some(path)
      }
      None => None,
    };
    let builder = &*self.builder;
    let name = fragment.map(|fragment: DefId| Excerpt(builder.def_name(fragment)));
    let never = if self.object(on).is_some() {
      format!("a `{here}` is never a `{there}`")
    } else {
      format!("no type is both a `{here}` and a `{there}`")
    };
    let (why, label, help) = match (spelling, instead) {
      (None, _) => (
        if fragment.is_some() {
          ""
        } else {
          ", so this chooses nothing"
        },
        "no value here is of this type",
        format!("choose from `{here}` here, or stand it where a `{there}` can be"),
      ),
      (Some(_), instead) => (
        " as they are written: the `!` of a type argument alone tells them apart",
        "another `!` in a type argument",
        match (instead, &name) {
          (Some(instead), Some(name)) => format!("write `{instead}` as the type of `{name}`"),
          (Some(instead), None) => format!("write `{instead}`"),
          (None, _) => {
            String::from("write the type argument with its `!` in both types, or in neither")
          }
        },
      ),
    };
    let mut report =
      Diagnostic::builder(validation::FRAGMENT_SPREAD_IS_POSSIBLE, selection.location)
        .primary_label(label)
        .help(help);
    report = match name {
      Some(name) => report.message(format!("`{name}` is on `{there}`, and {never}{why}")),
      None => report.message(format!("{never}{why}")),
    };
    let condition = fragment
      .and_then(|fragment: DefId| builder.def_condition(fragment))
      .and_then(|condition| builder.occurrence(condition));
    if let Some(condition) = condition {
      report = report.label(condition.location, "the fragment is on this type");
    }
    self.reporter.report(report.build());
    Ok(())
  }

  /// The fragment that writes the first spread of `way` spreads itself: each spread names the
  /// fragment that writes the next, and the last the first.
  pub(super) fn spreads_itself(&mut self, way: &[Edge]) {
    let builder = &*self.builder;
    let at = |edge: &Edge| {
      builder
        .selected_at(edge.at)
        .map(|selection: Selected| selection.location)
    };
    let name = |index: u32| {
      let of = builder.executable(index as usize);
      Excerpt(of.map_or(&b""[..], |of| builder.def_name(of.def)))
    };
    let [first, rest @ ..] = way else {
      return;
    };
    let Some(place) = at(first) else {
      return;
    };
    let mut message = format!("the fragment `{}` spreads itself", name(first.from));
    let mut between = rest.iter().map(|edge: &Edge| name(edge.from));
    if let Some(one) = between.next() {
      message.push_str(&format!(", by way of `{one}`"));
      for one in between.by_ref().take(FRAGMENTS_SHOWN - 1) {
        message.push_str(&format!(", `{one}`"));
      }
      let more = between.count();
      if more > 0 {
        message.push_str(&format!(" and {more} more"));
      }
    }
    let mut report = Diagnostic::builder(validation::FRAGMENT_SPREADS_MUST_NOT_FORM_CYCLES, place)
      .message(message)
      .primary_label("this comes back to the fragment");
    if let Some(last) = rest.last()
      && let Some(at) = at(last)
    {
      report = report.label(at, "by this spread");
    }
    self.reporter.report(
      report
        .help("an answer has an end: write the fields out as deep as they are wanted")
        .build(),
    );
  }

  /// `member`, a field of `def` that takes the arguments `taken`, does not take `one`. The selection
  /// gives the arguments `given`.
  pub(super) fn no_argument(
    &mut self,
    member: MemberId,
    def: DefId,
    one: &Supplied,
    taken: &BTreeMap<Sym, MemberId>,
    given: &BTreeSet<Sym>,
  ) {
    let builder = &*self.builder;
    let written = builder.spelling(one.name);
    let mut candidates = taken.keys().map(|name: &Sym| {
      if given.contains(name) {
        resolve::GIVEN
      } else {
        builder.spelling(*name)
      }
    });
    let near = self.scopes.nearest(written, &mut candidates);
    let mut report = Diagnostic::builder(validation::ARGUMENT_NAMES, one.at)
      .message(format!(
        "{} takes no argument `{}`",
        path(builder, member, def),
        Excerpt(written)
      ))
      .primary_label("no such argument");
    if let Some(at) = builder.member_location(member) {
      report = report.label(at, "the field is defined here");
    }
    if let Some(near) = near {
      report = report.help(format!("did you mean `{}`?", Excerpt(near)));
    }
    self.reporter.report(report.build());
  }

  /// The argument `name` is given at `at`, and was at `first`.
  pub(super) fn given_again(&mut self, name: Sym, at: Location, first: Location) {
    self.reporter.report(
      Diagnostic::builder(validation::ARGUMENT_UNIQUENESS, at)
        .message(format!(
          "`{}` is given twice",
          Excerpt(self.builder.spelling(name))
        ))
        .primary_label("given again")
        .label(first, "given here first")
        .help("give it once")
        .build(),
    );
  }

  /// `member`, a field of `def`, needs `argument`, of the type `ty`, and `selection` does not give
  /// it.
  pub(super) fn missing(
    &mut self,
    selection: &Selected,
    member: MemberId,
    def: DefId,
    argument: MemberId,
    ty: TyId,
  ) {
    let builder = &*self.builder;
    let Some(name) = builder.member_name(argument) else {
      return;
    };
    let name = Excerpt(builder.spelling(name));
    let mut report = Diagnostic::builder(validation::REQUIRED_ARGUMENTS, selection.location)
      .message(format!(
        "{} needs `{name}: {}`",
        path(builder, member, def),
        shown(builder, ty, true)
      ))
      .primary_label("an argument is missing");
    if let Some(at) = builder.member_location(argument) {
      report = report.label(at, "it is declared here");
    }
    self.reporter.report(
      report
        .help(format!("give it here, `{name}: ..`: a value or a variable"))
        .build(),
    );
  }

  /// The field `field` has no braces, and something is to be chosen from `held`.
  pub(super) fn no_braces(
    &mut self,
    selection: &Selected,
    field: SelectedField,
    held: Held,
  ) -> Result<(), Stop> {
    let fields = match self.builder.ty_shape(held.ty) {
      Some(Shape::Named(def)) => self.listed(def)?,
      _ => None,
    };
    let builder = &*self.builder;
    let name = Excerpt(builder.spelling(field.name()));
    let ty = shown(builder, held.ty, false);
    let what = match held.around {
      Around::Nothing => format!("`{name}` is of the type `{ty}`, and nothing says what of it"),
      Around::Several => format!("`{name}` is a list of `{ty}`, and nothing says what of each"),
      Around::Map => format!("`{name}` is a map of `{ty}`, and nothing says what of each"),
    };
    let mut help = String::from("write it in braces, `{ .. }`");
    if let Some(fields) = fields {
      help.push_str(&fields);
    }
    if held.around == Around::Map {
      help.push_str("; the key comes by itself");
    }
    self.reporter.report(
      Diagnostic::builder(validation::LEAF_FIELD_SELECTIONS, selection.location)
        .message(format!("{what} is wanted"))
        .primary_label("braces are missing")
        .help(help)
        .build(),
    );
    Ok(())
  }

  /// The fields of `def`, as a help lists them: `None` for one that has none of its own.
  fn listed(&mut self, def: DefId) -> Result<Option<String>, Stop> {
    let first = self.fields_of(def)?.first.clone();
    let fields: Vec<String> = first
      .into_iter()
      .map(|name: Sym| format!("`{}`", Excerpt(self.builder.spelling(name))))
      .collect();
    Ok(match &fields[..] {
      [] => None,
      [one] => Some(format!(". Its field is {one}")),
      [first @ .., last] if first.len() < FIELDS_SHOWN => {
        Some(format!(". Its fields are {} and {last}", first.join(", ")))
      }
      [first @ .., _] => Some(format!(". Among its fields are {}", first.join(", "))),
    })
  }

  /// The field `field`, whose value is of `ty`, has braces, at `at`, and nothing can be chosen.
  pub(super) fn leaf_braces(&mut self, field: SelectedField, ty: TyId, at: Location) {
    let builder = &*self.builder;
    self.reporter.report(
      Diagnostic::builder(validation::LEAF_FIELD_SELECTIONS, at)
        .message(format!(
          "`{}` is of the type `{}`, and nothing can be chosen from it",
          Excerpt(builder.spelling(field.name())),
          shown(builder, ty, true)
        ))
        .primary_label("nothing to choose")
        .help("remove the braces: the value comes whole")
        .build(),
    );
  }

  /// Two fields of one key cannot be one, as `conflict` says.
  pub(super) fn two_answers(&mut self, conflict: Conflict) -> Result<(), Stop> {
    let Conflict {
      here: at,
      there: other_at,
      shapes,
    } = conflict;
    let model = self.builder.so_far();
    let (own, its) = (model.selection(at).kind(), model.selection(other_at).kind());
    let (SelectionKind::Field(own), SelectionKind::Field(its)) = (own, its) else {
      return Ok(());
    };
    let (one, two) = if shapes {
      self.beside(own.ty(), its.ty(), true)?
    } else {
      (self.asked(at, own), self.asked(other_at, its))
    };
    let model = self.builder.so_far();
    let (here, there) = (model.selection(at), model.selection(other_at));
    let key = Excerpt(self.builder.spelling(own.key()));
    let by = if there.owner() == here.owner() {
      String::new()
    } else {
      format!(
        ", by `...{}`",
        Excerpt(self.builder.def_name(there.owner()))
      )
    };
    // Two can read alike all the same: what differs is cut off, or is a constant's value.
    let (message, label, other) = match (shapes, one == two) {
      (true, false) => (
        format!("`{key}` would be of two types here: `{one}` and `{two}`"),
        format!("of the type `{one}`"),
        format!("and of the type `{two}`{by}"),
      ),
      (true, true) => (
        format!("`{key}` would be of two types here, both called `{one}`"),
        format!("of the type `{one}`"),
        format!("and of another type `{two}`{by}"),
      ),
      (false, false) => (
        format!("`{key}` would have two answers here: `{one}` and `{two}`"),
        format!("asked as `{one}`"),
        format!("and as `{two}`{by}"),
      ),
      (false, true) => (
        format!("`{key}` would have two answers here: `{one}` is given two values"),
        format!("asked as `{one}`"),
        format!("and as `{two}` with another value{by}"),
      ),
    };
    self.reporter.report(
      Diagnostic::builder(validation::FIELD_SELECTION_MERGING, here.location())
        .message(message)
        .primary_label(label)
        .label(there.location(), other)
        .help("give one of them another name, before a `:`")
        .build(),
    );
    Ok(())
  }

  /// The field `field`, which the selection `id` is, with its arguments as they are written.
  fn asked(&self, id: SelectionId, field: SelectedField) -> String {
    let selection = self.builder.so_far().selection(id);
    let mut out = format!("{}", Excerpt(self.builder.spelling(field.name())));
    let count = selection.arguments().len();
    if count == 0 {
      return out;
    }
    out.push('(');
    for (index, argument) in selection.arguments().enumerate() {
      if index == ARGUMENTS_SHOWN {
        out.push_str(", ..");
        break;
      }
      if index > 0 {
        out.push_str(", ");
      }
      let tree = self.values.given(id, dense(index));
      let written = tree
        .and_then(|tree: &RawTree| {
          let node = self.values.nodes.get(tree.root as usize)?;
          Some(self.values.text(tree.source, node.span))
        })
        .unwrap_or_default();
      out.push_str(&format!(
        "{}: {}",
        Excerpt(self.builder.spelling(argument.sym())),
        Excerpt(written)
      ));
    }
    out.push(')');
    out
  }

  /// The subscription `def` has not one field at its root, but `count`, or `__typename` alone:
  /// `over` is one too many.
  pub(super) fn not_one(&mut self, def: DefId, over: Option<SelectionId>, count: usize) {
    let builder = &*self.builder;
    let at = match over {
      Some(field) => builder.so_far().selection(field).location(),
      None => builder.def_location(def),
    };
    let name = Excerpt(builder.def_name(def));
    let (asks, help) = match count {
      0 => (
        String::from("no field of the root, and each event answers one"),
        "ask a field of the subscription root",
      ),
      1 => (
        String::from("no field that an event answers"),
        "ask a field of the subscription root: `__typename` is the same in each event",
      ),
      _ => (
        format!("{count} fields of the root, and each event answers one"),
        "write a subscription for each",
      ),
    };
    self.reporter.report(
      Diagnostic::builder(validation::SINGLE_ROOT_FIELD, at)
        .message(format!("the subscription `{name}` asks {asks}"))
        .primary_label("one field is asked at a subscription's root")
        .help(help)
        .build(),
    );
  }

  /// The `@skip` or `@include` that `application` is stands at the root of the subscription `def`.
  pub(super) fn under_condition(&mut self, def: DefId, application: ApplicationId) {
    let application = self.builder.so_far().application(application);
    let message = format!(
      "a condition stands at the root of the subscription `{}`",
      Excerpt(self.builder.def_name(def))
    );
    let at = application.location();
    self.reporter.report(
      Diagnostic::builder(validation::SINGLE_ROOT_FIELD, at)
        .message(message)
        .primary_label("the field that events answer is settled before a variable has a value")
        .help("take it out: whoever subscribes chooses which subscription to ask")
        .build(),
    );
  }

  /// The operation `def` does not declare `variable`, which it uses, or a fragment that it reaches.
  pub(super) fn not_declared(&mut self, def: DefId, variable: &RawVariable) {
    let builder = &*self.builder;
    let name = Excerpt(builder.spelling(variable.name));
    let operation = Excerpt(builder.def_name(def));
    let mut report = Diagnostic::builder(validation::ALL_VARIABLE_USES_DEFINED, variable.at)
      .primary_label("not declared");
    report = if variable.def == def {
      report.message(format!("`{operation}` declares no variable `${name}`"))
    } else {
      report
        .message(format!(
          "`{}` uses `${name}`, and `{operation}`, which spreads it, declares no such variable",
          Excerpt(builder.def_name(variable.def))
        ))
        .label(builder.def_location(def), "this operation spreads it")
    };
    let help = match variable.wanted {
      Some(wanted) => format!(
        "declare it at the operation: `{}` is wanted here",
        wanted.shown(builder)
      ),
      None => String::from("declare it at the operation"),
    };
    self.reporter.report(report.help(help).build());
  }

  /// A fragment of a library uses `variable`, which nothing there declares.
  pub(super) fn of_nobody(&mut self, variable: &RawVariable) {
    let builder = &*self.builder;
    self.reporter.report(
      Diagnostic::builder(validation::ALL_VARIABLE_USES_DEFINED, variable.at)
        .message(format!(
          "`{}`, a fragment of a library, takes `${}` from whichever operation spreads it",
          Excerpt(builder.def_name(variable.def)),
          Excerpt(builder.spelling(variable.name))
        ))
        .primary_label("not declared")
        .help(
          "an operation of another package has a variable of that name by chance: write the value, \
           or the fragment beside the operation",
        )
        .build(),
    );
  }

  /// The variable `own` of the operation `def`, of the type `ty`, does not fit where a fragment
  /// uses it, as `used` says, and `wanted` is wanted: `answer` says why.
  pub(super) fn does_not_fit(
    &mut self,
    def: DefId,
    own: MemberId,
    used: &RawVariable,
    ty: TyId,
    wanted: &Wanted,
    answer: Allowed,
  ) {
    let builder = &*self.builder;
    let name = Excerpt(builder.spelling(used.name));
    let called = format!("`${name}` of `{}`", Excerpt(builder.def_name(def)));
    let words = Words::of(builder, ty, wanted);
    let said = words.said(&called, matches!(answer, Allowed::NotNull));
    let mut report = Diagnostic::builder(validation::ALL_VARIABLE_USAGES_ARE_ALLOWED, used.at)
      .message(said.message)
      .primary_label(said.label);
    if let Some(at) = builder.member_location(own) {
      report = report.label(at, said.declared);
    }
    self.reporter.report(report.help(said.help).build());
  }

  /// `stop` kept the phase from holding all that `def` selects against types.
  pub(super) fn stopped(&mut self, def: DefId, stop: Stop) {
    let at = self.builder.def_location(def);
    if !self.types.say_limit(at, stop.spent(Spent::Selections)) {
      return;
    }
    let limits = self.types.limits();
    let (bound, max) = match stop {
      Stop::Steps => ("max_selection_steps", limits.max_selection_steps()),
      Stop::Built(Limit::Depth) => ("max_generic_depth", limits.max_generic_depth()),
      Stop::Built(Limit::Instantiations) => ("max_instantiations", limits.max_instantiations()),
      Stop::Built(Limit::Substitutions) => ("max_substitutions", limits.max_substitutions()),
    };
    let kind = DiagnosticKind::ResourceLimit;
    self.reporter.report(
      Diagnostic::builder(kind.code(), at)
        .severity(kind.severity())
        .message(format!(
          "what `{}` selects cannot be held against the types within the limit of {max}: the rest \
           of it is not judged",
          Excerpt(self.builder.def_name(def))
        ))
        .primary_label(kind.title())
        .help(format!("raise `Limits::{bound}`, or select less"))
        .build(),
    );
  }
}

impl HeldBack {
  /// Says into `reporter` what nobody has refused after all. The phases and the rules are through,
  /// and `model` has the marks of their errors.
  pub(crate) fn tell(self, model: &Model, reporter: &mut Reporter) {
    let refused = self.refused(model);
    for one in self.conditions {
      if refused.contains(&Node::Written(one.written)) {
        continue;
      }
      reporter.report(one.report);
    }
    if reporter.errors() == 0
      && let Some(silent) = self.silent
    {
      reporter.report(silent);
    }
  }

  /// The conditions in which an error stands, or in a definition that one names, by way of however
  /// many aliases, among all else that is so. What each of them writes is come to once, however many
  /// conditions come to it.
  fn refused(&self, model: &Model) -> BTreeSet<Node> {
    // What is named, with what names it.
    let mut pairs: Vec<(Node, Node)> = Vec::new();
    let mut next: Vec<Node> = Vec::new();
    let mut seen: BTreeSet<Node> = BTreeSet::new();
    let mut open: Vec<Node> = self
      .conditions
      .iter()
      .map(|one: &Condition| Node::Written(one.written))
      .collect();
    while let Some(node) = open.pop() {
      if !seen.insert(node) {
        continue;
      }
      let first = pairs.len();
      let refused = match node {
        Node::Def(def) => {
          let definition = model.def(def);
          let aliased = definition.aliased().into_iter();
          pairs.extend(aliased.map(|written: TypeExprId| (Node::Written(written), node)));
          definition.has_errors()
        }
        Node::Written(written) => {
          let mut within = vec![written];
          while let Some(written) = within.pop() {
            let written = model.type_expr(written);
            match written.kind() {
              TypeExprKind::Alias(AliasTypeExpr { def, .. })
              | TypeExprKind::Named(NamedTypeExpr { def, .. }) => {
                pairs.push((Node::Def(def), node))
              }
              TypeExprKind::List(element) => within.push(element),
              _ => {}
            }
            within.extend(written.written_args());
          }
          model.refused_within(model.type_expr(written).location())
        }
      };
      if refused {
        next.push(node);
      }
      let named = pairs.get(first..).unwrap_or_default().iter();
      open.extend(named.map(|&(named, _): &(Node, Node)| named));
    }
    pairs.sort_unstable();
    let mut refused: BTreeSet<Node> = BTreeSet::new();
    while let Some(node) = next.pop() {
      if !refused.insert(node) {
        continue;
      }
      let from = pairs.partition_point(|&(named, _): &(Node, Node)| named < node);
      let naming = pairs.get(from..).unwrap_or_default().iter();
      next.extend(
        naming
          .take_while(|&&(named, _): &&(Node, Node)| named == node)
          .map(|&(_, by): &(Node, Node)| by),
      );
    }
    refused
  }
}

/// What an error can stand in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
  /// A definition.
  Def(DefId),
  /// A type as a condition or an alias writes it.
  Written(TypeExprId),
}

/// The report that nothing can be given for what stands at `at`.
pub(super) fn no_value(at: Location) -> Diagnostic {
  Diagnostic::builder(validation::VALUES_OF_CORRECT_TYPE, at)
    .message("nothing can be given here: no request has it")
    .primary_label("for a type that no request has")
    .build()
}

/// The report that nothing can be chosen from what stands at `at`.
pub(super) fn no_choice(at: Location) -> Diagnostic {
  Diagnostic::builder(validation::FRAGMENTS_ON_COMPOSITE_TYPES, at)
    .message("nothing can be chosen here: no answer has it")
    .primary_label("of a type that no answer has")
    .build()
}

/// The type `ty` by the name that `written`, its occurrence, has: an alias, with the type arguments
/// that are written for it, and any other type as a message names it.
fn as_written(builder: &ModelBuilder, written: TypeExprId, ty: TyId) -> String {
  const MAX_ARGS: usize = 4;
  let alias = builder
    .occurrence(written)
    .and_then(|occurrence| match occurrence.written {
      Written::Alias(alias) => Some((alias, occurrence.args)),
      _ => None,
    });
  let Some((alias, args)) = alias else {
    return shown(builder, ty, false);
  };
  let mut name = format!("{}", Excerpt(builder.def_name(alias)));
  if !args.is_empty() {
    let mut written: Vec<String> = args
      .iter()
      .take(MAX_ARGS)
      .map(|&arg: &TypeExprId| {
        let ty = builder.occurrence(arg).and_then(|arg| arg.ty);
        ty.map_or_else(|| String::from("_"), |ty: TyId| shown(builder, ty, true))
      })
      .collect();
    if args.len() > MAX_ARGS {
      written.push(String::from("…"));
    }
    name.push_str(&format!("<{}>", written.join(", ")));
  }
  name
}

/// The report that a fragment cannot be on the type `shown`, which is named at `at`, and `why`.
fn no_condition(at: Location, shown: &str, why: &str, label: &'static str) -> Diagnostic {
  Diagnostic::builder(validation::FRAGMENTS_ON_COMPOSITE_TYPES, at)
    .message(format!("a fragment cannot be on `{shown}`: {why}"))
    .primary_label(label)
    .help("write the type whose fields the fragment chooses")
    .build()
}

/// `member`, a field of `def`, as a message names it: `` `Product.reviews` ``.
fn path(builder: &ModelBuilder, member: MemberId, def: DefId) -> String {
  let name = builder
    .member_name(member)
    .map_or(&b""[..], |name: Sym| builder.spelling(name));
  format!("`{}.{}`", Excerpt(builder.def_name(def)), Excerpt(name))
}
