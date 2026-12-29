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
//! | The field | Its answer |
//! |---|---|
//! | of a root | a method: a root has no value |
//! | with arguments | a method, which is given all the parents of a level |
//! | with `@resolve` | the same; with `now: true` a plain one that is given one parent |
//! | any other | is read off the struct |
//!
//! `@resolve(blocking: true)` is a plain method that may block its thread. A blocking root is called
//! once for each parent on its level, so a root reached from a field (such as `type Payload { query: Query }`)
//! runs once per parent there, while the operation's root has one parent. In the form of
//! [`BaseForm::Package`] the directive is `^::resolver::resolve`. [`graphql`] uses the other form, in
//! which it is `@resolve`.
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
//!   let resolvers = Resolvers::new(runs.analysis(), words[0]);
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
  Analysis, Def, DefId, DefKind, Diagnostic, Layout, Limits, Lowering, MemberId, Model, Options,
  Resolution, Root, RootOperation, Stands, Tier, TyKind, ValueKind,
};
use tokora::diagnostic::Location;

use crate::{
  Base, BaseForm, CodegenOptions, DiagnosticKind, Downstream, Items, Plan, Plugin, PluginCx, Run,
  build::{self, Directory, Failed, Schema},
};

mod write;

/// The words that a schema may write, which [`Resolvers`] reads: `@resolve`.
///
/// Add them with [`Schema::with_downstreams`](build::Schema::with_downstreams). Their package is
/// `resolver`.
#[must_use]
pub fn words(options: &CodegenOptions) -> Downstream {
  Downstream::new("resolver", options).with_definitions(WORDS)
}

