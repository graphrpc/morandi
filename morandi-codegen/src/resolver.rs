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
//! the schema that a server is given.
//!
//! `graphql(shop)` gives the program, for a `Shop` that implements all of the traits. It is made of
//! `SDL`, the text of the second file, and `answers::<Shop>()`, the answers of every object, to which
//! more by hand can be chained. A field that no method answers, a method with another type and a wrong
//! argument are errors of the compiler. Whoever includes the file depends on `morandi-resolver` alone,
//! with its feature `graphql`, and on `morandi-reactor` too where [`Build::with_upload`] names a file.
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
//! An object that the served schema does not reach has no methods, and its struct keeps every field.
//! A word that a form of the calls forbids is refused on every field, of an object or an interface, also
//! where it decides nothing: where nothing reaches it, or another word is nearer. On a type and on the
//! schema it is refused where it decides.
//!
//! A field of the subscription's root opens a source, one event after another. Its method gives a
//! `Source` of them, by a future or under `@sync` at once; under `@blocking`, or in a program of
//! [`Calls::Blocking`], it gives an iterator in a box, and may block, and so may each step of that.
//!
//! A step that blocks has to come back from time to time. Nobody can end it from outside: until it
//! returns it has its thread, also when its client has gone, and a server that stops waits for it. So it
//! waits with a limit, and ends the source there, or gives an event, or an error:
//!
//! ```rust,ignore
//! let events = std::iter::from_fn(move || match changes.recv_timeout(Duration::from_secs(30)) {
//!   Ok(change) => Some(Ok(change)),
//!   // Nothing for so long: the source ends, and a client that still wants it subscribes again.
//!   Err(_) => None,
//! });
//! Ok(Box::new(events))
//! ```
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
//! Where a scalar stands for a file, [`Resolvers::with_upload`] says so.
//!
//! # What it refuses in this release
//!
//! A type with type parameters, a member of a union that is no object, a field that can give the root of
//! the subscriptions, a file as an answer, and another Rust type for a file than its handle;
//! an object whose item another tree or crate holds, and any field, input member, or argument whose type
//! falls outside the built-in GraphQL scalars (`Boolean`, `Int`, `Float`, `String`, `ID`), the schema's
//! own types, and `@extern` scalars (such as wide integers, `f32`, `char`, `bytes`, sets, and maps).

use std::{
  collections::{BTreeMap, BTreeSet},
  io, iter,
  path::{Path, PathBuf},
};

use morandi_compiler::graphqlx::{
  Analysis, ApplicationId, Def, DefId, DefKind, Diagnostic, Layout, Limits, Lowering, Member,
  MemberId, Model, Namespace, Options, Resolution, Root, RootOperation, Stands, Tier, TyKind,
  TypeExprId, ValueKind,
};
use syn::parse_quote;
use tokora::diagnostic::{Diagnose as _, Location, Severity};

