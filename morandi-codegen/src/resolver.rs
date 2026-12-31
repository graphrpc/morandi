//! Resolvers with types: from a schema, a trait for each object, and the lines that fill the table of
//! `morandi-resolver`.
//!
//! ```rust,ignore
//! // build.rs
//! fn main() -> Result<(), morandi_codegen::build::Failed> {
//!   morandi_codegen::resolver::graphql("schema").write("shop")?;
//!   Ok(())
//! }
//! ```
//!
//! It reads the directory `schema` and writes `shop.rs` and `shop.graphql` to `OUT_DIR`. The first holds
//! the types of the schema, a struct for the arguments of each field that has some, and for each object
//! `Product` with such a field the trait `ProductResolver`, whose methods are those fields. The second is
//! the schema that a server is given. `answers::<Shop>()` gives the answers of every object, for a `Shop`
//! that implements all of the traits; more by hand can be chained to them. A field that no method
//! answers, a method with another type and a wrong argument are errors of the compiler.
//!
//! # Who answers a field
//!
//! Two separate questions decide a field:
//!
//! 1. **Has the field a method?** A root's field; a field with arguments; a field with `@async`,
//!    `@sync`, or `@blocking` on itself, or on the field of the same name of an interface that its
//!    object implements. Every other field is read off the struct. A mark on a type or on the
//!    schema makes no method.
//! 2. **Which form has a method that is there?** The nearest mark: own field, own type, the
//!    interface's field, the interface, the schema; without any, `@async` (or a plain blocking
//!    function under [`Calls::Blocking`]).
//!
//! `@async` answers a whole level by a future; `@sync` answers for each object by a plain
//! function; `@blocking` answers a whole level by a plain function that may block its thread. A
//! root reached from a field (such as `type Payload { query: Query }`) has one object per parent
//! there, while the operation's root has one object. `extend schema @local` selects
//! [`Calls::Local`] from the schema. In the form of [`BaseForm::Package`] the directives live in
//! `^::resolver` (`^::resolver::async`, `^::resolver::sync`, `^::resolver::blocking`,
//! `^::resolver::local`). [`graphql`] uses the other form, in which they are `@async`, `@sync`,
//! `@blocking`, and `@local`.
//!
//! # A build of one's own
//!
//! [`graphql`] is made of [`words`], [`Resolvers::new`], [`Resolvers::plan`] and the plugin that
//! [`Resolvers`] is:
//!
//! ```rust,ignore
//! let words = [&resolver::words(&options)];
//! let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
//! build::write_runs(&schema, &limits, &options, |runs| {
//!   let resolvers = Resolvers::new(&schema, runs.analysis(), words[0]);
//!   let run = Run::new(&generator).with_plan(resolvers.plan(runs.analysis()));
//!   runs.run("shop.rs", run.with_plugins(&[&resolvers, &other]));
//! })?;
//! ```
//!
//! # What it refuses in this release
//!
//! A field of a subscription's root, a type with type parameters, a member of a union that is no object,
//! an object whose item another tree or crate holds, and any field, input member, or argument whose type
//! falls outside the built-in GraphQL scalars (`Boolean`, `Int`, `Float`, `String`, `ID`), the schema's
//! own types, and `@extern` scalars (such as wide integers, `f32`, `char`, `bytes`, sets, and maps).

use std::{
  collections::{BTreeMap, BTreeSet},
  path::{Path, PathBuf},
};

use morandi_compiler::graphqlx::{
  Analysis, ApplicationId, Def, DefId, DefKind, Diagnostic, Layout, Limits, Lowering, MemberId,
  Model, Options, Resolution, Root, RootOperation, Stands, Tier, TyKind,
};
use tokora::diagnostic::Location;

use crate::{
  Base, BaseForm, CodegenOptions, DiagnosticKind, Downstream, Generator, Items, Plan, Plugin,
  PluginCx, Run,
  build::{self, Directory, Failed, Schema},
};

mod write;

