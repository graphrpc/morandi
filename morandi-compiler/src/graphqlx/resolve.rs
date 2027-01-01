//! Name resolution: every module's scope, and the one call that resolves a path where it stands.
//!
//! # A module's scope
//!
//! The first segment of a path with no root is looked up in this order, and the first hit decides:
//!
//! 1. the generic parameters of the definition the path stands in, which the caller passes, where
//!    the segment is wanted as a type or a module, never alone as a directive's name: a parameter
//!    is a type, so it answers a lone segment where a type is wanted, and refuses one where a
//!    module is wanted or segments follow it, a directive's path included;
//! 2. the module's own declarations and its child modules;
//! 3. the module's explicit `use` bindings: named items and aliases;
//! 4. the module's glob `use` bindings: each glob gives the declarations and the child modules of
//!    the module it names, and a name two globs give to two different items is an error at the
//!    path that meets it;
//! 5. the prelude: the declarations of the root modules of `core`, `alloc` and `std`, whatever the
//!    package's tier, which hold the primitives the program writes and the second names `Int`,
//!    `Float`, `Boolean`, `String` and `ID`; and `NonZeroIN` and `NonZeroUN`, recognised by
//!    pattern, which name `core`'s `NonZero` of that primitive whatever `NonZero` names where they
//!    are written;
//! 6. last, and only where a module is wanted, which is where more segments follow or where the
//!    path is the whole of a `use` item, the names of the packages the module's package may reach:
//!    `core`, `alloc` and `std`, and its declared dependencies, never a dependency's own dependency
//!    and never its own name.
//!
//! Types and modules share one namespace, and directives have their own: a type parameter, a type
//! and a module of one name stand in each other's way, and a directive stands in none's. A constant
//! and a fragment are named among the types, and where a type is wanted a path that names one is
//! refused, as one that names a type is where a fragment is. An operation is named apart, and no
//! path names one. A later segment is looked up among the declarations and the child modules of the
//! module the segments before it name, and nowhere else: what a module's `use` items bind is the
//! module's own, and is never re-exported. How the `use` items are resolved is [`uses`]'s.
//!
//! A primitive resolves only in a package that may have its width, `core`'s widths 8 to 128 or a
//! width its integer provider gives, however the path reaches it.
//!
//! # Roots
//!
//! `~::` starts at the root module of the package the path is written in; `^::name` at the root
//! module of a package that package may reach, which no name of any scope shadows; and each `..::`
//! one module up, where `..::` above a root module names nothing.
//!
//! # What resolution costs
//!
//! Nothing of a scope is copied. A module's scope is its own declarations and child modules,
//! found by binary search in the tables the declarations hand on; its explicit `use` bindings and
//! its globs, found by range in two ordered maps keyed by the module first; and the prelude's and
//! the packages' tables, which every module shares. So a module costs its entry and its row among
//! its parent's children, each name a `use` binds one row, each module its globs name one row,
//! however many globs name it, and nothing about it grows with how deep it sits or what its parent
//! holds. A lookup costs a logarithm of those tables, and for the globs one search in each module
//! the module's globs name, which `Limits::max_globs` bounds; a path costs one lookup per segment.
//!
//! # Near misses
//!
//! A name that does not resolve gets the nearest name visible where it is written, of the
//! namespace wanted, as a "did you mean" in its help, within one budget for the whole analysis:
//! see [`near`]. [`Scopes::nearest`] answers lowering the near miss of a name among candidates it
//! holds, under the same budget and the same rules.
//!
//! A type, a constant or a fragment that another module declares under the very name needs no such
//! search: its path is the help, in place of a near miss. Each module looked into spends one
//! comparison of that budget.

mod near;
mod uses;

use core::cell::Cell;
use std::{borrow::Cow, boxed::Box, collections::BTreeMap, format, string::String, vec, vec::Vec};

use morandi_parser::graphqlx::ast::{Path, PathRoot};
use tokora::{
  SimpleSpan,
  diagnostic::{Code, Location},
  span::AsSpan,
};

use super::{
  builtin::{CORE, DIRECTIVE, TYPE, available, intrinsic, spelled, written},
  code::{DiagnosticKind, schema, validation},
  collect::refused,
  declare::{Binding, Child, Declarations, ModuleEntry},
  diagnostic::{Diagnostic, Excerpt, Message, Reporter},
  id::{DefId, ModuleId, PackageId, SourceId, Sym, dense},
  limits::Limits,
  model::{DefKind, IntPrimitive, ModelBuilder, ModuleKind, Primitive},
  package::{IntegerProvider, Layout},
  raw::HeadName,
  set::{PackageView, ROOT},
  source::SourceMap,
};

/// What a search for a near miss is offered in place of a name that is given already, and is not to be
/// proposed again: it still spends one of the budget's comparisons.
pub(crate) const GIVEN: &[u8] = &[];

/// Every module's scope, and what resolves a path written in one.
pub(crate) struct Scopes<'x> {
  /// Each module's declarations: the hand-over's bindings, sorted by module, namespace and name.
  bindings: &'x [Binding],
  /// Each module, by id.
  modules: &'x [ModuleEntry],
  /// Each module but a root module, sorted by its parent and its name.
  children: &'x [Child],
  /// Each package's root module, by the package's index.
  roots: &'x [ModuleId],
  /// Each primitive `core` materialises, with its definition, in `DefId` order, which is the
  /// order of their ranks.
  primitives: &'x [(Primitive, DefId)],
  /// Each package, by index.
  packages: Vec<PackageScope<'x>>,
  /// `core`'s `NonZero`, which `NonZeroIN` and `NonZeroUN` name.
  non_zero: Option<DefId>,
  /// Every name an explicit `use` binding binds: by module, namespace and name, then by the `use`
  /// item, in the declarations' order, and the order the item binds its names in. The first of a
  /// key's run is the one a lookup answers.
  explicit: BTreeMap<ExplicitKey, Bound>,
  /// Every glob, one row for each module and module its globs name, however many globs name it:
  /// at most `Limits::max_globs` rows a module.
  globs: BTreeMap<GlobKey, Glob>,
  /// The directory module of each file the module tree placed in a `Directory` package, by source
  /// id: where a string source written in the file starts. `None` for a package source, a file of
  /// a `Flat` package, a file the package set refused, and a file placed in no module.
  directories: Vec<Option<ModuleId>>,
  /// Each file the module tree placed in a directory module of a `Directory` package, sorted by
  /// that module, then by the file's name: what tells a string source that names a file from one
  /// that names nothing.
  files: Vec<FileName<'x>>,
  /// `Limits::max_path_segments`.
  max_segments: u32,
  /// `Limits::max_use_depth`.
  max_use_depth: u32,
  /// The near-miss comparisons the analysis may still spend, of
  /// `Limits::max_near_miss_comparisons`: spent by every search, the `use` items' and lowering's.
  near: Cell<u32>,
  /// Whether any constant definition exists in the program: guards constant checks on plain
  /// GraphQL paths.
  has_constants: bool,
  /// Whether any definition of the type namespace is no type, a constant or a fragment: guards the
  /// checks for one likewise.
  has_others: bool,
}

/// What orders the explicit `use` bindings: module, namespace, name, `use` item, and the order the
/// item binds its names in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ExplicitKey {
  /// The module the binding is in.
  module: ModuleId,
  /// The rank of the namespace it binds in.
  namespace: u8,
  /// The name it binds.
  name: Sym,
  /// The `use` item that binds it.
  item: u32,
  /// The order the item binds its names in.
  order: u32,
}

/// A module, and a module its globs name: the key of the row they share.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct GlobKey {
  /// The module whose globs they are.
  module: ModuleId,
  /// The module they name.
  target: ModuleId,
}

/// What an explicit `use` binding binds, and where the name it binds is written.
#[derive(Clone, Copy)]
struct Bound {
  target: Target,
  at: Location,
}

/// The globs of one module that name one module: where the first of them is written, the `use`
/// item that made it, and whether another item made one too. The row answers every lookup but
/// those of an item that is its only maker, whose own globs never answer its own head.
#[derive(Clone, Copy)]
struct Glob {
  at: Location,
  item: u32,
  shared: bool,
}

/// One package, as name resolution reads it.
struct PackageScope<'x> {
  /// Its name, as given.
  name: &'x [u8],
  /// How its files become modules: a string source names a directory only in the `Directory`
  /// layout.
  layout: Layout,
  /// Its integer provider, which decides the widths beyond `core`'s it may have.
  integers: Option<&'x IntegerProvider>,
  /// The supplied packages it declares and may reach, by name, each with its root module. The
  /// built-in packages it reaches without declaring them.
  dependencies: Vec<(&'x [u8], ModuleId)>,
  /// Its package source's id, which its files' ids follow.
  source: u32,
}

/// A file of a `Directory` package, as a string source that names it is told by: the module of
/// its directory, its name, the bytes after its path's last `/`, and its directory's path, the
/// bytes before that `/`, which the help quotes. Both are slices of the file's own path.
#[derive(Clone, Copy)]
struct FileName<'x> {
  module: ModuleId,
  name: &'x [u8],
  directory: &'x [u8],
}

/// What a path is wanted to name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
  /// A type: a field's, an argument's or an input field's type, a type argument, a union member,
  /// an `implements` entry, a root operation, an extension's target. A type parameter answers it;
  /// a constant does not.
  Type,
  /// A constant or a type, in a value position: both definitions in the type namespace answer it.
  TypeOrConstant,
  /// A fragment, behind the `...` of a spread.
  Fragment,
  /// A directive: an application's name, or a directive extension's target.
  Directive,
  /// A module: every segment but the last.
  Module,
}

impl Wanted {
  /// The namespace what is wanted is named in: a module's is the type namespace.
  fn namespace(self) -> u8 {
    match self {
      Self::Directive => DIRECTIVE,
      Self::Type | Self::TypeOrConstant | Self::Fragment | Self::Module => TYPE,
    }
  }

  /// What is wanted, as a message names it.
  fn noun(self) -> &'static str {
    match self {
      Self::Type => "type",
      Self::TypeOrConstant => "constant or type",
      Self::Fragment => "fragment",
      Self::Directive => "directive",
      Self::Module => "module",
    }
  }
}

/// Where a path is written, which decides the code it is refused with when it does not resolve: a
/// single segment with no root, where GraphQL has a place of this kind, keeps GraphQL's code.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Position {
  /// A field's, an argument's or an input field's type, a type argument, a default or a bound:
  /// `morandi::schema::undefined-type`.
  Type,
  /// A directive application's name: `morandi::schema::undefined-directive`.
  Directive,
  /// An extension's target: `morandi::schema::undefined-extension-target`.
  ExtensionTarget,
  /// An `implements` entry: `morandi::schema::undefined-implements-interface`.
  Implements,
  /// A union member: `morandi::schema::undefined-union-member`.
  UnionMember,
  /// A root operation's type: `morandi::schema::undefined-root-operation-type`.
  RootOperation,
  /// The type that a fragment or an inline fragment is on:
  /// `morandi::validation::fragment-spread-type-existence`.
  Condition,
  /// A type within the one that a fragment or an inline fragment is on, with the same code.
  InCondition,
  /// A variable's type, or one within it: `morandi::validation::variables-are-input-types`.
  Variable,
  /// The fragment that is spread: `morandi::validation::fragment-spread-target-defined`.
  Spread,
  /// A place GraphQL does not have: `morandi::graphqlx::unresolved-path` however the path is written.
  Other,
}

impl Position {
  /// Where what a type that stands here nests is written: a list's element, and a type argument.
  pub(crate) const fn nested(self) -> Self {
    match self {
      Self::Condition | Self::InCondition => Self::InCondition,
      Self::Variable => self,
      _ => Self::Type,
    }
  }
}

/// Which names of the type namespace a suggestion may write.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kinds {
  /// Whatever there is.
  Any,
  /// A type, and what a path goes on from.
  Types,
  /// A constant or a type, and what a path goes on from.
  Values,
  /// A fragment.
  Fragments,
  /// What a fragment may be on: an object, an interface or a union.
  Composite,
  /// A type of what is given: none that only an answer has.
  Given,
  /// A module or a package, which alone a path goes on from.
  Modules,
}

impl Kinds {
  /// Those that may stand where `wanted` is wanted at `position`.
  const fn of(wanted: Wanted, position: Position) -> Self {
    match (wanted, position) {
      (Wanted::Type, Position::Condition) => Self::Composite,
      (Wanted::Type, Position::Variable) => Self::Given,
      (Wanted::Type, _) => Self::Types,
      (Wanted::Module, _) => Self::Modules,
      (Wanted::TypeOrConstant, _) => Self::Values,
      (Wanted::Fragment, _) => Self::Fragments,
      (Wanted::Directive, _) => Self::Any,
    }
  }

  /// Whether the name of a module may be written, for a path to go on from.
  const fn modules(self) -> bool {
    !matches!(self, Self::Composite | Self::Given | Self::Fragments)
  }
}