const WORDS: &str = r#""""
A resolver answers this field, though it has no argument.
"""
directive @resolve(
  """
  A plain function answers it, for one parent at a time.
  """
  now: Boolean! = false
  """
  A plain function answers it, which may block its thread.
  """
  blocking: Boolean! = false
) on FIELD_DEFINITION
"#;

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
  /// By a future, for a whole level.
  Later,
  /// By a plain function, for one parent.
  Now,
  /// By a plain function that may block, for a whole level.
  Blocks,
}

/// What answers each field of one schema, and the plugin that writes the traits.
#[derive(Debug)]
pub struct Resolvers {
  calls: Calls,
  roots: BTreeSet<DefId>,
  events: Option<DefId>,
  /// The fields that a method answers.
  ways: BTreeMap<MemberId, Way>,
  /// The definitions that the served schema has.
  reached: BTreeSet<DefId>,
  sdl: String,
  reports: Vec<Diagnostic>,
}

impl Resolvers {
  /// Reads `analysis`, of a schema with the [`words`] `words`. What it refuses is told when it runs.
  #[must_use]
  pub fn new(analysis: &Analysis, words: &Downstream) -> Self {
    let model = analysis.model();
    let mut all = Self {
      calls: Calls::Shared,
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
    let word = word(analysis, words);
    for id in model.defs() {
      all.read(model, model.def(id), word);
    }
    all.warn_unserved_interface_getters(model);
    all
  }

  /// The same, whose methods have the form of `calls`.
  #[must_use]
  pub const fn with_calls(mut self, calls: Calls) -> Self {
    self.calls = calls;
    self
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
  /// getter from served implementors via `@resolve` or a field with arguments.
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
                .help("read the field through the object, or remove `@resolve` from the unserved object")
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

  /// Decides who answers each field of `def`.
  fn read(&mut self, model: &Model, def: Def<'_>, word: Option<DefId>) {
    let is_root = self.roots.contains(&def.id());
    for id in fields(def) {
      let field = model.member(id);
      let written = field.applications().iter().find_map(|&at| {
        let one = model.application(at);
        let is_ours = word.is_some_and(|word| one.directive() == Resolution::Resolved(word));
        is_ours.then_some(one)
      });
      let says = |name: &str| {
        written.is_some_and(|one| {
          one.arguments().iter().any(|argument| {
            model.member(argument.argument()).name() == name
              && matches!(model.value(argument.value()).kind(), ValueKind::Bool(true))
          })
        })
      };
      let (now, blocking) = (says("now"), says("blocking"));
      let refused = match () {
        () if written.is_none() => None,
        () if def.kind() == DefKind::Interface => Some((
          "`@resolve` stands on an interface's field, and a resolver answers an object's",
          "write it on the field of each object that implements the interface",
        )),
        () if now && blocking => Some((
          "`@resolve` says both `now` and `blocking`",
          "`now` answers one parent at once, and `blocking` a whole level that takes its time",
        )),
        () if now && is_root => Some((
          "`@resolve(now: true)` stands on a root's field, which has no parent to read",
          "leave it out: a root's field has a resolver by itself",
        )),
        () => None,
      };
      if let Some((message, help)) = refused {
        let kind = DiagnosticKind::ResolveMisuse;
        self
          .reports
          .push(report(kind, field.location(), message, help));
      }
      let is_asked = is_root || written.is_some() || !field.arguments().is_empty();
      if def.kind() == DefKind::Object && is_asked {
        let way = match (now, blocking) {
          (true, _) => Way::Now,
          (_, true) => Way::Blocks,
          _ => Way::Later,
        };
        self.ways.insert(id, way);
      }
    }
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

/// The fields of `def`, one that the plan leaves out too.
#[allow(
  clippy::disallowed_methods,
  reason = "it is what decides which of them the plan leaves out"
)]
fn fields(def: Def<'_>) -> impl Iterator<Item = MemberId> {
  def.fields().into_iter()
}

/// The directive `@resolve` that `words` defines.
fn word(analysis: &Analysis, words: &Downstream) -> Option<DefId> {
  let (model, sources) = (analysis.model(), analysis.sources());
  let root = model.root_package();
  let in_file = |def: Def<'_>, package| {
    def.kind() == DefKind::Directive
      && def.name() == "resolve"
      && model.package(package).sources().into_iter().any(|source| {
        source.get() == def.location().source() && sources.source(source).path() == words.file()
      })
  };
  // Prefer a matching directive in the downstream's dependency package so a root file sharing
  // `words.file()` cannot shadow it in Package form; fall back to the root package when no
  // dependency package defines it (File form, including when an unrelated dependency shares the
  // package name).
  model
    .defs()
    .into_iter()
    .find(|&id| {
      let def = model.def(id);
      let package = model.module(def.module()).package();
      package != root && model.package(package).name() == words.package() && in_file(def, package)
    })
    .or_else(|| {
      model.defs().into_iter().find(|&id| {
        let def = model.def(id);
        let package = model.module(def.module()).package();
        package == root && in_file(def, package)
      })
    })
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
/// `@resolve` and `@rust` by these names.
#[must_use]
pub fn graphql(dir: impl Into<PathBuf>) -> Build {
  Build {
    dir: dir.into(),
    calls: Calls::Shared,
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
  calls: Calls,
  options: CodegenOptions,
}

impl Build {
  /// The same, whose methods have the form of `calls`.
  pub const fn with_calls(mut self, calls: Calls) -> Self {
    self.calls = calls;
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
      let resolvers = Resolvers::new(runs.analysis(), words[0]).with_calls(self.calls);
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
      let mut plugin = Resolvers::new(&analysis, words[0]).with_calls(calls);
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

  #[test]
  fn resolver_doc_example_shortening_scales_linearly_with_object_count() {
    let measure = |count: usize| {
      let mut text = String::from("type Query { root: Int! }\n");
      for i in 0..count {
        text.push_str(&format!("type Obj{i} {{ field: Int! @resolve }}\n"));
      }
      // Reach every object from Query so each gets a resolver trait.
      let fields: String = (0..count).map(|i| format!(" o{i}: Obj{i}")).collect();
      let text = text.replace("root: Int!", &fields);
      let options = CodegenOptions::new().with_base_form(BaseForm::File);
      let words = [&words(&options)];
      let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
        .with_files([SourceFile::new("shop.graphql", text.as_str())]);
      let generator = Base::new(options);
      let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
      let analysis = schema.analyze(&Limits::new(), &Options::new());
      let plugin = Resolvers::new(&analysis, words[0]);
      let texts = schema.bind(&analysis);
      let (output, steps) = write::counted_shorten_steps(|| {
        generate_run(
          Run::new(&generator)
            .with_plan(plugin.plan(&analysis))
            .with_plugins(&[&plugin]),
          &analysis,
          &texts,
        )
        .into_output()
      });
      assert!(
        output.file().is_some(),
        "unexpected errors: {:#?}",
        output.diagnostics()
      );
      steps
    };
    let small = measure(32);
    let large = measure(256);
    // 8x objects should scale linearly in `shorten_examples` (~8x lookups), not quadratically (~64x).
    assert!(
      small > 0 && large <= small * 10,
      "expected linear growth across 8x objects: small={small}, large={large}"
    );
  }
}