use crate::{
  Base, BaseForm, CodegenOptions, DiagnosticKind, Downstream, Generator, Items, Plan, Plugin,
  PluginCx, Run,
  build::{self, Directory, Failed, Schema},
  facts::canonical,
  options::is_name,
  types::{position_repr, routed_by},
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

/// The word `mark` on the field at `place` itself.
fn own(mark: Mark, place: String) -> Decided {
  Decided {
    way: mark.way,
    by: Some((mark.at, place)),
  }
}

/// What the type of `member` names, in however many lists.
fn named_by(model: &Model, member: Member<'_>) -> Option<DefId> {
  let mut ty = model.type_expr(member.ty()?).ty();
  loop {
    match model.ty(ty).kind() {
      TyKind::List(item) => ty = item,
      TyKind::Named(named) => return Some(named.def()),
      _ => return None,
    }
  }
}

/// The definitions that can give the object `root`: itself, its interfaces, and the unions of any of
/// those.
fn giving(model: &Model, root: DefId) -> BTreeSet<DefId> {
  let defs_of = |types: &[TypeExprId]| -> Vec<DefId> {
    let kinds = types
      .iter()
      .map(|&at| model.ty(model.type_expr(at).ty()).kind());
    let defs = kinds.filter_map(|kind| match kind {
      TyKind::Named(named) => Some(named.def()),
      _ => None,
    });
    defs.collect()
  };
  let mut unions: BTreeMap<DefId, Vec<DefId>> = BTreeMap::new();
  for union in model.defs() {
    for member in defs_of(model.def(union).union_members()) {
      unions.entry(member).or_default().push(union);
    }
  }
  let (mut found, mut left) = (BTreeSet::new(), vec![root]);
  while let Some(def) = left.pop() {
    if found.insert(def) {
      left.extend(defs_of(model.def(def).implements()));
      left.extend(unions.remove(&def).unwrap_or_default());
    }
  }
  found
}

/// The directive of the analysis that gives a scalar its Rust type, by a path that no directive of a
/// schema's own hides.
const EXTERN: &str = "^::core::extern";

/// What answers each field of one schema, and the plugin that writes the traits.
#[derive(Debug)]
pub struct Resolvers {
  /// Explicit call form set via [`with_calls`](Self::with_calls), if any.
  calls: Option<Calls>,
  /// Location of `@local` on `schema` / `extend schema`, if written.
  schema_local: Option<Location>,
  roots: BTreeSet<DefId>,
  /// The root of the subscriptions.
  events: Option<DefId>,
  /// What a field's type can name to give that root.
  gives_events: BTreeSet<DefId>,
  /// The fields that a method answers, and their resolved form. The served schema has the object of
  /// each: no trait is written for another, whose struct keeps its fields then.
  ways: BTreeMap<MemberId, Decided>,
  /// The word on each field that has one, of an object and of an interface. Each is judged, whether it
  /// decides anything or not.
  marks: Vec<Decided>,
  /// The definitions that the served schema has.
  reached: BTreeSet<DefId>,
  /// The scalars that stand for a file.
  uploads: BTreeSet<DefId>,
  /// The names given for such that the schema has no scalar of, each told once.
  unknown_uploads: BTreeSet<String>,
  sdl: String,
  /// How deep the brackets of `sdl` nest.
  depth: usize,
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
      gives_events: BTreeSet::new(),
      ways: BTreeMap::new(),
      marks: Vec::new(),
      reached: BTreeSet::new(),
      uploads: BTreeSet::new(),
      unknown_uploads: BTreeSet::new(),
      sdl: String::new(),
      depth: 0,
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
    all.gives_events = all
      .events
      .map_or_else(BTreeSet::new, |root| giving(model, root));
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

  /// The same, where the scalar `name` of `analysis`, which [`new`](Self::new) read, is a file that a
  /// client sends, a `morandi_reactor::UploadHandle`. The schema says that type itself, by
  /// `@extern(lang: "rust", type: "::morandi_reactor::UploadHandle")` on the scalar. What this adds is the
  /// scalar's name for the check at the start of a program, where a handle is an `Upload` otherwise.
  /// It has no other type: one whose `@extern` gives another is refused, and so is a `@repr` for it, or at
  /// a place of it.
  ///
  /// `name` is a path from the root package's own module, as `File` or `geo::File`, or the canonical
  /// name of a scalar of any package, as `^::geo::File`. It is the name of a declaration: one that a
  /// `use` brings into the module is not followed. A scalar that is not there is refused when the plugin
  /// runs.
  #[must_use]
  pub fn with_upload(mut self, analysis: &Analysis, name: &str) -> Self {
    let model = analysis.model();
    let path = if name.starts_with("^::") {
      name.to_owned()
    } else {
      let root = model.package(model.root_package()).name();
      format!("^::{root}::{}", name.strip_prefix("~::").unwrap_or(name))
    };
    let scalar = model
      .lookup(Namespace::Type, &path)
      .and_then(|def| routed_by(model, def).ok())
      .filter(|&def| model.def(def).kind() == DefKind::Scalar);
    match scalar {
      Some(scalar) => {
        if self.uploads.insert(scalar) {
          self.refuse_other_extern(model, scalar, name);
          self.refuse_other_types(model, scalar);
        }
      }
      None => {
        if self.unknown_uploads.insert(path) {
          self.reports.push(report(
            DiagnosticKind::ResolveMisuse,
            crate::tree::package_source(model, model.root_package()),
            &format!("`with_upload({name:?})` names no scalar of the schema"),
            "name a scalar where the schema declares it, as `File`, `geo::File` or `^::geo::File`: a \
             name from a `use` is not followed",
          ));
        }
      }
    }
    self
  }

  /// Refuses the scalar `scalar`, which is called `name`, where its own `@extern` gives it another type
  /// than the handle. One without any is refused wherever it is read.
  fn refuse_other_extern(&mut self, model: &Model, scalar: DefId, name: &str) {
    let def = model.def(scalar);
    let Some(own) = def.externs().find(|one| one.lang() == "rust") else {
      return;
    };
    let handle: syn::Type = parse_quote!(::morandi_reactor::UploadHandle);
    if syn::parse_str(own.r#type()).is_ok_and(|ty| canonical(&ty) == canonical(&handle)) {
      return;
    }
    let at = own
      .application()
      .map_or(def.location(), |at| model.application(at).location());
    self.reports.push(report(
      DiagnosticKind::ResolveMisuse,
      at,
      &no_file(name),
      "give the scalar the type `::morandi_reactor::UploadHandle`, or name another",
    ));
  }

  /// Refuses each `@repr` that has the file `scalar` read into another type than the handle.
  fn refuse_other_types(&mut self, model: &Model, scalar: DefId) {
    let mut refuse = |at: Location, what: &str| {
      self.reports.push(report(
        DiagnosticKind::Unsupported,
        at,
        &format!(
          "{what} stands for a file, and a file is read as the handle of one, a \
           `morandi_reactor::UploadHandle`"
        ),
        "remove the `@repr`, or take a scalar of its own for the other type",
      ));
    };
    for &at in model.schema().applications() {
      let one = model.application(at);
      if one.directive() != Resolution::Resolved(model.builtins().repr()) {
        continue;
      }
      let (mut is_rust, mut target) = (false, None);
      for argument in one.arguments() {
        match (
          model.member(argument.argument()).name(),
          model.value(argument.value()).kind(),
        ) {
          ("lang", ValueKind::String(lang)) => is_rust = lang == "rust",
          ("for", ValueKind::Type(def)) => target = routed_by(model, def).ok(),
          _ => {}
        }
      }
      if let Some(def) = target.filter(|&def| is_rust && def == scalar) {
        refuse(one.location(), &format!("`{}`", model.def(def).name()));
      }
    }
    for id in model.defs() {
      let def = model.def(id);
      for field in fields(def).chain(input_fields(def)) {
        let field = model.member(field);
        let arguments = field.arguments().into_iter().map(|at| model.member(at));
        for member in iter::once(field).chain(arguments) {
          let Some((_, at)) = position_repr(model, member) else {
            continue;
          };
          if named_by(model, member) != Some(scalar) {
            continue;
          }
          let argument = member.parent().map(|_| format!("({}:)", member.name()));
          let what = format!(
            "`{}` of `{}.{}{}`",
            model.def(scalar).name(),
            def.name(),
            field.name(),
            argument.unwrap_or_default()
          );
          refuse(at, &what);
        }
      }
    }
  }

  /// Lowers the schema to what a server is given.
  fn lower(&mut self, analysis: &Analysis) {
    let lowered = match Lowering::new().lower(analysis) {
      Ok(lowered) => lowered,
      Err(refused) => {
        // It tells nothing of an analysis with errors, which are told already, but for those that the
        // options waive.
        if refused.is_empty() {
          self.refuse_waived(analysis);
        }
        return self.reports.extend(refused.iter().cloned());
      }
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
    self.depth = lowered.nesting_depth();
  }

  /// Refuses each code that `analysis` reports as an error, once. This run comes to be only where the
  /// options waive all of them, and there is no schema to serve then.
  fn refuse_waived(&mut self, analysis: &Analysis) {
    let mut told = Vec::new();
    for one in analysis.diagnostics().iter() {
      if one.severity() != Severity::Error || told.contains(&one.code()) {
        continue;
      }
      told.push(one.code());
      self.reports.push(report(
        DiagnosticKind::ResolveMisuse,
        one.primary(),
        &format!(
          "`{}` is waived, and a schema with that error is none that a server can be given",
          one.code()
        ),
        "mend the schema, and take the code out of `CodegenOptions::with_waived`",
      ));
    }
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

    self.marks = field_marks
      .iter()
      .map(|(&field, &mark)| {
        let field = model.member(field);
        let owner = model.def(field.owner());
        own(mark, format!("`{}.{}`", owner.name(), field.name()))
      })
      .collect();

    for id in model.defs() {
      let def = model.def(id);
      if def.kind() != DefKind::Object || !self.reached.contains(&id) {
        continue;
      }
      let is_root = self.roots.contains(&id);
      let mut ifaces: Vec<DefId> = Vec::new();
      for &at in def.implements() {
        let TyKind::Named(named) = model.ty(model.type_expr(at).ty()).kind() else {
          continue;
        };
        let iface_id = named.def();
        if model.def(iface_id).kind() == DefKind::Interface && !ifaces.contains(&iface_id) {
          ifaces.push(iface_id);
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
          own(mark, format!("`{}.{}`", def.name(), field.name()))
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

  /// Whether `field` can give the root of the subscriptions: by itself, in a list, or as an object of an
  /// interface or a union. The fields of that are sources of events, which no field gives a value of, so
  /// a table of such a schema is refused as a program begins.
  fn gives_events(&self, model: &Model, field: Member<'_>) -> bool {
    named_by(model, field).is_some_and(|def| self.gives_events.contains(&def))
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

/// The fields of the input object `def`, which no plan leaves out.
#[allow(
  clippy::disallowed_methods,
  reason = "a `@repr` is judged wherever it is written"
)]
fn input_fields(def: Def<'_>) -> impl Iterator<Item = MemberId> {
  def.input_fields().into_iter()
}

/// What is said of `with_upload(name)` where the scalar is none for a file.
fn no_file(name: &str) -> String {
  format!("`with_upload({name:?})` names no scalar that can stand for a file")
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
    // A word on a field is judged wherever it stands. Any other is judged where it decides, and so where
    // a method is written.
    let deciding = self.ways.iter().filter(|&(&field, _)| {
      let owner = model.member(field).owner();
      model.def(owner).type_params().next().is_none()
        && !cx.place(owner).is_elsewhere()
        && cx.item(owner).is_some()
    });
    let deciding: Vec<_> = deciding.map(|(_, decided)| decided).collect();
    for decided in self.marks.iter().chain(deciding) {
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
    options: ours(CodegenOptions::new()),
    uploads: Vec::new(),
  }
}

/// `options` for a file that names `morandi-resolver` alone: whoever includes it depends on none of what
/// its types are made of.
fn ours(options: CodegenOptions) -> CodegenOptions {
  options
    .with_base_form(BaseForm::File)
    .with_vitrina(parse_quote!(::morandi_resolver::__private::vitrina))
    .with_packvec(parse_quote!(::morandi_resolver::__private::packvec))
    .with_text_params(Some(parse_quote!(::morandi_resolver::IntoText)))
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

/// Whether `name` is a path of a schema from its root module: names apart by `::`, after `~::`, `^::` or
/// nothing.
fn is_path(name: &str) -> bool {
  let names = name
    .strip_prefix("~::")
    .or_else(|| name.strip_prefix("^::"));
  names.unwrap_or(name).split("::").all(is_name)
}

/// The path of the source that gives the scalar of the upload at `at` its type. No file of a directory is
/// called so: one whose name begins with a dot is not read.
fn upload_source(at: usize) -> String {
  format!(".with_upload.{at}.graphql")
}

/// What the sources of the uploads came to in one analysis, each at its upload's place.
struct Uploads {
  /// The scalar that each gave its type.
  scalars: Vec<Option<DefId>>,
  /// Whether the analysis reports an error in it.
  are_refused: Vec<bool>,
}

impl Uploads {
  /// Reads the first `count` of them.
  fn of(analysis: &Analysis, count: usize) -> Self {
    let (model, sources) = (analysis.model(), analysis.sources());
    let paths: BTreeMap<String, usize> = (0..count).map(|at| (upload_source(at), at)).collect();
    let ours = model.package(model.root_package()).sources().into_iter();
    let ours = ours.filter_map(|source| {
      let at = paths.get(sources.source(source).path())?;
      Some((source.get(), *at))
    });
    let ours: BTreeMap<u32, usize> = ours.collect();

    let mut all = Self {
      scalars: vec![None; count],
      are_refused: vec![false; count],
    };
    for def in model.defs() {
      for written in model.def(def).externs().filter_map(|one| one.application()) {
        let source = model.application(written).location().source();
        if let Some(&at) = ours.get(&source) {
          all.scalars[at] = Some(def);
        }
      }
    }
    for one in analysis.diagnostics().iter() {
      if one.severity() == Severity::Error
        && let Some(&at) = ours.get(&one.primary().source())
      {
        all.are_refused[at] = true;
      }
    }
    all
  }

  /// Whether the upload at `at` is the scalar of an earlier one, by another name.
  fn is_again(&self, at: usize) -> bool {
    self.scalars[at].is_some() && self.scalars[..at].contains(&self.scalars[at])
  }
}

/// What [`graphql`] reads, and how it writes.
#[derive(Clone, Debug)]
#[must_use = "nothing is written until `write` is called"]
pub struct Build {
  dir: PathBuf,
  calls: Option<Calls>,
  options: CodegenOptions,
  /// The scalars that stand for a file.
  uploads: Vec<String>,
}

impl Build {
  /// The same, whose methods have the form of `calls`.
  pub const fn with_calls(mut self, calls: Calls) -> Self {
    self.calls = Some(calls);
    self
  }

  /// The same, whose types are written as `options` say, but for these: the form of the base is
  /// [`BaseForm::File`], the types reach vitrina and packvec through `morandi-resolver`, and `new`,
  /// `set_x` and `with_x` take any text for a text.
  pub fn with_options(mut self, options: CodegenOptions) -> Self {
    self.options = ours(options);
    self
  }

  /// The same, where the schema's scalar `name` is a file that a client sends, a
  /// `morandi_reactor::UploadHandle`. The scalar needs no `@extern`, and has none of its own for Rust. An
  /// `@extern` with that type is not the same: a program knows a handle as the scalar `Upload`, and this
  /// says the name that the schema has for it. `name` is a path as the schema's root module writes it,
  /// `File` or `geo::File`.
  /// It has no other type: a `@repr` for it, or at a place of it, is refused.
  pub fn with_upload(mut self, name: impl Into<String>) -> Self {
    let name = name.into();
    if !self.uploads.contains(&name) {
      self.uploads.push(name);
    }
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
    let wrong = self.uploads.iter().filter(|name| !is_path(name));
    let wrong: Vec<String> = wrong
      .map(|name| {
        format!(
          "error[{}]: `with_upload({name:?})` is given no path of a scalar\n  = help: name it as the \
           schema does, as `File` or `geo::File`\n",
          DiagnosticKind::ResolveMisuse.code()
        )
      })
      .collect();
    if !wrong.is_empty() {
      return Err(Failed::new(wrong.join("\n")));
    }
    // `morandi_resolver::schema!` knows the package, and so its module, by this name.
    Directory::read("schema", &self.dir, Layout::Flat, Tier::Std)
      .map_err(|error| Failed::io(format!("error: {error}"), error))
  }

  /// Builds `directory`, which has a source for each of `uploads`: what is to be written, and the schema
  /// that a server is given. Of an upload that is an earlier one by another name it gives the place, and
  /// nothing is generated then.
  fn build(
    &self,
    directory: &Directory,
    out: &Path,
    file: &str,
    uploads: &[&str],
  ) -> Result<(build::Built, String, Vec<usize>), Failed> {
    let (generator, root) = (Base::new(self.options.clone()), directory.package());
    let words = [&words(&self.options)];
    let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
    let (limits, options) = (Limits::new(), Options::new());
    let (mut sdl, mut again) = (String::new(), Vec::new());
    let built = build::on_stack(|| {
      Ok(build::build_runs(&schema, &limits, &options, out, |runs| {
        let analysis = runs.analysis();
        let found = Uploads::of(analysis, uploads.len());
        again = (0..uploads.len())
          .filter(|&at| found.is_again(at))
          .collect();
        if !again.is_empty() {
          return;
        }
        let mut resolvers = Resolvers::new(&schema, analysis, words[0]);
        if let Some(calls) = self.calls {
          resolvers = resolvers.with_calls(calls);
        }
        let model = analysis.model();
        // A scalar without its type is the fault of its name, unless an error that no run passes over
        // tells more.
        let mut errors = analysis.diagnostics().iter();
        let waived = self.options.waived();
        let is_read =
          !errors.any(|one| one.severity() == Severity::Error && !waived.contains(&one.code()));
        for (at, name) in uploads.iter().enumerate() {
          if found.are_refused[at] || (is_read && found.scalars[at].is_none()) {
            runs.report(report(
              DiagnosticKind::ResolveMisuse,
              crate::tree::package_source(model, model.root_package()),
              &no_file(name),
              "name the scalar itself, not an alias or a `use` of it: one that the schema defines, and \
               that has no `@extern` of its own for Rust",
            ));
          } else if let Some(scalar) = found.scalars[at] {
            resolvers = resolvers.with_upload(analysis, &model.canonical_name(scalar).to_string());
          }
        }
        let run = Run::new(&generator).with_plan(resolvers.plan(analysis));
        runs.run(file, run.with_plugins(&[&resolvers]));
        sdl = resolvers.sdl;
      }))
    })?;
    Ok((built, sdl, again))
  }

  fn write_all(&self, directory: &Directory, out: &Path, name: &str) -> Result<Files, Failed> {
    let file = format!("{name}.rs");
    let mut uploads: Vec<&str> = self.uploads.iter().map(String::as_str).collect();
    let (built, sdl) = loop {
      let mut directory = directory.clone();
      for (at, name) in uploads.iter().enumerate() {
        let text = format!(
          "extend scalar {name} @{EXTERN}(lang: \"rust\", type: \"::morandi_reactor::UploadHandle\")\n"
        );
        directory.add(&upload_source(at), text);
      }
      let (built, sdl, again) = self.build(&directory, out, &file, &uploads)?;
      if again.is_empty() {
        break (built, sdl);
      }
      // Two names of one scalar are one upload, and only the analysis knows that they are.
      let mut at = 0;
      uploads.retain(|_| {
        at += 1;
        !again.contains(&(at - 1))
      });
    };
    build::publish(built, &mut io::stdout())?;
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