/// One question to the resolver: where a path is written, and what is wanted of it.
pub(crate) struct Request<'r> {
  /// The module the path stands in.
  pub(crate) module: ModuleId,
  /// The source the path is written in.
  pub(crate) source: SourceId,
  pub(crate) wanted: Wanted,
  pub(crate) position: Position,
  /// The generic parameters in scope where the path stands, its definition's or the names an
  /// extension gives them, as [`params`] tables them: each spelling with its index, sorted by
  /// spelling, one row a spelling.
  pub(crate) params: &'r [ParamName<'r>],
}

/// A generic parameter in scope: its spelling and its index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ParamName<'p> {
  /// How it is spelled.
  pub(crate) spelling: &'p [u8],
  /// Its index among the definition's type parameters.
  pub(crate) index: u32,
}

/// The generic parameters spelled `written`, in order, as a [`Request`] carries them: each
/// spelling with its index, sorted by spelling, one row a spelling, the lowest index of a spelling
/// written twice. Lowering builds it once for each definition or extension, and the resolver finds
/// a path's first segment in it by binary search.
pub(crate) fn params<'r>(written: &[&'r [u8]]) -> Vec<ParamName<'r>> {
  let mut table: Vec<ParamName<'r>> = written
    .iter()
    .enumerate()
    .map(|(index, &spelling): (usize, &&'r [u8])| ParamName {
      spelling,
      index: dense(index),
    })
    .collect();
  table.sort_unstable();
  table.dedup_by_key(|row: &mut ParamName<'r>| row.spelling);
  table
}

/// What a path names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Resolved {
  /// A type or a directive.
  Def(DefId),
  /// `NonZeroIN` or `NonZeroUN`: `core`'s `NonZero`, of the primitive whose definition is
  /// `primitive`.
  NonZero(NonZeroAlias),
  /// A module.
  // Lowering asks at most whether a head names one, so only the test-support door reads which one
  // this is.
  Module(#[allow(dead_code)] ModuleId),
  /// The generic parameter in scope at this index.
  Param(u32),
  /// Nothing: why has been reported.
  Unresolved,
}

/// `core`'s `NonZero` of a primitive: [`Resolved::NonZero`]'s payload.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct NonZeroAlias {
  /// `core`'s `NonZero`.
  pub(crate) non_zero: DefId,
  /// The definition of the primitive it is of.
  pub(crate) primitive: DefId,
}

/// Result of silently checking whether a path in value position names a constant.
#[derive(Clone, Copy)]
pub(crate) enum ConstantLookup {
  /// The path names this constant.
  Found(DefId),
  /// Two globs gave an ambiguous item involving a constant.
  Ambiguous(AmbiguousConstant),
  /// The path does not name a constant.
  NotConstant,
}

/// The two glob locations for an ambiguous constant lookup.
#[derive(Clone, Copy)]
pub(crate) struct AmbiguousConstant {
  /// Where the first glob is written.
  first: Location,
  /// Where the second glob is written.
  second: Location,
  /// Where the ambiguous segment is written.
  at: Location,
  /// The index of the ambiguous segment in the path.
  segment: usize,
}

impl AmbiguousConstant {
  /// The index of the ambiguous segment in the path.
  pub(crate) const fn segment(self) -> usize {
    self.segment
  }
}

/// What a name names in the type namespace, which types and modules share, or in the directive
/// namespace.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
  /// A definition.
  Def(DefId),
  /// A module.
  Module(ModuleId),
  /// `NonZeroIN` or `NonZeroUN`: `core`'s `NonZero` of the primitive whose definition this is.
  NonZero(DefId),
}

/// Which level of a module's scope answered a lookup.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
  /// The module's own declarations and child modules.
  Declared,
  /// Its explicit `use` bindings.
  Explicit,
  /// Its globs.
  Glob,
  /// The prelude.
  Prelude,
  /// The packages its package may reach.
  Package,
}

/// What a lookup of a first segment in a module's scope found.
#[derive(Clone, Copy)]
enum Lookup {
  /// One item, at one level.
  Found(FoundTarget),
  /// Two different items two globs give, each with where its glob is written.
  Ambiguous(AmbiguousPair),
  /// Nothing.
  Missing,
}

/// One item a lookup found, and the level that answered: [`Lookup::Found`]'s payload.
#[derive(Clone, Copy)]
struct FoundTarget {
  /// The item.
  target: Target,
  /// The level of the module's scope that answered.
  level: Level,
}

/// Two different items two globs give: [`Lookup::Ambiguous`]'s and [`Why::Ambiguous`]'s payload.
#[derive(Clone, Copy)]
struct AmbiguousPair {
  /// The item the first glob found, with where that glob is written.
  first: (Target, Location),
  /// The different item the second glob gives, with where that glob is written.
  second: (Target, Location),
}

impl Lookup {
  /// Whether `self` and `other` found the same thing, at whatever level.
  fn same(self, other: Self) -> bool {
    match (self, other) {
      (Self::Found(FoundTarget { target: a, .. }), Self::Found(FoundTarget { target: b, .. })) => {
        a == b
      }
      (Self::Ambiguous(a), Self::Ambiguous(b)) => {
        a.first.0 == b.first.0 && a.second.0 == b.second.0
      }
      (Self::Missing, Self::Missing) => true,
      _ => false,
    }
  }
}

/// One lookup of a first segment in a module's scope.
#[derive(Clone, Copy)]
struct Query<'q> {
  module: ModuleId,
  name: &'q [u8],
  /// `name`'s symbol, if it has one: a name no declaration, module or `use` has is in no table.
  sym: Option<Sym>,
  namespace: u8,
  /// Whether a child module answers before a type of its name, which only an error leaves beside
  /// each other.
  module_first: bool,
  /// Whether the packages the module's package may reach answer, last.
  packages: bool,
  /// Whether only the module's declarations, its child modules and its explicit `use` bindings
  /// answer: the explicit fixpoint's lookups, which nothing resolved later can change.
  explicit_only: bool,
  /// The `use` item whose own bindings and globs do not answer: the one whose path is looked up.
  exclude: Option<u32>,
}

impl<'q> Query<'q> {
  /// A lookup of `name`, whose symbol is `sym`, in the scope of `module`, wanting `wanted`, as a
  /// path that is not a `use` item's asks it.
  fn wanting(module: ModuleId, name: &'q [u8], sym: Option<Sym>, wanted: Wanted) -> Self {
    Self {
      module,
      name,
      sym,
      namespace: wanted.namespace(),
      module_first: wanted == Wanted::Module,
      packages: wanted == Wanted::Module,
      explicit_only: false,
      exclude: None,
    }
  }
}

/// Where a path starts, as resolution reads it.
#[derive(Clone, Copy)]
pub(crate) enum Root {
  /// No root: the scope of the module the path stands in.
  Relative,
  /// `~::`.
  Package,
  /// `^::`.
  Dependency,
  /// `..::`, this many times, written here.
  Parent(ParentLevels),
  /// A root of a kind this analyzer does not know, the whole path written here.
  Unknown(Location),
}

/// `..::`, written a number of times: [`Root::Parent`]'s payload.
#[derive(Clone, Copy)]
pub(crate) struct ParentLevels {
  /// How many times.
  pub(crate) count: usize,
  /// Where it is written.
  pub(crate) at: Location,
}

/// The most bytes that a path may have where a help writes it, each `::` among them. A longer one
/// would be copied into each report that names it, and nobody reads it there.
const PATH_SHOWN: usize = 128;

/// `names`, those on a path, as a help writes them behind `sign`: `None` where that is too long for
/// a help.
fn path_shown<'n>(sign: &str, names: impl Iterator<Item = &'n [u8]> + Clone) -> Option<String> {
  // Behind each name but the last is a `::`.
  let bytes = names.clone().fold(sign.len(), |bytes: usize, name| {
    bytes.saturating_add(name.len()).saturating_add("::".len())
  });
  if bytes > PATH_SHOWN.saturating_add("::".len()) {
    return None;
  }
  let mut out = String::from(sign);
  for (index, name) in names.enumerate() {
    if index > 0 {
      out.push_str("::");
    }
    out.push_str(&format!("{}", Excerpt(name)));
  }
  Some(out)
}

/// How a module names a type.
pub(crate) enum Spelled {
  /// By this path.
  Path(String),
  /// By a path that is too long for a help.
  Longer,
}

/// One segment of a path: its spelling and where it is written.
#[derive(Clone, Copy)]
pub(crate) struct Segment<'p> {
  pub(crate) name: &'p [u8],
  pub(crate) at: Location,
}

/// What a later segment is looked up in, as a message names it.
#[derive(Clone, Copy)]
enum Within<'p> {
  /// The module the segment before names, spelled so.
  After(&'p [u8]),
  /// The root module of the package the path is written in, which `~::` names.
  Own,
  /// The module `..::` names.
  Parent,
}

/// Why a path does not resolve.
#[derive(Clone, Copy)]
enum Why<'p> {
  /// Nothing of the name is in the scope of `module`, where the path stands.
  NotInScope(ModuleWanted),
  /// Nothing of the name, in either namespace, is in the scope of `module`, nor is a package it
  /// may reach named so: a `use` item's path of one segment.
  NothingInScope(ModuleId),
  /// `module`, which the path names `within`, declares nothing of the name.
  NotIn(NotInModule<'p>),
  /// `module`, which the path names `within`, declares nothing of the name in either namespace:
  /// the last segment of a `use` item's path.
  NotDeclared(ModuleWithin<'p>),
  /// The name names `found`, which is not what is wanted.
  WrongKind(KindMismatch),
  /// The name is a generic parameter, and segments follow it.
  ParamNotModule,
  /// The name is a generic parameter, alone where a module is wanted.
  ParamAsModule,
  /// `..::` above a root module.
  AboveRoot,
  /// `^::name`, or a first segment where a module is wanted, names no package the path's package
  /// may reach.
  UnknownPackage,
  /// A primitive whose width the path's package may not have.
  Unavailable(Primitive),
  /// Two globs give the name two different items, each with where its glob is written.
  Ambiguous(AmbiguousPair),
  /// More segments than `Limits::max_path_segments`: this many.
  TooLong(usize),
  /// A `use` item's groups nested deeper than `Limits::max_use_depth`: this deep.
  TooDeep(u32),
  /// `^::*`, which names no module.
  PackageGlob,
  /// A string source that is a URL.
  Url,
  /// A string source in a package of the `Flat` layout, whose one module is its root.
  Flat,
  /// A string source that neither starts with `./` or `../` nor is a URL.
  NotRelative,
  /// A string source that climbs out of its package's root directory.
  Outside,
  /// A string source that names no directory of its package that is a module.
  NoDirectory,
  /// A string source that names a file of its package, which is in this directory, relative to
  /// the package's root.
  File(&'p [u8]),
  /// A string source that names its package's root module and binds no name with `as`.
  Unnamed,
  /// A root, a prefix or a tree of a kind this analyzer does not know.
  Unknown,
}

/// A module the name is not in the scope of: [`Why::NotInScope`]'s payload.
#[derive(Clone, Copy)]
struct ModuleWanted {
  /// The module, where the path stands.
  module: ModuleId,
  /// What is wanted.
  wanted: Wanted,
}

/// A module that declares nothing of the name: [`Why::NotIn`]'s payload.
#[derive(Clone, Copy)]
struct NotInModule<'p> {
  /// The module.
  module: ModuleId,
  /// How the path names it.
  within: Within<'p>,
  /// What is wanted.
  wanted: Wanted,
}

/// A module that declares nothing of the name in either namespace: [`Why::NotDeclared`]'s
/// payload.
#[derive(Clone, Copy)]
struct ModuleWithin<'p> {
  /// The module.
  module: ModuleId,
  /// How the path names it.
  within: Within<'p>,
}

/// A name that names what is not wanted: [`Why::WrongKind`]'s payload.
#[derive(Clone, Copy)]
struct KindMismatch {
  /// What the name names.
  found: Target,
  /// What is wanted.
  wanted: Wanted,
}

/// A path that does not resolve: where, what is written there, and why.
struct Failure<'p> {
  at: Location,
  name: &'p [u8],
  why: Why<'p>,
  /// Whether the path is one segment with no root, which keeps GraphQL's code where GraphQL has
  /// its place.
  single: bool,
}

/// Where a reading of a written path failed, and why, whatever the reading wanted there: what
/// [`Scopes::resolve_reading`] keeps of a path read two ways, so that a failure both readings meet
/// is said once.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Failed {
  /// Where the failure is: the segment, or the root, that does not resolve; for a path too long,
  /// its first segment, which both readings share, though each reports over the segments it reads.
  at: Location,
  /// Why.
  reason: Reason,
}

/// [`Why`]'s kind, without what it carries: why a path does not resolve, whatever was wanted where
/// it does not. Each variant is the [`Why`] of its name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reason {
  NotInScope,
  NothingInScope,
  NotIn,
  NotDeclared,
  WrongKind,
  ParamNotModule,
  ParamAsModule,
  AboveRoot,
  UnknownPackage,
  Unavailable,
  Ambiguous,
  TooLong,
  TooDeep,
  PackageGlob,
  Url,
  Flat,
  NotRelative,
  Outside,
  NoDirectory,
  File,
  Unnamed,
  Unknown,
}