/// The words that a schema may write, which [`Resolvers`] reads: `@async`, `@sync`, `@blocking`,
/// and `@local`.
///
/// Add them with [`Schema::with_downstreams`](build::Schema::with_downstreams). Their package is
/// `resolver`.
#[must_use]
pub fn words(options: &CodegenOptions) -> Downstream {
  Downstream::new("resolver", options).with_definitions(WORDS)
}

const WORDS: &str = r#""""
Answers this field, or the resolved fields under this place, with a future for a whole level.
"""
directive @async on SCHEMA | OBJECT | INTERFACE | FIELD_DEFINITION

"""
Answers this field, or the resolved fields under this place, with a plain function at once.
"""
directive @sync on SCHEMA | OBJECT | INTERFACE | FIELD_DEFINITION

"""
Answers this field, or the resolved fields under this place, with a plain function that may block its thread.
"""
directive @blocking on SCHEMA | OBJECT | INTERFACE | FIELD_DEFINITION

"""
Calls stay on one thread, as `Calls::Local` does.
"""
directive @local on SCHEMA
"#;

/// The four directive definitions in the `resolver` downstream package.
#[derive(Clone, Copy, Debug)]
struct Words {
  async_: DefId,
  sync_: DefId,
  blocking: DefId,
  local: DefId,
}

/// The form of the methods, by the program that calls them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Calls {
  /// Their futures move between threads.
  #[default]
  Shared,
  /// Their futures stay on one thread, and may hold an `Rc`.
  Local,
  /// They have none: each is a plain function.
  Blocking,
}

/// How a field that is left out of its object's struct is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
  /// `@async`: by a future, for a whole level.
  Later,
  /// `@sync`: by a plain function, for each object.
  Now,
  /// `@blocking`: by a plain function that may block, for a whole level.
  Blocks,
}

impl Way {
  const fn word(self) -> &'static str {
    match self {
      Self::Later => "@async",
      Self::Now => "@sync",
      Self::Blocks => "@blocking",
    }
  }
}

/// One written handler mark (`@async`, `@sync`, or `@blocking`) and its source location.
#[derive(Clone, Copy, Debug)]
struct Mark {
  way: Way,
  at: Location,
}

/// The resolved form of one method, and the written word that chose it (`None` when default).
#[derive(Clone, Debug)]
struct Decided {
  way: Way,
  by: Option<(Location, String)>,
}

/// What answers each field of one schema, and the plugin that writes the traits.
#[derive(Debug)]
pub struct Resolvers {
  /// Explicit call form set via [`with_calls`](Self::with_calls), if any.
  calls: Option<Calls>,
  /// Location of `@local` on `schema` / `extend schema`, if written.
  schema_local: Option<Location>,
  roots: BTreeSet<DefId>,
  events: Option<DefId>,
  /// The fields that a method answers, and their resolved form.
  ways: BTreeMap<MemberId, Decided>,
  /// The definitions that the served schema has.
  reached: BTreeSet<DefId>,
  sdl: String,
  reports: Vec<Diagnostic>,
}

impl Resolvers {
  /// Reads `analysis` of `schema`, which registered the [`words`] `words`. What it refuses is told
  /// when it runs, including a `words` downstream that `schema` did not place in `analysis`.
  #[must_use]
  pub fn new<G: Generator + ?Sized>(
    schema: &Schema<'_, G>,
    analysis: &Analysis,
    words: &Downstream,
  ) -> Self {
    let model = analysis.model();
    let mut all = Self {
      calls: None,
      schema_local: None,
      roots: BTreeSet::new(),
      events: None,
      ways: BTreeMap::new(),
      reached: BTreeSet::new(),
      sdl: String::new(),
      reports: Vec::new(),
    };
    for operation in [
      RootOperation::Query,
      RootOperation::Mutation,
      RootOperation::Subscription,
    ] {
      let root = match model.schema().root(operation) {
        Some(Root::Presumed(def)) => Some(def),
        Some(Root::Written(at)) => match model.ty(model.type_expr(at).ty()).kind() {
          TyKind::Named(named) => Some(named.def()),
          _ => None,
        },
        _ => None,
      };
      all.roots.extend(root);
      if operation == RootOperation::Subscription {
        all.events = root;
      }
    }
    all.lower(analysis);
    let found_words = match schema.downstream_source(analysis, words) {
      Some(source) => {
        let find = |name: &str| {
          model.defs().into_iter().find(|&id| {
            let def = model.def(id);
            def.kind() == DefKind::Directive
              && def.name() == name
              && def.location().source() == source.get()
          })
        };
        let found = match (find("async"), find("sync"), find("blocking"), find("local")) {
          (Some(async_), Some(sync_), Some(blocking), Some(local)) => Some(Words {
            async_,
            sync_,
            blocking,
            local,
          }),
          _ => None,
        };
        if found.is_none() {
          all.reports.push(report(
            DiagnosticKind::ModelError,
            crate::tree::package_source(model, model.root_package()),
            "the downstream passed to `Resolvers::new` does not define the resolver words \
             (`@async`, `@sync`, `@blocking`, `@local`)",
            "register `resolver::words(&options)` with `Schema::with_downstreams` and pass that \
             downstream to `Resolvers::new`",
          ));
        }
        found
      }
      None => {
        all.reports.push(report(
          DiagnosticKind::ModelError,
          crate::tree::package_source(model, model.root_package()),
          "the resolver words passed to `Resolvers::new` were not registered on this schema",
          "register `resolver::words(&options)` with `Schema::with_downstreams` before analyzing, \
           and pass that downstream to `Resolvers::new`",
        ));
        None
      }
    };
    all.read_all(model, found_words);
    all.warn_unserved_interface_getters(model);
    all
  }

  /// The same, whose methods have the form of `calls`.
  #[must_use]
  pub const fn with_calls(mut self, calls: Calls) -> Self {
    self.calls = Some(calls);
    self
  }

  /// Effective call form: explicit `with_calls` when set, otherwise `Calls::Local` when the schema
  /// carries `@local`, otherwise `Calls::Shared`.
  pub(super) fn effective_calls(&self) -> Calls {
    match (self.calls, self.schema_local) {
      (Some(calls), _) => calls,
      (None, Some(_)) => Calls::Local,
      (None, None) => Calls::Shared,
    }
  }

  /// The schema that a server is given, in GraphQL's own language and without a word of the build.
  #[inline]
  pub fn sdl(&self) -> &str {
    &self.sdl
  }

  /// The plan of the run: no struct holds a field that a method answers, and no interface's trait reads
  /// one.
  #[must_use]
  pub fn plan<'a>(&self, analysis: &'a Analysis) -> Plan<'a> {
    let (model, mut plan) = (analysis.model(), Plan::new(analysis));
    for &field in self.ways.keys() {
      plan.leave_out(field);
      let field = model.member(field);
      for &at in model.def(field.owner()).implements() {
        let TyKind::Named(named) = model.ty(model.type_expr(at).ty()).kind() else {
          continue;
        };
        for shown in fields(model.def(named.def())) {
          if model.member(shown).name() == field.name() {
            plan.leave_out(shown);
          }
        }
      }
    }
    plan
  }

  /// Warns with `morandi::codegen::getter-left-out` when an unserved object removes an interface's
  /// getter from served implementors via a resolver mark or a field with arguments.
  fn warn_unserved_interface_getters(&mut self, model: &Model) {
    let mut served_left_out = BTreeSet::new();
    for &field in self.ways.keys() {
      let member = model.member(field);
      let owner = member.owner();
      if !self.reached.contains(&owner) {
        continue;
      }
      for &at in model.def(owner).implements() {
        let TyKind::Named(named) = model.ty(model.type_expr(at).ty()).kind() else {
          continue;
        };
        for shown in fields(model.def(named.def())) {
          if model.member(shown).name() == member.name() {
            served_left_out.insert(shown);
          }
        }
      }
    }

    let mut warned = BTreeSet::new();
    for &field in self.ways.keys() {
      let member = model.member(field);
      let owner = member.owner();
      if self.reached.contains(&owner) {
        continue;
      }
      for &at in model.def(owner).implements() {
        let TyKind::Named(named) = model.ty(model.type_expr(at).ty()).kind() else {
          continue;
        };
        let iface_id = named.def();
        if !self.reached.contains(&iface_id) {
          continue;
        }
        let iface = model.def(iface_id);
        for shown in fields(iface) {
          let shown_member = model.member(shown);
          if shown_member.name() == member.name()
            && !served_left_out.contains(&shown)
            && warned.insert(shown)
          {
            let kind = DiagnosticKind::GetterLeftOut;
            self.reports.push(
              Diagnostic::builder(kind.code(), shown_member.location())
                .severity(kind.severity())
                .message(format!(
                  "the trait `{}` has no getter for `{}.{}`: the unserved object `{}` leaves it out",
                  iface.name(),
                  iface.name(),
                  shown_member.name(),
                  model.def(owner).name()
                ))
                .label(member.location(), "the object's field")
                .help("read the field through the object, or remove the resolver mark from the unserved object")
                .build(),
            );
          }
        }
      }
    }
  }

  /// Lowers the schema to what a server is given.
  fn lower(&mut self, analysis: &Analysis) {
    let lowered = match Lowering::new().lower(analysis) {
      Ok(lowered) => lowered,
      Err(refused) => return self.reports.extend(refused.iter().cloned()),
    };
    self.reports.extend(lowered.warnings().iter().cloned());
    if let Err(refused) = lowered.schema() {
      self.reports.extend(refused.iter().cloned());
    }
    self.reached = lowered
      .types()
      .filter_map(|ty| match ty.stands_for() {
        Stands::Type(ty) | Stands::Input(ty) => ty.def(),
        _ => None,
      })
      .collect();
    self.sdl = lowered.sdl().to_owned();
  }

  /// Reads marks across `applications` at `place`, reporting a second mark at the same place.
  fn read_marks(
    &mut self,
    model: &Model,
    applications: &[ApplicationId],
    words: Words,
    place: &str,
  ) -> Option<Mark> {
    let mut first: Option<Mark> = None;
    for &at in applications {
      let one = model.application(at);
      let way = match one.directive() {
        Resolution::Resolved(id) if id == words.async_ => Way::Later,
        Resolution::Resolved(id) if id == words.sync_ => Way::Now,
        Resolution::Resolved(id) if id == words.blocking => Way::Blocks,
        _ => continue,
      };
      let mark = Mark {
        way,
        at: one.location(),
      };
      if let Some(prev) = first {
        let kind = DiagnosticKind::ResolveMisuse;
        let (message, label, help) = if prev.way == mark.way {
          (
            format!("`{}` is written twice on {place}", mark.way.word()),
            String::from("first written here"),
            format!("leave `{}` once on {place}", mark.way.word()),
          )
        } else {
          (
            format!(
              "`{}` and `{}` both stand on {place}",
              prev.way.word(),
              mark.way.word()
            ),
            format!("`{}` is written here", prev.way.word()),
            String::from("write at most one of `@async`, `@sync`, and `@blocking` at one place"),
          )
        };
        self.reports.push(
          Diagnostic::builder(kind.code(), mark.at)
            .severity(kind.severity())
            .message(message)
            .label(prev.at, label)
            .help(help)
            .build(),
        );
      } else {
        first = Some(mark);
      }
    }
    first
  }

  /// Decides which fields have methods and which form each method takes across the schema.
  fn read_all(&mut self, model: &Model, words: Option<Words>) {
    let schema_mark = if let Some(words) = words {
      let apps = model.schema().applications();
      for &at in apps {
        let one = model.application(at);
        if one.directive() == Resolution::Resolved(words.local) {
          if let Some(prev) = self.schema_local {
            let kind = DiagnosticKind::ResolveMisuse;
            self.reports.push(
              Diagnostic::builder(kind.code(), one.location())
                .severity(kind.severity())
                .message("`@local` is written twice on the schema")
                .label(prev, "first written here")
                .help("leave `@local` once on the schema")
                .build(),
            );
          } else {
            self.schema_local = Some(one.location());
          }
        }
      }
      self.read_marks(model, apps, words, "the schema")
    } else {
      None
    };

    let mut type_marks: BTreeMap<DefId, Mark> = BTreeMap::new();
    let mut field_marks: BTreeMap<MemberId, Mark> = BTreeMap::new();
    let mut iface_fields: BTreeMap<(DefId, &str), Mark> = BTreeMap::new();
    if let Some(words) = words {
      for id in model.defs() {
        let def = model.def(id);
        if !matches!(def.kind(), DefKind::Object | DefKind::Interface) {
          continue;
        }
        let place = format!("`{}`", def.name());
        if let Some(mark) = self.read_marks(model, def.applications(), words, &place) {
          type_marks.insert(id, mark);
        }
        for field_id in fields(def) {
          let field = model.member(field_id);
          let fplace = format!("`{}.{}`", def.name(), field.name());
          if let Some(mark) = self.read_marks(model, field.applications(), words, &fplace) {
            field_marks.insert(field_id, mark);
            if def.kind() == DefKind::Interface {
              iface_fields.insert((id, field.name()), mark);
            }
          }
        }
      }
    }

    for id in model.defs() {
      let def = model.def(id);
      if def.kind() != DefKind::Object {
        continue;
      }
      let is_root = self.roots.contains(&id);
      let is_reached = self.reached.contains(&id);
      // Interface marks apply only to objects that the served schema reaches; unreached objects
      // keep their struct fields as if no interface mark were written.
      let mut ifaces: Vec<DefId> = Vec::new();
      if is_reached {
        for &at in def.implements() {
          let TyKind::Named(named) = model.ty(model.type_expr(at).ty()).kind() else {
            continue;
          };
          let iface_id = named.def();
          if model.def(iface_id).kind() == DefKind::Interface && !ifaces.contains(&iface_id) {
            ifaces.push(iface_id);
          }
        }
      }

      let own_type = type_marks.get(&id).copied();

      let iface_type_marks: Vec<(DefId, Mark)> = ifaces
        .iter()
        .filter_map(|&iface_id| type_marks.get(&iface_id).map(|&mark| (iface_id, mark)))
        .collect();
      let iface_type_conflict = own_type.is_none() && has_distinct_ways(&iface_type_marks);
      if iface_type_conflict {
        self.report_interface_conflict(model, def, None, &iface_type_marks);
      }
      let iface_type_winner = (!iface_type_conflict)
        .then(|| iface_type_marks.first().copied())
        .flatten();

      for field_id in fields(def) {
        let field = model.member(field_id);
        let own_field = field_marks.get(&field_id).copied();
        let iface_field_marks: Vec<(DefId, Mark)> = ifaces
          .iter()
          .filter_map(|&iface_id| {
            iface_fields
              .get(&(iface_id, field.name()))
              .map(|&mark| (iface_id, mark))
          })
          .collect();

        // Question 1: has the field a method?
        let has_method = is_root
          || !field.arguments().is_empty()
          || own_field.is_some()
          || !iface_field_marks.is_empty();
        if !has_method {
          continue;
        }

        // Question 2: which form does the method take, and which written word decided it?
        let decided = if let Some(mark) = own_field {
          Decided {
            way: mark.way,
            by: Some((mark.at, format!("`{}.{}`", def.name(), field.name()))),
          }
        } else if let Some(mark) = own_type {
          Decided {
            way: mark.way,
            by: Some((mark.at, format!("`{}`", def.name()))),
          }
        } else if !iface_field_marks.is_empty() {
          let conflict = has_distinct_ways(&iface_field_marks);
          if conflict {
            self.report_interface_conflict(model, def, Some(field.name()), &iface_field_marks);
          }
          let (iface_id, mark) = iface_field_marks[0];
          Decided {
            way: mark.way,
            by: (!conflict).then(|| {
              (
                mark.at,
                format!("`{}.{}`", model.def(iface_id).name(), field.name()),
              )
            }),
          }
        } else if let Some((iface_id, mark)) = iface_type_winner {
          Decided {
            way: mark.way,
            by: Some((mark.at, format!("`{}`", model.def(iface_id).name()))),
          }
        } else if let Some(mark) = schema_mark {
          Decided {
            way: mark.way,
            by: Some((mark.at, String::from("the schema"))),
          }
        } else {
          Decided {
            way: Way::Later,
            by: None,
          }
        };
        self.ways.insert(field_id, decided);
      }
    }
  }

  /// Reports conflicting marks across interfaces implemented by `object`.
  fn report_interface_conflict(
    &mut self,
    model: &Model,
    object: Def<'_>,
    field_name: Option<&str>,
    marks: &[(DefId, Mark)],
  ) {
    let mut words: Vec<&'static str> = Vec::new();
    for &(_, mark) in marks {
      let w = mark.way.word();
      if !words.contains(&w) {
        words.push(w);
      }
    }
    let words_text = words
      .iter()
      .map(|w| format!("`{w}`"))
      .collect::<Vec<_>>()
      .join(" and ");
    let message = match field_name {
      Some(field) => format!(
        "interfaces implemented by `{}` disagree on `{}.{}` ({words_text})",
        object.name(),
        object.name(),
        field
      ),
      None => format!(
        "interfaces implemented by `{}` disagree on its resolver form ({words_text})",
        object.name()
      ),
    };
    let kind = DiagnosticKind::ResolveMisuse;
    let mut builder = Diagnostic::builder(kind.code(), object.location())
      .severity(kind.severity())
      .message(message)
      .help("say it on the object");
    for &(iface_id, mark) in marks {
      let iface = model.def(iface_id).name();
      let label = match field_name {
        Some(field) => format!("`{iface}.{field}` says `{}`", mark.way.word()),
        None => format!("`{iface}` says `{}`", mark.way.word()),
      };
      builder = builder.label(mark.at, label);
    }
    self.reports.push(builder.build());
  }

  /// Whether the served schema has `def`, and this run can write its half of the table.
  fn is_served(&self, cx: &mut PluginCx<'_, '_>, def: Def<'_>) -> bool {
    let is_read = matches!(
      def.kind(),
      DefKind::Object | DefKind::Interface | DefKind::Union | DefKind::InputObject | DefKind::Enum
    );
    if !is_read || !self.reached.contains(&def.id()) {
      return false;
    }
    let is_generic = def.type_params().next().is_some();
    if is_generic {
      cx.report(report(
        DiagnosticKind::Unsupported,
        def.location(),
        &format!(
          "`{}` has type parameters, and no resolver answers one yet",
          def.name()
        ),
        "write a type for each use of it",
      ));
    }
    if def.kind() == DefKind::Object && cx.place(def.id()).is_elsewhere() {
      cx.report(report(
        DiagnosticKind::Unsupported,
        def.location(),
        &format!(
          "`{}` is held by another tree or crate, and no resolver answers one yet",
          def.name()
        ),
        "generate the served object in this run instead of reusing it from another tree or crate",
      ));
      return false;
    }
    !is_generic && cx.require(def.id(), def.location())
  }
}

/// Whether `marks` contains at least two different [`Way`] values.
fn has_distinct_ways(marks: &[(DefId, Mark)]) -> bool {
  let Some(&(_, first)) = marks.first() else {
    return false;
  };
  marks[1..].iter().any(|&(_, mark)| mark.way != first.way)
}

/// The fields of `def`, one that the plan leaves out too.
#[allow(
  clippy::disallowed_methods,
  reason = "it is what decides which of them the plan leaves out"
)]
fn fields(def: Def<'_>) -> impl Iterator<Item = MemberId> {
  def.fields().into_iter()
}

fn report(kind: DiagnosticKind, at: Location, message: &str, help: &str) -> Diagnostic {
  Diagnostic::builder(kind.code(), at)
    .severity(kind.severity())
    .message(message.to_owned())
    .help(help.to_owned())
    .build()
}

impl Plugin for Resolvers {
  fn name(&self) -> &str {
    "resolver"
  }

  fn items(&self, cx: &mut PluginCx<'_, '_>, def: Def<'_>) -> Items {
    if self.is_served(cx, def) {
      write::items(self, cx, def)
    } else {
      Items::new()
    }
  }

  fn root_items(&self, cx: &mut PluginCx<'_, '_>) -> Items {
    for report in &self.reports {
      cx.report(report.clone());
    }
    if let (Some(explicit), Some(local_at)) = (self.calls, self.schema_local)
      && explicit != Calls::Local
    {
      cx.report(report(
        DiagnosticKind::ResolveMisuse,
        local_at,
        &format!("`@local` on the schema disagrees with `with_calls(Calls::{explicit:?})`"),
        "remove `@local` from the schema, or match it with `with_calls(Calls::Local)`",
      ));
    }
    let calls = self.effective_calls();
    let model = cx.model();
    let mut reported: Vec<Location> = Vec::new();
    for (&field_id, decided) in &self.ways {
      let owner = model.member(field_id).owner();
      let def = model.def(owner);
      let is_written = def.kind() == DefKind::Object
        && self.reached.contains(&owner)
        && self.events != Some(owner)
        && def.type_params().next().is_none()
        && !cx.place(owner).is_elsewhere()
        && cx.item(owner).is_some();
      if !is_written {
        continue;
      }
      let Some((at, place)) = &decided.by else {
        continue;
      };
      match (decided.way, calls) {
        (Way::Later, Calls::Blocking) if !reported.contains(at) => {
          reported.push(*at);
          cx.report(report(
            DiagnosticKind::ResolveMisuse,
            *at,
            &format!(
              "`@async` stands on {place} in a program of `Calls::Blocking`, which has no futures"
            ),
            "remove `@async` to use the blocking default, write `@sync` or `@blocking`, or choose \
             `Calls::Shared` or `Calls::Local`",
          ));
        }
        (Way::Blocks, Calls::Local) if !reported.contains(at) => {
          reported.push(*at);
          cx.report(report(
            DiagnosticKind::ResolveMisuse,
            *at,
            &format!(
              "`@blocking` stands on {place} in a program whose calls stay on one thread, and would \
               stop it"
            ),
            "write `@async` or `@sync`, or choose `Calls::Shared` or `Calls::Blocking`",
          ));
        }
        _ => {}
      }
    }
    write::root_items(self, cx)
  }

  fn needs_arguments(&self) -> bool {
    true
  }

  fn needs_left_out(&self) -> bool {
    true
  }
}

/// A build of the schema in the directory `dir`, in files of GraphQL or GraphQLx, where a schema writes
/// `@async`, `@sync`, `@blocking`, `@local`, and `@rust` by these names.
pub fn graphql(dir: impl Into<PathBuf>) -> Build {
  Build {
    dir: dir.into(),
    calls: None,
    options: CodegenOptions::new().with_base_form(BaseForm::File),
  }
}

/// What [`Build::write`] and [`Build::write_into`] wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
  rust: PathBuf,
  graphql: PathBuf,
}

impl Files {
  /// The generated Rust source file (`<name>.rs`).
  #[inline]
  pub fn rust(&self) -> &Path {
    &self.rust
  }

  /// The served GraphQL schema written beside it (`<name>.graphql`).
  #[inline]
  pub fn graphql(&self) -> &Path {
    &self.graphql
  }
}

/// What [`graphql`] reads, and how it writes.
#[derive(Clone, Debug)]
#[must_use = "nothing is written until `write` is called"]
pub struct Build {
  dir: PathBuf,
  calls: Option<Calls>,
  options: CodegenOptions,
}

impl Build {
  /// The same, whose methods have the form of `calls`.
  pub const fn with_calls(mut self, calls: Calls) -> Self {
    self.calls = Some(calls);
    self
  }

  /// The same, whose types are written as `options` say. The form of the base stays
  /// [`BaseForm::File`].
  pub fn with_options(mut self, options: CodegenOptions) -> Self {
    self.options = options.with_base_form(BaseForm::File);
    self
  }

  /// Writes `<name>.rs` and `<name>.graphql` to `OUT_DIR`, and tells cargo which files they are made of.
  ///
  /// # Errors
  ///
  /// [`Failed`], as [`build::write`] says, and for a directory that cannot be read.
  pub fn write(&self, name: &str) -> Result<Files, Failed> {
    let directory = self.read()?;
    let watched = directory.rerun_if_changed();
    watched.map_err(|error| Failed::io(format!("error: {error}"), error))?;
    self.write_all(&directory, &build::out_dir()?, name)
  }

  /// The same in the directory `out`, for a caller that is no build script.
  ///
  /// # Errors
  ///
  /// [`Failed`], as [`write`](Self::write) says.
  pub fn write_into(&self, out: &Path, name: &str) -> Result<Files, Failed> {
    self.write_all(&self.read()?, out, name)
  }

  fn read(&self) -> Result<Directory, Failed> {
    // `morandi_resolver::schema!` knows the package, and so its module, by this name.
    Directory::read("schema", &self.dir, Layout::Flat, Tier::Std)
      .map_err(|error| Failed::io(format!("error: {error}"), error))
  }

  fn write_all(&self, directory: &Directory, out: &Path, name: &str) -> Result<Files, Failed> {
    let (generator, root) = (Base::new(self.options.clone()), directory.package());
    let words = [&words(&self.options)];
    let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
    let mut sdl = String::new();
    let file = format!("{name}.rs");
    build::write_runs_into(out, &schema, &Limits::new(), &Options::new(), |runs| {
      let mut resolvers = Resolvers::new(&schema, runs.analysis(), words[0]);
      if let Some(calls) = self.calls {
        resolvers = resolvers.with_calls(calls);
      }
      let run = Run::new(&generator).with_plan(resolvers.plan(runs.analysis()));
      runs.run(&file, run.with_plugins(&[&resolvers]));
      sdl = resolvers.sdl;
    })?;
    let graphql = out.join(format!("{name}.graphql"));
    build::store(&graphql, sdl.as_bytes())?;
    Ok(Files {
      rust: out.join(file),
      graphql,
    })
  }
}

#[cfg(test)]
mod tests {
  use morandi_compiler::graphqlx::{Layout, Limits, Options, Package, SourceFile, Tier};

  use super::*;
  use crate::generate_run;

  #[test]
  fn answers_without_any_resolver_trait_keeps_resolver_bound() {
    for calls in [Calls::Shared, Calls::Local] {
      let options = CodegenOptions::new().with_base_form(BaseForm::File);
      let words = [&words(&options)];
      let text = "type Query { item: Item }\n\
                  type Item { name: String! }\n";
      let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
        .with_files([SourceFile::new("shop.graphql", text)]);
      let generator = Base::new(options);
      let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
      let analysis = schema.analyze(&Limits::new(), &Options::new());
      let mut plugin = Resolvers::new(&schema, &analysis, words[0]).with_calls(calls);
      // Clear resolver methods so `root_items` emits `answers` with an empty `bounds` list.
      plugin.ways.clear();
      let output = generate_run(
        Run::new(&generator)
          .with_plan(plugin.plan(&analysis))
          .with_plugins(&[&plugin]),
        &analysis,
        &schema.bind(&analysis),
      )
      .into_output();
      let file = output
        .file()
        .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
      let compact: String = file.split_whitespace().collect();
      assert!(compact.contains("pubfnanswers<__MorandiR>()"), "{file}");
      assert!(
        compact.contains("where__MorandiR:::morandi_resolver::Resolver"),
        "{file}"
      );
      assert!(!compact.contains("QueryResolver"), "{file}");
    }
  }
}