impl Why<'_> {
  /// Its kind, without what it carries.
  const fn reason(&self) -> Reason {
    match self {
      Self::NotInScope(_) => Reason::NotInScope,
      Self::NothingInScope(_) => Reason::NothingInScope,
      Self::NotIn(_) => Reason::NotIn,
      Self::NotDeclared(_) => Reason::NotDeclared,
      Self::WrongKind(_) => Reason::WrongKind,
      Self::ParamNotModule => Reason::ParamNotModule,
      Self::ParamAsModule => Reason::ParamAsModule,
      Self::AboveRoot => Reason::AboveRoot,
      Self::UnknownPackage => Reason::UnknownPackage,
      Self::Unavailable(_) => Reason::Unavailable,
      Self::Ambiguous(_) => Reason::Ambiguous,
      Self::TooLong(_) => Reason::TooLong,
      Self::TooDeep(_) => Reason::TooDeep,
      Self::PackageGlob => Reason::PackageGlob,
      Self::Url => Reason::Url,
      Self::Flat => Reason::Flat,
      Self::NotRelative => Reason::NotRelative,
      Self::Outside => Reason::Outside,
      Self::NoDirectory => Reason::NoDirectory,
      Self::File(_) => Reason::File,
      Self::Unnamed => Reason::Unnamed,
      Self::Unknown => Reason::Unknown,
    }
  }
}

/// The scopes of every module of `declarations`, whose packages are `packages`, in id order and
/// numbered by `sources`, with each package's resolved `dependencies`: every module's declarations
/// and child modules, and every `use` item resolved, reporting what does not resolve and what
/// collides. Reports too, as a warning, every type a supplied package declares with the name of a
/// primitive of the prelude.
pub(crate) fn scopes<'x>(
  packages: &'x [PackageView<'_>],
  sources: &SourceMap,
  dependencies: &[Vec<PackageId>],
  declarations: &'x Declarations<'_, '_>,
  limits: &Limits,
  builder: &mut ModelBuilder,
  reporter: &mut Reporter,
) -> Scopes<'x> {
  let roots: &'x [ModuleId] = declarations.roots.as_slice();
  let mut scoped: Vec<PackageScope<'x>> = Vec::with_capacity(packages.len());
  for (index, view) in packages.iter().enumerate() {
    let mut reached: Vec<(&'x [u8], ModuleId)> = Vec::new();
    for dependency in &dependencies[index] {
      let at = dependency.get() as usize;
      // A built-in package is reached by its name whether or not it is declared.
      if at >= ROOT {
        reached.push((packages[at].name, roots[at]));
      }
    }
    reached.sort_unstable_by(|a: &(&[u8], ModuleId), b: &(&[u8], ModuleId)| a.0.cmp(b.0));
    scoped.push(PackageScope {
      name: view.name,
      layout: view.layout,
      integers: view.integers,
      dependencies: reached,
      source: sources.package_sources(index).start(),
    });
  }

  let mut scopes = Scopes {
    bindings: declarations.names.as_slice(),
    modules: declarations.modules.as_slice(),
    children: declarations.children.as_slice(),
    roots,
    primitives: declarations.primitives.as_slice(),
    packages: scoped,
    non_zero: None,
    explicit: BTreeMap::new(),
    globs: BTreeMap::new(),
    directories: Vec::new(),
    files: Vec::new(),
    max_segments: limits.max_path_segments(),
    max_use_depth: limits.max_use_depth(),
    near: Cell::new(limits.max_near_miss_comparisons()),
    has_constants: declarations.has_constants,
    has_others: declarations.has_constants || declarations.has_fragments,
  };
  let non_zero: Option<DefId> = builder
    .find(b"NonZero")
    .and_then(|sym: Sym| scopes.def(roots[CORE], TYPE, sym));
  scopes.non_zero = non_zero;
  let (directories, files) = scopes.file_tables(packages, sources, builder);
  scopes.directories = directories;
  scopes.files = files;
  scopes.shadowed(builder, reporter);
  uses::resolve(&mut scopes, declarations, limits, builder, reporter);
  scopes
}

impl<'x> Scopes<'x> {
  /// The directory module of every file the module tree placed in a `Directory` package, by source
  /// id, and those files by module and name: the tables a string source is resolved against.
  ///
  /// A file the package set refused, by the predicate item collection places files by, is in
  /// neither table, nor is a file whose directory is no module: such a file is no start of a
  /// string source and no file one can name. Every other file's path is read once, split at its
  /// last `/`, and its directories are walked down from its package's root module, one child
  /// module per name, as the module tree placed the file. The rows are then sorted by module and
  /// name, an order that rests on nothing else. The sort reads names, a comparison no more of two
  /// than the shorter holds, so it reads at most a logarithm of the file count times the names'
  /// total length, and building the tables costs at most that logarithm times the paths' total
  /// length.
  fn file_tables(
    &self,
    packages: &'x [PackageView<'_>],
    sources: &SourceMap,
    names: &ModelBuilder,
  ) -> (Vec<Option<ModuleId>>, Vec<FileName<'x>>) {
    let mut directories: Vec<Option<ModuleId>> = vec![None; sources.len() as usize];
    let mut files: Vec<FileName<'x>> = Vec::new();
    for (index, view) in packages.iter().enumerate() {
      if view.layout != Layout::Directory {
        continue;
      }
      let first = sources.package_sources(index).start() as usize + 1;
      for (offset, file) in view.files.iter().enumerate() {
        if refused(&view.files, offset) {
          continue;
        }
        let path: &'x [u8] = file.path;
        let (directory, name) = match path.iter().rposition(|byte: &u8| *byte == b'/') {
          Some(cut) => (&path[..cut], &path[cut + 1..]),
          None => (&path[..0], path),
        };
        let Some(module) = self.directory_module(names, index, directory) else {
          continue;
        };
        if let Some(slot) = directories.get_mut(first + offset) {
          *slot = Some(module);
        }
        files.push(FileName {
          module,
          name,
          directory,
        });
      }
    }
    files.sort_unstable_by(|a: &FileName<'x>, b: &FileName<'x>| {
      a.module.cmp(&b.module).then_with(|| a.name.cmp(b.name))
    });
    (directories, files)
  }

  /// The path, relative to its package's root, of the directory of the file named `name` in the
  /// directory whose module is `module`: `None` when no file of that directory is named so.
  fn named_file(&self, module: ModuleId, name: &[u8]) -> Option<&'x [u8]> {
    let at = self
      .files
      .binary_search_by(|file: &FileName<'x>| {
        file.module.cmp(&module).then_with(|| file.name.cmp(name))
      })
      .ok()?;
    Some(self.files[at].directory)
  }

  /// The module of `directory`, a directory of the package at `package`: its names joined by `/`,
  /// none for the package's root directory, walked down from its root module. `None` when a name
  /// names no child module, or one that only an inline `mod` declares, where no file is placed.
  fn directory_module(
    &self,
    names: &ModelBuilder,
    package: usize,
    directory: &[u8],
  ) -> Option<ModuleId> {
    let mut module = self.roots[package];
    if directory.is_empty() {
      return Some(module);
    }
    for name in directory.split(|byte: &u8| *byte == b'/') {
      module = self.child(module, names.find(name)?)?;
    }
    (self.modules[module.get() as usize].kind == ModuleKind::Directory).then_some(module)
  }

  /// The directory module of the file `source`, when it is a file of a `Directory` package placed
  /// in one.
  fn directory_of(&self, source: SourceId) -> Option<ModuleId> {
    self
      .directories
      .get(source.get() as usize)
      .copied()
      .flatten()
  }
}

impl Scopes<'_> {
  /// Resolves `path`, written where `request` says: what it names, or `Resolved::Unresolved` once
  /// why is reported through `reporter`. A single segment with no root that names nothing, or names
  /// what its place does not want, is reported with GraphQL's code for `request`'s position where
  /// GraphQL has one, and every other path with `morandi::graphqlx::unresolved-path`, or
  /// `unknown-package` for a package it may not reach.
  pub(crate) fn resolve<S: AsRef<[u8]>>(
    &self,
    names: &ModelBuilder,
    reporter: &mut Reporter,
    request: &Request<'_>,
    path: &Path<S>,
  ) -> Resolved {
    let mut segments: Vec<Segment<'_>> = Vec::with_capacity(path.segments().len());
    let root = digest(path, request.source, &mut segments);
    self.resolve_segments(names, reporter, request, root, &segments)
  }

  /// Resolves the path `root` and `segments` spell as [`resolve`](Self::resolve) does, in silence:
  /// nothing is reported, and no near miss is looked for. What `request` wants alone is answered: a
  /// module where a type is wanted is `Resolved::Unresolved`.
  pub(crate) fn resolve_segments_silent(
    &self,
    names: &ModelBuilder,
    request: &Request<'_>,
    root: Root,
    segments: &[Segment<'_>],
  ) -> Resolved {
    self
      .walk(names, request, root, segments)
      .unwrap_or(Resolved::Unresolved)
  }

  /// What `path`, the name of a head written where `request` says, which wants a type, resolves to
  /// as a type, and what it names at all, in silence: what to say of a name that is no type turns
  /// on the type expected of the value, which is not known here.
  ///
  /// A module and a definition of one name in one module are refused where they are declared, and
  /// the definition is answered, as it is everywhere no module is wanted: so a constant is asked
  /// about before a module.
  pub(crate) fn resolve_head<S: AsRef<[u8]>>(
    &self,
    names: &ModelBuilder,
    request: &Request<'_>,
    path: &Path<S>,
  ) -> (Resolved, HeadName) {
    let mut segments: Vec<Segment<'_>> = Vec::with_capacity(path.segments().len());
    let root = digest(path, request.source, &mut segments);
    let resolved = self.resolve_segments_silent(names, request, root, &segments);
    if resolved != Resolved::Unresolved || matches!(root, Root::Unknown(_)) {
      return (resolved, HeadName::Type);
    }
    let param = match (root, segments.first()) {
      (Root::Relative, Some(first)) => param(request.params, first.name),
      _ => None,
    };
    let constant = self.resolve_constant_silent(names, request.module, root, &segments, param);
    if !matches!(constant, ConstantLookup::NotConstant) {
      return (resolved, HeadName::Constant);
    }
    let module = Request {
      wanted: Wanted::Module,
      ..*request
    };
    let named = match self.resolve_segments_silent(names, &module, root, &segments) {
      Resolved::Module(_) => HeadName::Module,
      _ => HeadName::Nothing,
    };
    (resolved, named)
  }

  /// Resolves the path `root` and `segments` spell, as [`resolve`](Self::resolve) does.
  pub(crate) fn resolve_segments(
    &self,
    names: &ModelBuilder,
    reporter: &mut Reporter,
    request: &Request<'_>,
    root: Root,
    segments: &[Segment<'_>],
  ) -> Resolved {
    self.resolve_reading(names, reporter, request, root, segments, &mut None)
  }

  /// Resolves the path `root` and `segments` spell, as [`resolve`](Self::resolve) does, as one of
  /// two readings of one written path: `failed` is where and why the other reading failed, if it
  /// did. A failure at that place for that reason was the other reading's to report, and is not
  /// reported again; any other failure is reported, and kept in `failed` when it holds none.
  pub(crate) fn resolve_reading(
    &self,
    names: &ModelBuilder,
    reporter: &mut Reporter,
    request: &Request<'_>,
    root: Root,
    segments: &[Segment<'_>],
    failed: &mut Option<Failed>,
  ) -> Resolved {
    match self.walk(names, request, root, segments) {
      Ok(resolved) => resolved,
      Err(failure) => {
        // A path too long is reported over the segments its reading reads, a prefix's span ending
        // a segment before the whole path's: one path, so one place, its first segment.
        let at = match failure.why {
          Why::TooLong(_) => segments
            .first()
            .map_or(failure.at, |first: &Segment<'_>| first.at),
          _ => failure.at,
        };
        let this = Failed {
          at,
          reason: failure.why.reason(),
        };
        if *failed != Some(this) {
          self.report(names, reporter, request, &failure, None);
          if failed.is_none() {
            *failed = Some(this);
          }
        }
        Resolved::Unresolved
      }
    }
  }

  /// Reports why the path `root` and `segments` spell, which names nothing where `request` says,
  /// does not resolve, as [`resolve`](Self::resolve) does, with `note` after the help.
  pub(crate) fn report_unresolved(
    &self,
    names: &ModelBuilder,
    reporter: &mut Reporter,
    request: &Request<'_>,
    root: Root,
    segments: &[Segment<'_>],
    note: &str,
  ) {
    if let Err(failure) = self.walk(names, request, root, segments) {
      self.report(names, reporter, request, &failure, Some(note));
    }
  }

  /// What the path `root` and `segments` spell names where `request` says, or why it names nothing.
  ///
  /// A failure travels boxed, so a path that resolves moves no more than its answer and one that
  /// does not costs one allocation.
  fn walk<'p>(
    &self,
    names: &ModelBuilder,
    request: &Request<'_>,
    root: Root,
    segments: &[Segment<'p>],
  ) -> Result<Resolved, Box<Failure<'p>>> {
    let package = self.package_of(request.module);
    let (Some(&first), Some(&last)) = (segments.first(), segments.last()) else {
      // A parsed path holds a segment at least, so a path of none is never asked about.
      return Ok(Resolved::Unresolved);
    };
    if segments.len() > self.max_segments as usize {
      let at = joined(first.at, last.at);
      return Err(Box::new(Failure {
        at,
        name: first.name,
        why: Why::TooLong(segments.len()),
        single: false,
      }));
    }
    let rest = &segments[1..];
    let (start, after, within): (ModuleId, &[Segment<'p>], Within<'p>) = match root {
      Root::Relative => {
        // What the first segment is wanted as: what the request wants when it is the only one,
        // and a module when segments follow it, whatever the last of them is wanted as.
        let wanted = if rest.is_empty() {
          request.wanted
        } else {
          Wanted::Module
        };
        // A generic parameter is a type: in scope where a type or a module is wanted, and never
        // for a lone directive's name.
        if wanted != Wanted::Directive
          && let Some(index) = param(request.params, first.name)
        {
          return if !rest.is_empty() {
            Err(failure(first, Why::ParamNotModule, false))
          } else if matches!(wanted, Wanted::Type | Wanted::TypeOrConstant) {
            Ok(Resolved::Param(index))
          } else {
            Err(failure(first, Why::ParamAsModule, false))
          };
        }
        let query = Query::wanting(request.module, first.name, names.find(first.name), wanted);
        match self.lookup(query) {
          Lookup::Found(FoundTarget { target, .. }) if rest.is_empty() => {
            return self
              .finish(names, target, wanted, package)
              .map_err(|why: Why<'static>| failure(first, why, true));
          }
          Lookup::Found(FoundTarget {
            target: Target::Module(module),
            ..
          }) => (module, rest, Within::After(first.name)),
          Lookup::Found(FoundTarget { target: found, .. }) => {
            let why = Why::WrongKind(KindMismatch {
              found,
              wanted: Wanted::Module,
            });
            return Err(failure(first, why, false));
          }
          Lookup::Ambiguous(pair) => {
            let why = Why::Ambiguous(pair);
            return Err(failure(first, why, rest.is_empty()));
          }
          Lookup::Missing => {
            let why = Why::NotInScope(ModuleWanted {
              module: request.module,
              wanted,
            });
            return Err(failure(first, why, rest.is_empty()));
          }
        }
      }
      Root::Package => (self.roots[package], segments, Within::Own),
      Root::Dependency => {
        let Some(module) = self.package_root(package, first.name) else {
          return Err(failure(first, Why::UnknownPackage, false));
        };
        if rest.is_empty() {
          return self
            .finish(names, Target::Module(module), request.wanted, package)
            .map_err(|why: Why<'static>| failure(first, why, false));
        }
        (module, rest, Within::After(first.name))
      }
      Root::Parent(ParentLevels { count, at }) => match self.up(request.module, count) {
        Some(module) => (module, segments, Within::Parent),
        None => {
          return Err(Box::new(Failure {
            at,
            name: b"..",
            why: Why::AboveRoot,
            single: false,
          }));
        }
      },
      Root::Unknown(at) => {
        return Err(Box::new(Failure {
          at,
          name: first.name,
          why: Why::Unknown,
          single: false,
        }));
      }
    };
    self.later(names, request.wanted, package, start, after, within)
  }

  /// What the segments `after` name below `module`, which the path names `within`: each but the
  /// last a child module of the one before, and the last what `wanted` asks for, among the
  /// declarations and the child modules of the module before it. A failure travels boxed, as
  /// [`walk`](Self::walk)'s does.
  fn later<'p>(
    &self,
    names: &ModelBuilder,
    wanted: Wanted,
    package: usize,
    mut module: ModuleId,
    after: &[Segment<'p>],
    mut within: Within<'p>,
  ) -> Result<Resolved, Box<Failure<'p>>> {
    for (offset, &segment) in after.iter().enumerate() {
      let sym = names.find(segment.name);
      if offset + 1 == after.len() {
        let found = sym.and_then(|sym: Sym| {
          self.declared(module, wanted.namespace(), sym, wanted == Wanted::Module)
        });
        return match found {
          Some(target) => self
            .finish(names, target, wanted, package)
            .map_err(|why: Why<'static>| failure(segment, why, false)),
          None => {
            let why = Why::NotIn(NotInModule {
              module,
              within,
              wanted,
            });
            Err(failure(segment, why, false))
          }
        };
      }
      match sym.and_then(|sym: Sym| self.declared(module, TYPE, sym, true)) {
        Some(Target::Module(child)) => {
          module = child;
          within = Within::After(segment.name);
        }
        Some(found) => {
          let why = Why::WrongKind(KindMismatch {
            found,
            wanted: Wanted::Module,
          });
          return Err(failure(segment, why, false));
        }
        None => {
          let why = Why::NotIn(NotInModule {
            module,
            within,
            wanted: Wanted::Module,
          });
          return Err(failure(segment, why, false));
        }
      }
    }
    // Only a path of no segment after its root reaches here, and a parsed path has one.
    Ok(Resolved::Unresolved)
  }

  /// `target`, which a path names in `package`, as `wanted` wants it, or why it is not: of
  /// another kind, or a primitive whose width the package may not have.
  fn finish(
    &self,
    names: &ModelBuilder,
    target: Target,
    wanted: Wanted,
    package: usize,
  ) -> Result<Resolved, Why<'static>> {
    match (target, wanted) {
      (Target::Def(def), Wanted::Type) => {
        if self.no_type(names, def) {
          return Err(Why::WrongKind(KindMismatch {
            found: target,
            wanted,
          }));
        }
        self.usable(def, package)?;
        Ok(Resolved::Def(def))
      }
      (Target::Def(def), Wanted::TypeOrConstant)
        if self.has_others && names.def_kind(def) == Some(DefKind::Fragment) =>
      {
        Err(Why::WrongKind(KindMismatch {
          found: target,
          wanted,
        }))
      }
      (Target::Def(def), Wanted::TypeOrConstant | Wanted::Directive) => {
        self.usable(def, package)?;
        Ok(Resolved::Def(def))
      }
      (Target::Def(def), Wanted::Fragment) if names.def_kind(def) == Some(DefKind::Fragment) => {
        Ok(Resolved::Def(def))
      }
      (Target::NonZero(primitive), Wanted::Type | Wanted::TypeOrConstant) => {
        self.usable(primitive, package)?;
        match self.non_zero {
          Some(non_zero) => Ok(Resolved::NonZero(NonZeroAlias {
            non_zero,
            primitive,
          })),
          // The prelude answers `NonZeroIN` only while `core` has `NonZero`, as it always does.
          None => Err(Why::WrongKind(KindMismatch {
            found: target,
            wanted,
          })),
        }
      }
      (Target::Module(module), Wanted::Module) => Ok(Resolved::Module(module)),
      (found, wanted) => Err(Why::WrongKind(KindMismatch { found, wanted })),
    }
  }

  /// Whether `def`, a definition of the type namespace, is no type: a constant or a fragment.
  fn no_type(&self, names: &ModelBuilder, def: DefId) -> bool {
    self.has_others
      && matches!(
        names.def_kind(def),
        Some(DefKind::Constant | DefKind::Fragment)
      )
  }

  /// Whether a suggestion of `kinds` may write the name of `target`.
  fn may_stand(&self, names: &ModelBuilder, target: Target, kinds: Kinds) -> bool {
    let def = match target {
      Target::Def(def) => def,
      Target::Module(_) => return kinds.modules(),
      Target::NonZero(_) => {
        return !matches!(kinds, Kinds::Composite | Kinds::Modules | Kinds::Fragments);
      }
    };
    match kinds {
      Kinds::Any => true,
      Kinds::Types => !self.no_type(names, def),
      Kinds::Values => !(self.has_others && names.def_kind(def) == Some(DefKind::Fragment)),
      Kinds::Fragments => names.def_kind(def) == Some(DefKind::Fragment),
      Kinds::Composite => matches!(
        names.def_kind(def),
        Some(DefKind::Object | DefKind::Interface | DefKind::Union)
      ),
      Kinds::Given => {
        !self.no_type(names, def)
          && !matches!(
            names.def_kind(def),
            Some(DefKind::Object | DefKind::Interface)
          )
      }
      Kinds::Modules => false,
    }
  }

  /// Whether the package at `package` may have `def`: any definition but a primitive whose width
  /// neither `core` nor the package's integer provider gives.
  fn usable(&self, def: DefId, package: usize) -> Result<(), Why<'static>> {
    match self.primitive_of(def) {
      Some(primitive) if !available(primitive, self.packages[package].integers) => {
        Err(Why::Unavailable(primitive))
      }
      _ => Ok(()),
    }
  }

  /// What `query`'s name names in its module's scope, level by level, the first that has it
  /// deciding: the module's own declarations and child modules, its explicit `use` bindings, its
  /// globs, the prelude, and, where the query asks, the packages its package may reach.
  fn lookup(&self, query: Query<'_>) -> Lookup {
    if let Some(sym) = query.sym {
      if let Some(target) = self.declared(query.module, query.namespace, sym, query.module_first) {
        return Lookup::Found(FoundTarget {
          target,
          level: Level::Declared,
        });
      }
      if let Some(bound) = self.bound(query.module, query.namespace, sym, query.exclude) {
        return Lookup::Found(FoundTarget {
          target: bound.target,
          level: Level::Explicit,
        });
      }
    }
    if query.explicit_only {
      return Lookup::Missing;
    }
    if let Some(sym) = query.sym {
      let globbed = self.globbed(
        query.module,
        query.namespace,
        sym,
        query.module_first,
        query.exclude,
      );
      if !matches!(globbed, Lookup::Missing) {
        return globbed;
      }
    }
    if let Some(target) = self.prelude(query.namespace, query.sym, query.name) {
      return Lookup::Found(FoundTarget {
        target,
        level: Level::Prelude,
      });
    }
    if query.packages
      && query.namespace == TYPE
      && let Some(root) = self.package_root(self.package_of(query.module), query.name)
    {
      return Lookup::Found(FoundTarget {
        target: Target::Module(root),
        level: Level::Package,
      });
    }
    Lookup::Missing
  }

  /// The first explicit `use` binding of `module` that binds `sym` in `namespace`, but those of the
  /// `use` item `exclude`.
  fn bound(
    &self,
    module: ModuleId,
    namespace: u8,
    sym: Sym,
    exclude: Option<u32>,
  ) -> Option<Bound> {
    self
      .explicit
      .range(
        ExplicitKey {
          module,
          namespace,
          name: sym,
          item: 0,
          order: 0,
        }..=ExplicitKey {
          module,
          namespace,
          name: sym,
          item: u32::MAX,
          order: u32::MAX,
        },
      )
      .find(|(key, _): &(&ExplicitKey, &Bound)| Some(key.item) != exclude)
      .map(|(_, bound): (&ExplicitKey, &Bound)| *bound)
  }

  /// What the globs of `module`, but those only the `use` item `exclude` made, give `sym` in
  /// `namespace`: what each module they name declares so, as `declared` answers it. A module has
  /// one row for each module its globs name, at most `Limits::max_globs`, so a lookup searches at
  /// most that many modules.
  fn globbed(
    &self,
    module: ModuleId,
    namespace: u8,
    sym: Sym,
    module_first: bool,
    exclude: Option<u32>,
  ) -> Lookup {
    let mut first: Option<(Target, Location)> = None;
    let from = GlobKey {
      module,
      target: ModuleId::new(0),
    };
    let to = GlobKey {
      module,
      target: ModuleId::new(u32::MAX),
    };
    for (&GlobKey { target, .. }, glob) in self.globs.range(from..=to) {
      if !glob.shared && Some(glob.item) == exclude {
        continue;
      }
      let Some(found) = self.declared(target, namespace, sym, module_first) else {
        continue;
      };
      match first {
        None => first = Some((found, glob.at)),
        Some((seen, seen_at)) if seen != found => {
          return Lookup::Ambiguous(AmbiguousPair {
            first: (seen, seen_at),
            second: (found, glob.at),
          });
        }
        Some(_) => {}
      }
    }
    match first {
      Some((target, _)) => Lookup::Found(FoundTarget {
        target,
        level: Level::Glob,
      }),
      None => Lookup::Missing,
    }
  }

  /// What `module` itself declares as `sym` in `namespace`: a definition, or, in the type
  /// namespace, a child module. A module and a type of one name in one module are refused where
  /// they are declared, and the one that fits is answered: the module where `module_wanted`, and
  /// otherwise the type.
  fn declared(
    &self,
    module: ModuleId,
    namespace: u8,
    sym: Sym,
    module_wanted: bool,
  ) -> Option<Target> {
    let def = self.def(module, namespace, sym).map(Target::Def);
    if namespace != TYPE {
      return def;
    }
    match (def, self.child(module, sym).map(Target::Module)) {
      (Some(_), Some(child)) if module_wanted => Some(child),
      (def, child) => def.or(child),
    }
  }

  /// The definition `module` declares as `sym` in `namespace`.
  fn def(&self, module: ModuleId, namespace: u8, sym: Sym) -> Option<DefId> {
    let at = self
      .bindings
      .binary_search_by_key(&(module, namespace, sym), |binding: &Binding| {
        (binding.module, binding.namespace, binding.name)
      })
      .ok()?;
    Some(self.bindings[at].def)
  }

  /// The child module of `parent` named `sym`.
  fn child(&self, parent: ModuleId, sym: Sym) -> Option<ModuleId> {
    let at = self
      .children
      .binary_search_by_key(&(parent, sym), |child: &Child| (child.parent, child.name))
      .ok()?;
    Some(self.children[at].module)
  }

  /// What `module` itself declares, in both namespaces: its run of the bindings, found by two
  /// binary searches.
  fn bindings_of(&self, module: ModuleId) -> &[Binding] {
    let from = self
      .bindings
      .partition_point(|binding: &Binding| binding.module < module);
    let to = self
      .bindings
      .partition_point(|binding: &Binding| binding.module <= module);
    &self.bindings[from..to]
  }

  /// The child modules of `module`: its run of the children, found by two binary searches.
  fn children_of(&self, module: ModuleId) -> &[Child] {
    let from = self
      .children
      .partition_point(|child: &Child| child.parent < module);
    let to = self
      .children
      .partition_point(|child: &Child| child.parent <= module);
    &self.children[from..to]
  }

  /// What the prelude names `name`, whose symbol is `sym`, in `namespace`: a declaration of the
  /// root module of `core`, `alloc` or `std`, in that order, or `NonZeroIN` or `NonZeroUN`, which
  /// name `core`'s `NonZero` of a materialised primitive.
  fn prelude(&self, namespace: u8, sym: Option<Sym>, name: &[u8]) -> Option<Target> {
    if let Some(sym) = sym {
      for &root in self.roots.iter().take(ROOT) {
        if let Some(def) = self.def(root, namespace, sym) {
          return Some(Target::Def(def));
        }
      }
    }
    if namespace != TYPE || self.non_zero.is_none() || !name.starts_with(b"NonZero") {
      return None;
    }
    // Only the `NonZero` pattern writes a primitive with a name that begins so.
    let primitive = written(name)?;
    self.primitive(primitive).map(Target::NonZero)
  }

  /// The root module of the package `name` names from the package at `package`: `core`, `alloc`
  /// or `std`, or one of its declared dependencies.
  fn package_root(&self, package: usize, name: &[u8]) -> Option<ModuleId> {
    if let Some(index) = self
      .packages
      .iter()
      .take(ROOT)
      .position(|built: &PackageScope<'_>| built.name == name)
    {
      return Some(self.roots[index]);
    }
    let reached = &self.packages[package].dependencies;
    let at = reached
      .binary_search_by(|(spelling, _): &(&[u8], ModuleId)| (*spelling).cmp(name))
      .ok()?;
    Some(reached[at].1)
  }

  /// The module `count` modules up from `module`, or `None` when that is above its package's root
  /// module. The walk stops at the root, however many `..` are written.
  fn up(&self, module: ModuleId, count: usize) -> Option<ModuleId> {
    let mut at = module;
    for _ in 0..count {
      at = self.modules[at.get() as usize].parent?;
    }
    Some(at)
  }

  /// The index of the package `module` belongs to.
  fn package_of(&self, module: ModuleId) -> usize {
    self.modules[module.get() as usize].package
  }

  /// The primitive `def` is, when it is one of those `core` materialises.
  fn primitive_of(&self, def: DefId) -> Option<Primitive> {
    let (primitive, id) = *self.primitives.get(def.get() as usize)?;
    (id == def).then_some(primitive)
  }

  /// The definition `core` materialised for `primitive`, if the program writes it.
  fn primitive(&self, primitive: Primitive) -> Option<DefId> {
    let at = self
      .primitives
      .binary_search_by_key(&primitive.rank(), |row: &(Primitive, DefId)| row.0.rank())
      .ok()?;
    Some(self.primitives[at].1)
  }

  /// Reports `failure`, a path written where `request` says that does not resolve: with the nearest
  /// name visible there, of the namespace wanted, in its help, when one is within reach and the
  /// budget lasts, and `note` after the help.
  fn report(
    &self,
    names: &ModelBuilder,
    reporter: &mut Reporter,
    request: &Request<'_>,
    failure: &Failure<'_>,
    note: Option<&str>,
  ) {
    let &Request {
      module,
      position,
      params,
      ..
    } = request;
    let (code, title): (Code, &'static str) = match failure.why {
      Why::TooLong(_) | Why::TooDeep(_) => titled(DiagnosticKind::ResourceLimit),
      Why::Unknown => titled(DiagnosticKind::UnknownItem),
      Why::UnknownPackage => titled(DiagnosticKind::UnknownPackage),
      Why::Ambiguous { .. } => titled(DiagnosticKind::AmbiguousGlob),
      Why::Url => titled(DiagnosticKind::UrlUnsupported),
      Why::File(_) => titled(DiagnosticKind::FilePathUse),
      Why::NotInScope(_) | Why::WrongKind(_) | Why::Unavailable(_) if failure.single => {
        graphql(position).unwrap_or_else(|| titled(DiagnosticKind::UnresolvedPath))
      }
      _ => titled(DiagnosticKind::UnresolvedPath),
    };
    let Message {
      text: message,
      help,
    } = self.explain(names, module, position, failure);
    let help = match self.elsewhere(names, position, failure) {
      Some(path) => Cow::Owned(path),
      None => match self.suggest(names, module, position, failure, params) {
        Some(suggestion) => Cow::Owned(format!("did you mean {suggestion}? {help}")),
        None => help,
      },
    };
    let help = match note {
      Some(note) => Cow::Owned(format!("{help}; {note}")),
      None => help,
    };
    let mut builder = Diagnostic::builder(code, failure.at)
      .message(message)
      .primary_label(title)
      .help(help);
    if let Why::Ambiguous(AmbiguousPair { first, second }) = failure.why {
      builder = builder
        .label(first.1, "one glob gives it here")
        .label(second.1, "another gives it here");
    }
    reporter.report(builder.build());
  }

  /// The message and the help of `failure`, a path written in `module` at `position`.
  fn explain(
    &self,
    names: &ModelBuilder,
    module: ModuleId,
    position: Position,
    failure: &Failure<'_>,
  ) -> Message {
    let package = self.package_of(module);
    let name = failure.name;
    match failure.why {
      Why::NotInScope(ModuleWanted {
        module,
        wanted: Wanted::Module,
      }) => Message {
        text: format!(
          "no module named `{}` is in scope here, and no package this one reaches is named so",
          Excerpt(name)
        ),
        help: Cow::Owned(self.hint(names, Some(module), None, Wanted::Module, name, position)),
      },
      Why::NotInScope(ModuleWanted { module, wanted }) => Message {
        text: format!(
          "no {} named {} is in scope here",
          wanted.noun(),
          quoted(wanted, name)
        ),
        help: Cow::Owned(self.hint(names, Some(module), None, wanted, name, position)),
      },
      Why::NothingInScope(module) => Message {
        text: format!(
          "nothing named `{}` is in scope here, and no package this one reaches is named so",
          Excerpt(name)
        ),
        help: Cow::Owned(self.hint(names, Some(module), None, Wanted::Module, name, position)),
      },
      Why::NotIn(NotInModule {
        module: holder,
        within,
        wanted,
      }) => Message {
        text: format!(
          "{} declares no {} named {}",
          place(within),
          wanted.noun(),
          quoted(wanted, name)
        ),
        help: Cow::Owned(self.hint(names, None, Some(holder), wanted, name, position)),
      },
      Why::NotDeclared(ModuleWithin {
        module: holder,
        within,
      }) => Message {
        text: format!(
          "{} declares nothing named `{}`",
          place(within),
          Excerpt(name)
        ),
        help: Cow::Owned(self.hint(names, None, Some(holder), Wanted::Module, name, position)),
      },
      Why::WrongKind(KindMismatch { found, wanted }) => Message {
        text: format!(
          "`{}` names {}, where a {} is wanted",
          Excerpt(name),
          kind_of(names, found),
          wanted.noun()
        ),
        help: Cow::Borrowed(
          "every segment of a path but the last names a module, and the last names what its \
           place wants",
        ),
      },
      Why::ParamNotModule => Message {
        text: format!(
          "`{}` names a type parameter here, and nothing is named through a type parameter",
          Excerpt(name)
        ),
        help: Cow::Borrowed(
          "a definition's type parameters shadow every name of its module within it: rename the \
           parameter, or write the path from a root",
        ),
      },
      Why::ParamAsModule => Message {
        text: format!(
          "`{}` names a type parameter here, where a module is wanted",
          Excerpt(name)
        ),
        help: Cow::Borrowed(
          "a definition's type parameters shadow every name of its module within it: rename the \
           parameter, or write the path from a root",
        ),
      },
      Why::AboveRoot => Message {
        text: format!(
          "`..` climbs above the root module of package `{}`, which has no parent",
          Excerpt(self.packages[package].name)
        ),
        help: Cow::Borrowed("write fewer `..`, or start the path at the package's root with `~::`"),
      },
      Why::UnknownPackage => self.unknown_package(package, name),
      Why::Unavailable(primitive) => Message {
        text: format!(
          "`{}` is a primitive whose width package `{}` may not have",
          Excerpt(name),
          Excerpt(self.packages[package].name)
        ),
        help: Cow::Owned(unavailable(primitive)),
      },
      Why::Ambiguous { .. } => Message {
        text: format!(
          "`{}` is brought into scope by two globs, as two different items",
          Excerpt(name)
        ),
        help: Cow::Borrowed(
          "name the item with a path, or bind it with an explicit `use`, which goes before every \
           glob",
        ),
      },
      Why::TooLong(count) => Message {
        text: format!(
          "this path has {count} segments, past the limit of {}",
          self.max_segments
        ),
        help: Cow::Borrowed("raise `Limits::max_path_segments`, or write a shorter path"),
      },
      Why::TooDeep(depth) => Message {
        text: format!(
          "this `use` item nests its groups {depth} deep, past the limit of {}",
          self.max_use_depth
        ),
        help: Cow::Borrowed("raise `Limits::max_use_depth`, or nest the groups less deeply"),
      },
      Why::PackageGlob => Message {
        text: String::from("`^::*` names no module: `^::` is followed by the name of a package"),
        help: Cow::Borrowed("glob a package's root module with `^::name::*`"),
      },
      Why::Url => Message {
        text: format!(
          "the string source `{}` is a URL, and a URL source is parsed but not supported",
          Excerpt(name)
        ),
        help: Cow::Borrowed(
          "declare the package in the manifest under a name, supply it to the analysis, and \
           reach it through `^::name`",
        ),
      },
      Why::Flat => Message {
        text: format!(
          "the string source `{}` names a directory, and package `{}` has the `Flat` layout, \
           whose files are all its root module",
          Excerpt(name),
          Excerpt(self.packages[package].name)
        ),
        help: Cow::Borrowed(
          "name the items with paths: in a `Flat` package `~::` reaches every one",
        ),
      },
      Why::NotRelative => Message {
        text: format!(
          "the string source `{}` names neither a directory relative to its file, starting with \
           `./` or `../`, nor a URL",
          Excerpt(name)
        ),
        help: Cow::Borrowed(
          "write the directory relative to the file the `use` item is written in, as \
           `\"./orders\"` or `\"../shared\"`",
        ),
      },
      Why::Outside => Message {
        text: format!(
          "the string source `{}` climbs out of the root directory of package `{}`",
          Excerpt(name),
          Excerpt(self.packages[package].name)
        ),
        help: Cow::Borrowed(
          "a string source stays inside its package; reach another package through `^::name`",
        ),
      },
      Why::NoDirectory => Message {
        text: format!(
          "the string source `{}` names no directory of package `{}` that is a module",
          Excerpt(name),
          Excerpt(self.packages[package].name)
        ),
        help: Cow::Borrowed(
          "a directory is a module when it or a directory below it holds a file of the package, \
           and its name is a GraphQLx name",
        ),
      },
      Why::File(directory) => Message {
        text: format!(
          "the string source `{}` names a file, and a string source names a directory, whose \
           files are one module",
          Excerpt(name)
        ),
        help: if directory.is_empty() {
          Cow::Borrowed(
            "name the directory the file is in, the package's root directory, whose module `~::` \
             names",
          )
        } else {
          Cow::Owned(format!(
            "name the directory the file is in, `{}`, whose files are its module",
            Excerpt(directory)
          ))
        },
      },
      Why::Unnamed => Message {
        text: format!(
          "the string source `{}` names the root module of package `{}`, which has no name to \
           bind",
          Excerpt(name),
          Excerpt(self.packages[package].name)
        ),
        help: Cow::Borrowed("bind it under a name with `as`, or name its items with `~::`"),
      },
      Why::Unknown => Message {
        text: String::from(
          "this path, or the `use` item it is part of, is of a kind this analyzer does not know, \
           so what it names is not in the model",
        ),
        help: Cow::Borrowed(
          "the parser that read this file is newer than this analyzer; analyze it with a release \
           of the analyzer that knows every kind the parser reads",
        ),
      },
    }
  }

  /// The help of a name that names nothing where `wanted` is wanted: in the scope of `scope`, or
  /// among the declarations of `holder`. It names what a reader most likely missed: a width the
  /// package may not have, or a name the other namespace holds.
  fn hint(
    &self,
    names: &ModelBuilder,
    scope: Option<ModuleId>,
    holder: Option<ModuleId>,
    wanted: Wanted,
    name: &[u8],
    position: Position,
  ) -> String {
    let module = scope.or(holder);
    if let Some(module) = module
      && wanted == Wanted::Type
      && let Some(primitive) = written(name)
      && !available(primitive, self.packages[self.package_of(module)].integers)
    {
      return unavailable(primitive);
    }
    let other = match wanted {
      Wanted::Type | Wanted::TypeOrConstant => Some(Wanted::Directive),
      Wanted::Directive => Some(Wanted::Type),
      Wanted::Fragment | Wanted::Module => None,
    };
    if let Some(other) = other {
      let held = match (scope, holder) {
        (Some(scope), _) => {
          let query = Query::wanting(scope, name, names.find(name), other);
          !matches!(self.lookup(query), Lookup::Missing)
        }
        (None, Some(holder)) => names
          .find(name)
          .and_then(|sym: Sym| self.declared(holder, other.namespace(), sym, false))
          .is_some(),
        (None, None) => false,
      };
      if held {
        return format!(
          "{} names a {}, and types and directives are named apart: a {} needs a name of its own",
          quoted(other, name),
          other.noun(),
          wanted.noun()
        );
      }
    }
    match (position, scope) {
      (Position::ExtensionTarget, Some(_)) => String::from(
        "`extend` adds to a type or directive the document defines; define it, or drop the \
         `extend`.",
      ),
      (_, Some(_)) => String::from("declare it, or bring it into scope with a `use` item"),
      (_, None) => String::from(
        "every segment of a path but the last names a module, and the last names one of that \
         module's declarations or child modules",
      ),
    }
  }

  /// The message and the help of `^::name`, or of a first segment wanting a module, that names no
  /// package the package at `package` may reach.
  fn unknown_package(&self, package: usize, name: &[u8]) -> Message {
    let own = self.packages[package].name;
    if own == name {
      return Message {
        text: format!(
          "package `{}` is the package this path is written in, which `^::` does not name",
          Excerpt(name)
        ),
        help: Cow::Borrowed("a package reaches its own items through `~::`"),
      };
    }
    if self.supplied(name) {
      Message {
        text: format!(
          "package `{}` does not declare the dependency `{}`, so it cannot reach it",
          Excerpt(own),
          Excerpt(name)
        ),
        help: Cow::Borrowed(
          "declare the package among this package's dependencies: a package reaches its own \
           dependencies, and never theirs",
        ),
      }
    } else {
      Message {
        text: format!(
          "no package named `{}` is supplied, and it is not `core`, `alloc` or `std`",
          Excerpt(name)
        ),
        help: Cow::Borrowed("supply the package, and declare it among this package's dependencies"),
      }
    }
  }

  /// Whether a supplied package is named `name`: the root package, or one of the dependencies
  /// after it, which the package set numbers in name order, so a binary search finds it.
  fn supplied(&self, name: &[u8]) -> bool {
    let Some(root) = self.packages.get(ROOT) else {
      return false;
    };
    root.name == name
      || self.packages[ROOT + 1..]
        .binary_search_by(|scope: &PackageScope<'_>| scope.name.cmp(name))
        .is_ok()
  }

  /// Whether `module`'s package may write the integer width `primitive`, as a literal's suffix:
  /// reports `undefined-type` at the suffix in `span` of `source` and answers `false` when neither
  /// `core` nor the package's integer provider supplies it.
  pub(crate) fn check_width(
    &self,
    module: ModuleId,
    source: u32,
    span: SimpleSpan,
    primitive: Primitive,
    reporter: &mut Reporter,
  ) -> bool {
    let package = self.package_of(module);
    if available(primitive, self.packages[package].integers) {
      return true;
    }
    let name = spelled(primitive);
    let suffix_span = SimpleSpan::new(
      span.end().saturating_sub(name.len()).max(span.start()),
      span.end(),
    );
    reporter.report(
      Diagnostic::builder(schema::UNDEFINED_TYPE, Location::new(source, suffix_span))
        .message(format!(
          "`{}` is a primitive whose width package `{}` may not have",
          Excerpt(name.as_bytes()),
          Excerpt(self.packages[package].name)
        ))
        .primary_label("undefined type")
        .help(unavailable(primitive))
        .build(),
    );
    false
  }

  /// The near miss of `wanted` among `candidates`, under the analysis's one near-miss budget and
  /// the rules every search keeps: the nearest within reach, or `None` when none is, when `wanted`
  /// is not searched for, or when the budget runs out before the candidates do. Each candidate
  /// looked at spends one of the budget's comparisons. The search is asked whether it goes on
  /// before each candidate is read, so `candidates` is read no further once it is closed, and not
  /// at all for a name that is not searched for.
  ///
  /// Lowering asks it what an unknown argument of a directive application may have meant, among
  /// the directive's arguments. One that is not to be proposed is offered as [`GIVEN`].
  pub(crate) fn nearest<'c>(
    &self,
    wanted: &'c [u8],
    candidates: &mut dyn Iterator<Item = &'c [u8]>,
  ) -> Option<&'c [u8]> {
    if self.near.get() == 0 {
      return None;
    }
    let mut search = near::Search::new(wanted);
    while search.open()
      && let Some(candidate) = candidates.next()
    {
      search.offer(&self.near, candidate);
    }
    search.found()
  }

  /// How many steps [`spelled`](Self::spelled) takes for `def` in the module `from`: one for each
  /// glob there, which may bring the name; and for each name on the path one, and one more for each
  /// 64 bytes of it.
  pub(crate) fn spelling_steps(&self, names: &ModelBuilder, from: ModuleId, def: DefId) -> usize {
    let globs = GlobKey {
      module: from,
      target: ModuleId::new(0),
    }..=GlobKey {
      module: from,
      target: ModuleId::new(u32::MAX),
    };
    let globs = self.globs.range(globs).count();
    globs.saturating_add(self.path_steps(names, def))
  }

  /// How many steps [`place`](Self::place) takes for `def`: for each name on its path one, and one
  /// more for each 64 bytes of it.
  pub(crate) fn path_steps(&self, names: &ModelBuilder, def: DefId) -> usize {
    let names = self.path_of(names, def).into_iter();
    names.fold(0, |steps: usize, name: &[u8]| {
      steps.saturating_add(1).saturating_add(name.len() / 64)
    })
  }

  /// The names on the path of `def` from the root of its package, which comes first: the package,
  /// the modules, and `def`.
  fn path_of<'n>(&'n self, names: &'n ModelBuilder, def: DefId) -> Vec<&'n [u8]> {
    let mut path = vec![names.def_name(def)];
    let mut at = names.def_module(def);
    while let Some(module) = at.and_then(|at: ModuleId| self.modules.get(at.get() as usize)) {
      path.push(match module.name {
        Some(name) => names.spelling(name),
        None => self.packages[module.package].name,
      });
      at = module.parent;
    }
    path.reverse();
    path
  }

  /// Where `def` stands, for a message about one that no path names, or one too long to be written:
  /// the package, the modules and its name, and of a long text both ends.
  pub(crate) fn place(&self, names: &ModelBuilder, def: DefId) -> String {
    format!("{}", Excerpt(&self.path_of(names, def).join(&b"::"[..])))
  }

  /// How a path that stands in the module `from` names `def`, a type: by its name alone where that
  /// means it there; else from `~`, its package's root module, or from `^::` and a package that the
  /// one of `from` may reach. `None` for one that no path there names: one of a package that is out
  /// of reach, or one that was refused its name.
  pub(crate) fn spelled(
    &self,
    names: &ModelBuilder,
    from: ModuleId,
    def: DefId,
  ) -> Option<Spelled> {
    let segment = |name| Segment {
      name,
      at: Location::entire(0),
    };
    let request = Request {
      module: from,
      source: SourceId::new(0),
      wanted: Wanted::Type,
      position: Position::Other,
      params: &[],
    };
    let means = |root: Root, segments: &[Segment<'_>]| {
      self.resolve_segments_silent(names, &request, root, segments) == Resolved::Def(def)
    };
    // The package comes first, and `def` last.
    let path: Vec<Segment<'_>> = self.path_of(names, def).into_iter().map(segment).collect();
    let own = names
      .def_module(def)
      .map(|module: ModuleId| self.package_of(module));
    let (root, sign, segments) = if means(Root::Relative, path.last_chunk::<1>()?) {
      (Root::Relative, "", path.last_chunk::<1>()?.as_slice())
    } else if own == Some(self.package_of(from)) {
      (Root::Package, "~::", path.get(1..)?)
    } else {
      (Root::Dependency, "^::", path.as_slice())
    };
    if !means(root, segments) {
      return None;
    }
    let shown = path_shown(
      sign,
      segments.iter().map(|segment: &Segment<'_>| segment.name),
    );
    Some(shown.map_or(Spelled::Longer, Spelled::Path))
  }

  /// The help that writes the path of the name that `failure` did not find in scope, when a module
  /// out of its reach declares it as what is wanted: the least such module of the package's own,
  /// else of the packages it may reach, by name. A path that is too long for a help it only says to
  /// be there. Each module looked into spends one of the comparisons that the near misses have.
  fn elsewhere(
    &self,
    names: &ModelBuilder,
    position: Position,
    failure: &Failure<'_>,
  ) -> Option<String> {
    let Why::NotInScope(ModuleWanted { module, wanted }) = failure.why else {
      return None;
    };
    if matches!(wanted, Wanted::Directive | Wanted::Module) {
      return None;
    }
    let kinds = Kinds::of(wanted, position);
    let sym = names.find(failure.name)?;
    let package = self.package_of(module);
    let reached = self.packages[package]
      .dependencies
      .iter()
      .map(|&(_, root)| self.package_of(root));
    for within in core::iter::once(package).chain(reached) {
      let first = self.roots[within].get();
      let modules = self.modules[first as usize..]
        .iter()
        .take_while(|entry: &&ModuleEntry| entry.package == within);
      for (index, _) in (first..).zip(modules) {
        self.near.set(self.near.get().checked_sub(1)?);
        let holder = ModuleId::new(index);
        let declared = self
          .def(holder, TYPE, sym)
          .filter(|&def: &DefId| self.may_stand(names, Target::Def(def), kinds));
        if let Some(def) = declared {
          let shown = self.path_from(names, package, def);
          return Some(
            match shown.as_deref().and_then(|path| path.rsplit_once("::")) {
              Some((holder, name)) => format!(
                "`{holder}::{name}` is one: write that, or `use {holder}::{{{name}}}` in this module"
              ),
              None => {
                String::from("another module declares it: bring it into scope with a `use` item")
              }
            },
          );
        }
      }
    }
    None
  }

  /// The path by which the package at `package` names `def`, one of its own or of a package that it
  /// may reach: `None` for one that is too long to be written.
  fn path_from(&self, names: &ModelBuilder, package: usize, def: DefId) -> Option<String> {
    let path = self.path_of(names, def);
    let own = names
      .def_module(def)
      .is_some_and(|module: ModuleId| self.package_of(module) == package);
    // The package comes first.
    let (sign, path) = match path.split_first() {
      Some((_, below)) if own => ("~::", below),
      _ => ("^::", path.as_slice()),
    };
    path_shown(sign, path.iter().copied())
  }

  /// How a help names the near miss `name`, no directive's and no module's, which the scope of
  /// `module` has for what `wanted` wants: by the name alone where it means that there, and else,
  /// where a nearer level of the scope or another glob has the name too, by the path of the first
  /// that a glob gives. `None` where nothing can be written. Each module that a glob names spends
  /// one comparison of the near misses.
  fn in_reach(
    &self,
    names: &ModelBuilder,
    module: ModuleId,
    wanted: Wanted,
    position: Position,
    name: &[u8],
  ) -> Option<String> {
    let bare = || quoted(wanted, name);
    let sym = names.find(name);
    let kinds = Kinds::of(wanted, position);
    let fits = |target: Target| self.may_stand(names, target, kinds);
    match self.lookup(Query::wanting(module, name, sym, wanted)) {
      Lookup::Found(found) if !fits(found.target) => {}
      Lookup::Found(_) | Lookup::Missing => return Some(bare()),
      Lookup::Ambiguous(_) => {}
    }
    let sym = sym?;
    let first = GlobKey {
      module,
      target: ModuleId::new(0),
    };
    let end = GlobKey {
      module,
      target: ModuleId::new(u32::MAX),
    };
    for (&GlobKey { target, .. }, _) in self.globs.range(first..=end) {
      self.near.set(self.near.get().checked_sub(1)?);
      if let Some(def) = self.def(target, TYPE, sym)
        && fits(Target::Def(def))
      {
        let path = self.path_from(names, self.package_of(module), def)?;
        return Some(format!("`{path}`"));
      }
    }
    None
  }

  /// The near miss of `failure`'s name, written in `module` where `params` are the generic
  /// parameters in scope, quoted as a message quotes it: the nearest name visible there, of the
  /// namespace wanted, when one is within reach and the budget lasts.
  ///
  /// Only a name of a kind that may stand at `position` is one, as [`Kinds`] says: of what a path
  /// goes on from, a module or a package alone.
  ///
  /// A first segment's candidates are its scope's names: the generic parameters where a type is
  /// wanted, the module's declarations, child modules, explicit `use` bindings and
  /// globs, the prelude, and the packages its package may reach where a module is wanted. A later
  /// segment's are the declarations and the child modules of the module before it; a package's
  /// after `^::`, the packages its package may reach. Once the budget is spent, nothing is looked
  /// at.
  fn suggest(
    &self,
    names: &ModelBuilder,
    module: ModuleId,
    position: Position,
    failure: &Failure<'_>,
    params: &[ParamName<'_>],
  ) -> Option<String> {
    if self.near.get() == 0 {
      return None;
    }
    let mut search = near::Search::new(failure.name);
    if !search.open() {
      return None;
    }
    // What the suggestion is quoted as, as `explain` quotes the name: with `@` only where a
    // directive alone is wanted, and bare in a `use` item's path, which names either namespace.
    let quoting = match failure.why {
      Why::NotInScope(ModuleWanted { module, wanted }) => {
        if !matches!(wanted, Wanted::Directive | Wanted::Module) {
          for &ParamName { spelling, .. } in params {
            if !search.open() {
              break;
            }
            search.offer(&self.near, spelling);
          }
        }
        let packages = wanted == Wanted::Module;
        self.offer_scope(
          &mut search,
          names,
          module,
          wanted.namespace(),
          packages,
          Kinds::of(wanted, position),
        );
        wanted
      }
      Why::NothingInScope(module) => {
        self.offer_scope(&mut search, names, module, TYPE, true, Kinds::Any);
        self.offer_scope(&mut search, names, module, DIRECTIVE, false, Kinds::Any);
        Wanted::Module
      }
      Why::NotIn(NotInModule { module, wanted, .. }) => {
        let kinds = Kinds::of(wanted, position);
        self.offer_declared(&mut search, names, module, wanted.namespace(), kinds);
        wanted
      }
      Why::NotDeclared(ModuleWithin { module, .. }) => {
        self.offer_declared(&mut search, names, module, TYPE, Kinds::Any);
        self.offer_declared(&mut search, names, module, DIRECTIVE, Kinds::Any);
        Wanted::Module
      }
      Why::UnknownPackage => {
        self.offer_packages(&mut search, self.package_of(module));
        Wanted::Module
      }
      _ => return None,
    };
    let spelled = search.found()?;
    match failure.why {
      Why::NotInScope(ModuleWanted { module, wanted })
        if !matches!(wanted, Wanted::Directive | Wanted::Module)
          && param(params, spelled).is_none() =>
      {
        self.in_reach(names, module, wanted, position, spelled)
      }
      _ => Some(quoted(quoting, spelled)),
    }
  }

  /// Offers `search` the names of `kinds` that the scope of `module` has in `namespace`, the packages
  /// its package may reach last when `packages`.
  fn offer_scope<'c>(
    &'c self,
    search: &mut near::Search<'c>,
    names: &'c ModelBuilder,
    module: ModuleId,
    namespace: u8,
    packages: bool,
    kinds: Kinds,
  ) {
    self.offer_declared(search, names, module, namespace, kinds);
    let from = ExplicitKey {
      module,
      namespace,
      name: Sym::new(0),
      item: 0,
      order: 0,
    };
    let to = ExplicitKey {
      module,
      namespace,
      name: Sym::new(u32::MAX),
      item: u32::MAX,
      order: u32::MAX,
    };
    for (key, bound) in self.explicit.range(from..=to) {
      if !search.open() {
        return;
      }
      if !self.may_stand(names, bound.target, kinds) {
        search.visit(&self.near);
        continue;
      }
      search.offer(&self.near, names.spelling(key.name));
    }
    let first = GlobKey {
      module,
      target: ModuleId::new(0),
    };
    let end = GlobKey {
      module,
      target: ModuleId::new(u32::MAX),
    };
    for (&GlobKey { target, .. }, _) in self.globs.range(first..=end) {
      // A module a glob names costs a comparison of its own, whatever it declares.
      search.visit(&self.near);
      if !search.open() {
        return;
      }
      self.offer_declared(search, names, target, namespace, kinds);
    }
    // The prelude has no fragment.
    if kinds == Kinds::Fragments {
      return;
    }
    for &root in self.roots.iter().take(ROOT) {
      if !search.open() {
        return;
      }
      self.offer_bindings(search, names, root, namespace, kinds);
    }
    if packages && namespace == TYPE {
      self.offer_packages(search, self.package_of(module));
    }
  }

  /// Offers `search` what `module` declares in `namespace`, its child modules included in the type
  /// namespace, where `kinds` may be one.
  fn offer_declared<'c>(
    &'c self,
    search: &mut near::Search<'c>,
    names: &'c ModelBuilder,
    module: ModuleId,
    namespace: u8,
    kinds: Kinds,
  ) {
    self.offer_bindings(search, names, module, namespace, kinds);
    if namespace != TYPE || !kinds.modules() {
      return;
    }
    let from = self
      .children
      .partition_point(|child: &Child| child.parent < module);
    for child in self.children[from..]
      .iter()
      .take_while(|child: &&Child| child.parent == module)
    {
      if !search.open() {
        return;
      }
      search.offer(&self.near, names.spelling(child.name));
    }
  }

  /// Offers `search` the definitions of `kinds` that `module` declares in `namespace`.
  fn offer_bindings<'c>(
    &'c self,
    search: &mut near::Search<'c>,
    names: &'c ModelBuilder,
    module: ModuleId,
    namespace: u8,
    kinds: Kinds,
  ) {
    let from = self.bindings.partition_point(|binding: &Binding| {
      (binding.module, binding.namespace) < (module, namespace)
    });
    for binding in self.bindings[from..]
      .iter()
      .take_while(|binding: &&Binding| binding.module == module && binding.namespace == namespace)
    {
      if !search.open() {
        return;
      }
      if !self.may_stand(names, Target::Def(binding.def), kinds) {
        search.visit(&self.near);
        continue;
      }
      search.offer(&self.near, names.spelling(binding.name));
    }
  }

  /// Offers `search` the names of the packages the package at `package` may reach.
  fn offer_packages<'c>(&'c self, search: &mut near::Search<'c>, package: usize) {
    for built in self.packages.iter().take(ROOT) {
      if !search.open() {
        return;
      }
      search.offer(&self.near, built.name);
    }
    for &(name, _) in &self.packages[package].dependencies {
      if !search.open() {
        return;
      }
      search.offer(&self.near, name);
    }
  }

  /// Silently checks whether a path in a value position names a constant.
  ///
  /// Reports nothing and spends no near-miss budget.
  pub(crate) fn resolve_constant_silent(
    &self,
    names: &ModelBuilder,
    module: ModuleId,
    root: Root,
    segments: &[Segment<'_>],
    param: Option<u32>,
  ) -> ConstantLookup {
    if !self.has_constants {
      return ConstantLookup::NotConstant;
    }
    let Some(&first) = segments.first() else {
      return ConstantLookup::NotConstant;
    };
    if segments.len() > self.max_segments as usize {
      return ConstantLookup::NotConstant;
    }
    let rest = &segments[1..];
    let package = self.package_of(module);
    let (start, after): (ModuleId, &[Segment<'_>]) = match root {
      Root::Relative => {
        if param.is_some() {
          return ConstantLookup::NotConstant;
        }
        if rest.is_empty() {
          let query = Query::wanting(
            module,
            first.name,
            names.find(first.name),
            Wanted::TypeOrConstant,
          );
          return match self.lookup(query) {
            Lookup::Found(FoundTarget {
              target: Target::Def(def),
              ..
            }) if names.def_kind(def) == Some(DefKind::Constant) => ConstantLookup::Found(def),
            Lookup::Ambiguous(pair)
              if is_constant_target(names, pair.first.0)
                || is_constant_target(names, pair.second.0)
                || self.glob_has_constant(names, module, names.find(first.name)) =>
            {
              ConstantLookup::Ambiguous(AmbiguousConstant {
                first: pair.first.1,
                second: pair.second.1,
                at: first.at,
                segment: 0,
              })
            }
            _ => ConstantLookup::NotConstant,
          };
        }
        let query = Query::wanting(module, first.name, names.find(first.name), Wanted::Module);
        match self.lookup(query) {
          Lookup::Found(FoundTarget {
            target: Target::Module(found),
            ..
          }) => (found, rest),
          Lookup::Ambiguous(pair) => {
            let hits = |target: Target| -> bool {
              matches!(target, Target::Module(m) if self.later_constant(names, m, rest).is_some())
            };
            if hits(pair.first.0) || hits(pair.second.0) {
              return ConstantLookup::Ambiguous(AmbiguousConstant {
                first: pair.first.1,
                second: pair.second.1,
                at: first.at,
                segment: 0,
              });
            }
            return ConstantLookup::NotConstant;
          }
          _ => return ConstantLookup::NotConstant,
        }
      }
      Root::Package => (self.roots[package], segments),
      Root::Dependency => {
        if rest.is_empty() {
          return ConstantLookup::NotConstant;
        }
        let Some(found) = self.package_root(package, first.name) else {
          return ConstantLookup::NotConstant;
        };
        (found, rest)
      }
      Root::Parent(ParentLevels { count, .. }) => {
        let Some(found) = self.up(module, count) else {
          return ConstantLookup::NotConstant;
        };
        (found, segments)
      }
      Root::Unknown(_) => return ConstantLookup::NotConstant,
    };
    match self.later_constant(names, start, after) {
      Some(def) => ConstantLookup::Found(def),
      None => ConstantLookup::NotConstant,
    }
  }

  /// Walks `after` below `module`, returning `Some(def)` if the last segment names a constant.
  fn later_constant(
    &self,
    names: &ModelBuilder,
    mut module: ModuleId,
    after: &[Segment<'_>],
  ) -> Option<DefId> {
    let (&last, head) = after.split_last()?;
    for segment in head {
      let sym = names.find(segment.name)?;
      match self.declared(module, TYPE, sym, true) {
        Some(Target::Module(child)) => module = child,
        _ => return None,
      }
    }
    let sym = names.find(last.name)?;
    match self.declared(module, TYPE, sym, false) {
      Some(Target::Def(def)) if names.def_kind(def) == Some(DefKind::Constant) => Some(def),
      _ => None,
    }
  }

  /// Whether any glob of `module` declares a constant named `sym`.
  fn glob_has_constant(&self, names: &ModelBuilder, module: ModuleId, sym: Option<Sym>) -> bool {
    let Some(sym) = sym else {
      return false;
    };
    let from = GlobKey {
      module,
      target: ModuleId::new(0),
    };
    let to = GlobKey {
      module,
      target: ModuleId::new(u32::MAX),
    };
    self
      .globs
      .range(from..=to)
      .any(|(&GlobKey { target, .. }, _)| {
        self
          .declared(target, TYPE, sym, false)
          .is_some_and(|found: Target| is_constant_target(names, found))
      })
  }

  /// Silently checks whether the given `prefix` segments resolve to a non-constant definition
  /// (such as an enum or an alias to one).
  pub(crate) fn resolve_prefix_silent(
    &self,
    names: &ModelBuilder,
    module: ModuleId,
    root: Root,
    prefix: &[Segment<'_>],
    param: Option<u32>,
  ) -> Option<DefId> {
    if prefix.is_empty() || prefix.len() > self.max_segments as usize {
      return None;
    }
    let first = prefix[0];
    let rest = &prefix[1..];
    let package = self.package_of(module);
    let (start, after): (ModuleId, &[Segment<'_>]) = match root {
      Root::Relative => {
        if param.is_some() {
          return None;
        }
        if rest.is_empty() {
          let query = Query::wanting(module, first.name, names.find(first.name), Wanted::Type);
          return match self.lookup(query) {
            Lookup::Found(FoundTarget {
              target: Target::Def(def),
              ..
            }) if !self.no_type(names, def) => Some(def),
            _ => None,
          };
        }
        let query = Query::wanting(module, first.name, names.find(first.name), Wanted::Module);
        match self.lookup(query) {
          Lookup::Found(FoundTarget {
            target: Target::Module(found),
            ..
          }) => (found, rest),
          _ => return None,
        }
      }
      Root::Package => (self.roots[package], prefix),
      Root::Dependency => {
        if rest.is_empty() {
          return None;
        }
        let found = self.package_root(package, first.name)?;
        (found, rest)
      }
      Root::Parent(ParentLevels { count, .. }) => {
        let found = self.up(module, count)?;
        (found, prefix)
      }
      Root::Unknown(_) => return None,
    };
    let (&last, head) = after.split_last()?;
    let mut cur = start;
    for segment in head {
      let sym = names.find(segment.name)?;
      match self.declared(cur, TYPE, sym, true) {
        Some(Target::Module(child)) => cur = child,
        _ => return None,
      }
    }
    let sym = names.find(last.name)?;
    match self.declared(cur, TYPE, sym, false) {
      Some(Target::Def(def)) if !self.no_type(names, def) => Some(def),
      _ => None,
    }
  }

  /// Reports an ambiguous constant brought into scope by two globs.
  pub(crate) fn report_ambiguous_constant(
    &self,
    reporter: &mut Reporter,
    name: &[u8],
    pair: AmbiguousConstant,
  ) {
    let kind = DiagnosticKind::AmbiguousGlob;
    reporter.report(
      Diagnostic::builder(kind.code(), pair.at)
        .severity(kind.severity())
        .message(format!(
          "`{}` is brought into scope by two globs, as two different items",
          Excerpt(name)
        ))
        .primary_label(kind.title())
        .label(pair.first, "one glob gives it here")
        .label(pair.second, "another gives it here")
        .help(
          "name the item with a path, or bind it with an explicit `use`, which goes before every \
           glob",
        )
        .build(),
    );
  }

  /// The nearest constant visible in `module`'s scope to `wanted`, within the analysis's near-miss
  /// budget.
  pub(crate) fn nearest_constant<'c>(
    &'c self,
    names: &'c ModelBuilder,
    module: ModuleId,
    wanted: &'c [u8],
  ) -> Option<&'c [u8]> {
    if !self.has_constants || self.near.get() == 0 {
      return None;
    }
    let mut search = near::Search::new(wanted);
    if !search.open() {
      return None;
    }
    self.offer_constants(&mut search, names, module);
    let from = ExplicitKey {
      module,
      namespace: TYPE,
      name: Sym::new(0),
      item: 0,
      order: 0,
    };
    let to = ExplicitKey {
      module,
      namespace: TYPE,
      name: Sym::new(u32::MAX),
      item: u32::MAX,
      order: u32::MAX,
    };
    for (key, bound) in self.explicit.range(from..=to) {
      if !search.open() {
        break;
      }
      if !is_constant_target(names, bound.target) {
        search.visit(&self.near);
        continue;
      }
      search.offer(&self.near, names.spelling(key.name));
    }
    let first = GlobKey {
      module,
      target: ModuleId::new(0),
    };
    let end = GlobKey {
      module,
      target: ModuleId::new(u32::MAX),
    };
    for (&GlobKey { target, .. }, _) in self.globs.range(first..=end) {
      search.visit(&self.near);
      if !search.open() {
        break;
      }
      self.offer_constants(&mut search, names, target);
    }
    for &root in self.roots.iter().take(ROOT) {
      if !search.open() {
        break;
      }
      self.offer_constants(&mut search, names, root);
    }
    search.found()
  }

  /// Offers `search` the constants `module` declares.
  fn offer_constants<'c>(
    &'c self,
    search: &mut near::Search<'c>,
    names: &'c ModelBuilder,
    module: ModuleId,
  ) {
    let from = self
      .bindings
      .partition_point(|binding: &Binding| (binding.module, binding.namespace) < (module, TYPE));
    for binding in self.bindings[from..]
      .iter()
      .take_while(|binding: &&Binding| binding.module == module && binding.namespace == TYPE)
    {
      if !search.open() {
        return;
      }
      if names.def_kind(binding.def) != Some(DefKind::Constant) {
        search.visit(&self.near);
        continue;
      }
      search.offer(&self.near, names.spelling(binding.name));
    }
  }

  /// Warns of every type a supplied package's module declares with the name of a primitive of the
  /// prelude, which it shadows in that module; a root package's definition that replaces a GraphQL
  /// built-in shadows nothing.
  fn shadowed(&self, names: &ModelBuilder, reporter: &mut Reporter) {
    let kind = DiagnosticKind::ShadowedPrimitive;
    for binding in self.bindings {
      if binding.namespace != TYPE || binding.replaces || self.package_of(binding.module) < ROOT {
        continue;
      }
      let name = names.spelling(binding.name);
      let noun = match names.def_kind(binding.def) {
        Some(DefKind::Constant) => "constant",
        Some(DefKind::Fragment) => "fragment",
        _ => "type",
      };
      let Some(help) = shadowing(name, noun) else {
        continue;
      };
      reporter.report(
        Diagnostic::builder(kind.code(), names.def_location(binding.def))
          .severity(kind.severity())
          .message(format!(
            "the {noun} `{}` takes the name of a primitive of the prelude, which it shadows in its \
             module",
            Excerpt(name)
          ))
          .primary_label(kind.title())
          .help(help)
          .build(),
      );
    }
  }

  /// The module `path` names, spelled as `Model::module_by_path` takes it: `^::package`, then the
  /// names of the modules down from its root module.
  #[cfg(feature = "test-support")]
  pub(crate) fn module_at(&self, names: &ModelBuilder, path: &str) -> Option<ModuleId> {
    let mut segments = path.strip_prefix("^::")?.split("::");
    let package = segments.next()?;
    let index = self
      .packages
      .iter()
      .position(|scope: &PackageScope<'_>| scope.name == package.as_bytes())?;
    let mut module = self.roots[index];
    for segment in segments {
      module = self.child(module, names.find(segment.as_bytes())?)?;
    }
    Some(module)
  }

  /// What `path` names in `module`, where the generic parameters spelled `written`, in order, are
  /// in scope: the test-support door's one call, which tables them as lowering does. `path` is
  /// spelled as written, `~::`, `^::` and `..::` included; `@` before it asks for a directive, `mod
  /// ` for a module, and `...` for a fragment. What it does not resolve to is reported nowhere.
  #[cfg(feature = "test-support")]
  pub(crate) fn door(
    &self,
    names: &ModelBuilder,
    module: ModuleId,
    written: &[&[u8]],
    path: &str,
  ) -> Resolved {
    let (wanted, path) = if let Some(rest) = path.strip_prefix('@') {
      (Wanted::Directive, rest)
    } else if let Some(rest) = path.strip_prefix("mod ") {
      (Wanted::Module, rest)
    } else if let Some(rest) = path.strip_prefix("...") {
      (Wanted::Fragment, rest)
    } else {
      (Wanted::Type, path)
    };
    let at = Location::entire(0);
    let (root, rest) = if let Some(rest) = path.strip_prefix("~::") {
      (Root::Package, rest)
    } else if let Some(rest) = path.strip_prefix("^::") {
      (Root::Dependency, rest)
    } else {
      let mut count: usize = 0;
      let mut rest = path;
      while let Some(next) = rest.strip_prefix("..::") {
        count += 1;
        rest = next;
      }
      if count == 0 {
        (Root::Relative, rest)
      } else {
        (Root::Parent(ParentLevels { count, at }), rest)
      }
    };
    let segments: Vec<Segment<'_>> = rest
      .split("::")
      .map(|name: &str| Segment {
        name: name.as_bytes(),
        at,
      })
      .collect();
    let table = params(written);
    let request = Request {
      module,
      source: SourceId::new(0),
      wanted,
      position: Position::Other,
      params: &table,
    };
    let mut reporter = Reporter::without_marks(0);
    self.resolve_segments(names, &mut reporter, &request, root, &segments)
  }
}

/// The root of `path`, and each of its segments, written in `source`, onto `segments`.
fn digest<'p, S: AsRef<[u8]>>(
  path: &'p Path<S>,
  source: SourceId,
  segments: &mut Vec<Segment<'p>>,
) -> Root {
  for name in path.segments() {
    segments.push(Segment {
      name: name.source().as_ref(),
      at: Location::new(source.get(), *name.as_span()),
    });
  }
  root(path, source)
}

/// The root of `path`, written in `source`, as resolution reads it.
pub(crate) fn root<S: AsRef<[u8]>>(path: &Path<S>, source: SourceId) -> Root {
  match path.root() {
    PathRoot::Relative => Root::Relative,
    PathRoot::Package(_) => Root::Package,
    PathRoot::Dependency(_) => Root::Dependency,
    PathRoot::Parent(parent) => Root::Parent(ParentLevels {
      count: parent.count().get(),
      at: Location::new(source.get(), *parent.span()),
    }),
    // `PathRoot` is `#[non_exhaustive]`: a root of a kind this analyzer does not know names no
    // module it can find, and is reported as an item of an unknown kind is.
    _ => Root::Unknown(Location::new(source.get(), *path.span())),
  }
}

/// The index of the generic parameter spelled `name` in `params`, a table [`params`] built: a
/// binary search.
pub(crate) fn param(params: &[ParamName<'_>], name: &[u8]) -> Option<u32> {
  let at = params
    .binary_search_by(|row: &ParamName<'_>| row.spelling.cmp(name))
    .ok()?;
  Some(params[at].index)
}

/// A failure at `segment`, boxed as a resolution's `Err` carries it.
fn failure<'p>(segment: Segment<'p>, why: Why<'p>, single: bool) -> Box<Failure<'p>> {
  Box::new(Failure {
    at: segment.at,
    name: segment.name,
    why,
    single,
  })
}

/// From the start of `first` to the end of `last`, both in one source.
fn joined(first: Location, last: Location) -> Location {
  match (first.span(), last.span()) {
    (Some(a), Some(b)) => Location::new(first.source(), SimpleSpan::new(a.start(), b.end())),
    _ => first,
  }
}

/// `kind`'s code and title.
fn titled(kind: DiagnosticKind) -> (Code, &'static str) {
  (kind.code(), kind.title())
}

/// GraphQL's code, and the schema builder's phrase for it, for a name of one segment with no root
/// that names nothing at `position`, where GraphQL has such a place.
fn graphql(position: Position) -> Option<(Code, &'static str)> {
  match position {
    Position::Type => Some((schema::UNDEFINED_TYPE, "undefined type")),
    Position::Directive => Some((schema::UNDEFINED_DIRECTIVE, "undefined directive")),
    Position::ExtensionTarget => Some((
      schema::UNDEFINED_EXTENSION_TARGET,
      "extension target is not defined",
    )),
    Position::Implements => Some((
      schema::UNDEFINED_IMPLEMENTS_INTERFACE,
      "implemented interface is not defined",
    )),
    Position::UnionMember => Some((
      schema::UNDEFINED_UNION_MEMBER,
      "union member is not defined",
    )),
    Position::RootOperation => Some((
      schema::UNDEFINED_ROOT_OPERATION_TYPE,
      "undefined root operation type",
    )),
    Position::Condition | Position::InCondition => {
      Some((validation::FRAGMENT_SPREAD_TYPE_EXISTENCE, "undefined type"))
    }
    Position::Variable => Some((validation::VARIABLES_ARE_INPUT_TYPES, "undefined type")),
    Position::Spread => Some((
      validation::FRAGMENT_SPREAD_TARGET_DEFINED,
      "undefined fragment",
    )),
    Position::Other => None,
  }
}

/// `name`, quoted as a message quotes what `wanted` names: a directive with its `@`.
fn quoted(wanted: Wanted, name: &[u8]) -> String {
  match wanted {
    Wanted::Directive => format!("`@{}`", Excerpt(name)),
    Wanted::Type | Wanted::TypeOrConstant | Wanted::Fragment | Wanted::Module => {
      format!("`{}`", Excerpt(name))
    }
  }
}

/// Whether `target` is a constant definition.
fn is_constant_target(names: &ModelBuilder, target: Target) -> bool {
  matches!(target, Target::Def(def) if names.def_kind(def) == Some(DefKind::Constant))
}

/// What a later segment is looked up in, as a message names it.
fn place(within: Within<'_>) -> String {
  match within {
    Within::After(module) => format!("`{}`", Excerpt(module)),
    Within::Own => String::from("the root module of this package"),
    Within::Parent => String::from("the module `..` names"),
  }
}

/// What `target` is, as a message names it.
fn kind_of(names: &ModelBuilder, target: Target) -> &'static str {
  match target {
    Target::Def(def) => match names.def_kind(def) {
      Some(DefKind::Constant) => "a constant",
      Some(DefKind::Fragment) => "a fragment",
      _ => "a type",
    },
    Target::NonZero(_) => "a type",
    Target::Module(_) => "a module",
  }
}

/// The help of a primitive whose width a package may not have.
fn unavailable(primitive: Primitive) -> String {
  let width = match primitive {
    Primitive::Int(IntPrimitive { width, .. }) => width,
    Primitive::Bool | Primitive::Char | Primitive::F32 | Primitive::F64 => 0,
  };
  format!(
    "`core` gives the integer widths 8, 16, 32, 64 and 128; a width of {width} needs an integer \
     provider whose range holds it, such as `IntegerProvider::numo()`, selected for the package"
  )
}

/// The help of a type, a constant or a fragment named `name` that shadows a primitive of the
/// prelude, which says how the primitive is still reached; `None` when `name` names no primitive:
/// neither `bool`, `char`, `f32`, `f64`, `iN` or `uN` of `core`, nor `string` or `bytes` of
/// `alloc`, nor `NonZeroIN` or `NonZeroUN`.
fn shadowing(name: &[u8], noun: &str) -> Option<String> {
  let shown = Excerpt(name);
  let package = if intrinsic(name).is_some() {
    "core"
  } else if name == b"string".as_slice() || name == b"bytes".as_slice() {
    "alloc"
  } else {
    if !name.starts_with(b"NonZero") {
      return None;
    }
    // Only the `NonZero` pattern writes a primitive with a name that begins so.
    let primitive = written(name)?;
    return Some(format!(
      "within its module `{shown}` names this {noun}, and `^::core::NonZero<{}>` still names the \
       primitive's; rename the {noun} to leave the name to the primitive",
      spelled(primitive)
    ));
  };
  Some(format!(
    "within its module `{shown}` names this {noun}, and `^::{package}::{shown}` still names the \
     primitive; rename the {noun} to leave the name to the primitive"
  ))
}

#[cfg(test)]
mod tests;
