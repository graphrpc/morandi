//! The plan of random documents, held against two readers that know nothing of it: GraphQL's own
//! validator, for whether the fields of one key can be one, and the specification's
//! `CollectFields`, for what each value of an answer gets.
//!
//! Each document is made twice: as it is, with its fragments, and in standard GraphQL, where the
//! maker itself puts each fragment in the place of its spread. What is held against the plan so
//! owes nothing to the analyzer's walk.
#![cfg(all(
  any(feature = "std", feature = "alloc"),
  feature = "analysis",
  feature = "validator"
))]

use std::collections::{BTreeMap, BTreeSet};

use morandi::{
  analysis::graphqlx::{
    Analysis, DefKind, Diagnostic, Layout, Limits, Lowering, Model, ModuleId, Namespace, Options,
    Package, SourceFile, Tier, TyId, TyKind, ValueKind, analyze,
    plan::{Below, Bound, Case, Place, Site, When},
    validation,
  },
  diagnostic::Diagnose,
  parser::graphql::{
    ast::{
      Directive, ExecutableDefinition, Field, InputValue, OperationDefinition, Selection,
      SelectionSet,
    },
    syntactic::{self, executable_document},
  },
  validator::{Budget, Collect, Rule, RuleSet, Schema, Scratch, validate_executable_with},
};

/// Objects that narrow what their interfaces declare, interfaces that overlap, a union with a
/// member that is no object, and a map.
const SCHEMA: &str = "\
interface Node { id: id! }\n\
interface Timed { id: id!  at: i64! }\n\
interface Owned { id: id!  owner: Node }\n\
interface Kept { id: id!  owner: Timed }\n\
type A implements Node & Timed {\n\
  id: id!  at: i64!  name: string!  kids(first: i32! = 3): [Node!]!  peer: Timed\n\
  found: [Found!]!  stock: HashMap<string, B!>!\n\
}\n\
type B implements Node & Owned {\n\
  id: id!  owner: C!  name: string  kids(first: i32! = 3): [Node!]!  c: C!\n\
}\n\
type C implements Node & Timed & Owned & Kept {\n\
  id: id!  at: i64!  owner: A  name: string!  peer: Timed  found: [Found!]!\n\
}\n\
type D implements Timed & Kept { id: id!  at: i64!  name: string!  owner: D  a: A! }\n\
union Found = A | D | i32\n\
type Query { node: Node  timed: Timed  a: A  b: B  found: Found  list: [Owned!]!  kept: Kept }\n";

/// Numbers by chance, the same for one seed.
struct Rng(u64);

impl Rng {
  fn next(&mut self) -> u64 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    self.0
  }

  fn below(&mut self, most: usize) -> usize {
    (self.next() % most as u64) as usize
  }

  fn one_in(&mut self, most: usize) -> bool {
    self.below(most) == 0
  }
}

/// A type: its name, its fields, each with whether it takes `first` and with the type below it, and
/// the objects that its values are of.
type Known = (
  &'static str,
  &'static [(&'static str, bool, &'static str)],
  &'static [&'static str],
);

const TYPES: &[Known] = &[
  ("Node", &[("id", false, "")], &["A", "B", "C"]),
  (
    "Timed",
    &[("id", false, ""), ("at", false, "")],
    &["A", "C", "D"],
  ),
  (
    "Owned",
    &[("id", false, ""), ("owner", false, "Node")],
    &["B", "C"],
  ),
  (
    "Kept",
    &[("id", false, ""), ("owner", false, "Timed")],
    &["C", "D"],
  ),
  (
    "A",
    &[
      ("id", false, ""),
      ("at", false, ""),
      ("name", false, ""),
      ("kids", true, "Node"),
      ("peer", false, "Timed"),
      ("found", false, "Found"),
      ("stock", false, "B"),
    ],
    &["A"],
  ),
  (
    "B",
    &[
      ("id", false, ""),
      ("owner", false, "C"),
      ("name", false, ""),
      ("kids", true, "Node"),
      ("c", false, "C"),
    ],
    &["B"],
  ),
  (
    "C",
    &[
      ("id", false, ""),
      ("at", false, ""),
      ("owner", false, "A"),
      ("name", false, ""),
      ("peer", false, "Timed"),
      ("found", false, "Found"),
    ],
    &["C"],
  ),
  (
    "D",
    &[
      ("id", false, ""),
      ("at", false, ""),
      ("owner", false, "D"),
      ("name", false, ""),
      ("a", false, "A"),
    ],
    &["D"],
  ),
  ("Found", &[], &["A", "D"]),
  (
    "Query",
    &[
      ("node", false, "Node"),
      ("timed", false, "Timed"),
      ("a", false, "A"),
      ("b", false, "B"),
      ("found", false, "Found"),
      ("list", false, "Owned"),
      ("kept", false, "Kept"),
    ],
    &["Query"],
  ),
];

fn known(name: &str) -> &'static Known {
  TYPES
    .iter()
    .find(|(one, ..)| *one == name)
    .expect("a type of the schema")
}

/// The objects that a value of `ty` can be of.
fn objects(ty: &str) -> &'static [&'static str] {
  known(ty).2
}

/// `@include` or `@skip`, and of what.
type On = Option<(&'static str, &'static str)>;

/// A made selection.
enum Made {
  Field {
    alias: Option<&'static str>,
    name: &'static str,
    first: Option<&'static str>,
    on: On,
    below: Option<Vec<Made>>,
  },
  Inline {
    to: Option<&'static str>,
    on: On,
    below: Vec<Made>,
  },
  Spread {
    at: usize,
    on: On,
  },
}

struct Maker {
  rng: Rng,
  /// The fragments made, each with its type.
  fragments: Vec<(&'static str, Vec<Made>)>,
  /// One field in so many has another name.
  alias: usize,
}

impl Maker {
  fn condition(&mut self) -> On {
    if !self.rng.one_in(5) {
      return None;
    }
    let word = if self.rng.one_in(2) {
      "include"
    } else {
      "skip"
    };
    let value = ["$x", "$y", "$x", "$y", "true", "false"][self.rng.below(6)];
    Some((word, value))
  }

  /// Braces on `ty`, `depth` deep at most, that may spread the first `most` fragments.
  fn set(&mut self, ty: &str, depth: usize, most: usize) -> Vec<Made> {
    let (_, fields, can) = known(ty);
    let name = |alias| Made::Field {
      alias,
      name: "__typename",
      first: None,
      on: None,
      below: None,
    };
    let mut out = Vec::new();
    for _ in 0..1 + self.rng.below(4) {
      out.push(match self.rng.below(10) {
        0..=5 if !fields.is_empty() => {
          let (called, takes, below) = fields[self.rng.below(fields.len())];
          if !below.is_empty() && depth == 0 {
            out.push(name(Some("id_")));
            continue;
          }
          let alias = self
            .rng
            .one_in(self.alias)
            .then(|| ["p", "q", "name"][self.rng.below(3)]);
          let first = (takes && !self.rng.one_in(3)).then(|| ["2", "$k"][self.rng.below(2)]);
          let on = self.condition();
          let below = (!below.is_empty()).then(|| self.set(below, depth - 1, most));
          Made::Field {
            alias,
            name: called,
            first,
            on,
            below,
          }
        }
        6 | 7 if depth > 0 => {
          let ways: Vec<&'static str> = TYPES
            .iter()
            .filter(|(_, _, others)| others.iter().any(|one| can.contains(one)))
            .map(|(name, ..)| *name)
            .collect();
          let to = (!self.rng.one_in(6)).then(|| ways[self.rng.below(ways.len())]);
          let on = self.condition();
          Made::Inline {
            to,
            on,
            below: self.set(to.unwrap_or(ty), depth - 1, most),
          }
        }
        8 | 9 if most > 0 => {
          let at = self.rng.below(most);
          if objects(self.fragments[at].0)
            .iter()
            .any(|one| can.contains(one))
          {
            Made::Spread {
              at,
              on: self.condition(),
            }
          } else {
            name(None)
          }
        }
        _ => name(None),
      });
    }
    out
  }

  /// The document with its fragments, as the items of a module, and the same in standard GraphQL.
  fn document(&mut self) -> (String, String) {
    self.fragments.clear();
    for at in 0..self.rng.below(5) {
      let ty = TYPES[self.rng.below(TYPES.len() - 1)].0;
      let set = self.set(ty, 2, at);
      self.fragments.push((ty, set));
    }
    let query = self.set("Query", 4, self.fragments.len());
    let mut out = String::new();
    for (at, (ty, set)) in self.fragments.iter().enumerate() {
      out.push_str(&format!("fragment F{at} on {ty}"));
      write(set, &mut out);
      out.push('\n');
    }
    let mut body = String::new();
    self.write_plain(&query, &mut body);
    // It declares what it uses, by its fragments too: with more it would be refused.
    let head = |types: [&str; 3]| -> String {
      let all: Vec<String> = ["$x", "$y", "$k"]
        .into_iter()
        .zip(types)
        .filter(|(name, _)| body.contains(name))
        .map(|(name, ty)| format!("{name}: {ty}"))
        .collect();
      if all.is_empty() {
        String::new()
      } else {
        format!("({})", all.join(", "))
      }
    };
    out.push_str(&format!("query Q{}", head(["bool!", "bool!", "i32!"])));
    write(&query, &mut out);
    let plain = format!("query Q{}{body}", head(["Boolean!", "Boolean!", "Int!"]));
    (out, plain)
  }

  fn write_plain(&self, set: &[Made], out: &mut String) {
    out.push_str(" {");
    for one in set {
      match one {
        Made::Field {
          alias,
          name,
          first,
          on,
          below,
        } => {
          write_field(*alias, name, *first, *on, out);
          if let Some(below) = below {
            // A map is a list of entries there.
            let (open, close) = if *name == "stock" {
              (" { key value", " }")
            } else {
              ("", "")
            };
            out.push_str(open);
            self.write_plain(below, out);
            out.push_str(close);
          }
        }
        Made::Inline { to, on, below } => {
          out.push_str(&inline(*to, *on));
          self.write_plain(below, out);
        }
        Made::Spread { at, on } => {
          let (ty, set) = &self.fragments[*at];
          out.push_str(&inline(Some(ty), *on));
          self.write_plain(set, out);
        }
      }
    }
    out.push_str(" }");
  }
}

fn condition(on: On) -> String {
  on.map_or(String::new(), |(word, value)| {
    format!(" @{word}(if: {value})")
  })
}

fn inline(to: Option<&str>, on: On) -> String {
  let to = to.map_or(String::new(), |to| format!(" on {to}"));
  format!(" ...{to}{}", condition(on))
}

fn write_field(alias: Option<&str>, name: &str, first: Option<&str>, on: On, out: &mut String) {
  out.push(' ');
  if let Some(alias) = alias {
    out.push_str(&format!("{alias}: "));
  }
  out.push_str(name);
  if let Some(first) = first {
    out.push_str(&format!("(first: {first})"));
  }
  out.push_str(&condition(on));
}

fn write(set: &[Made], out: &mut String) {
  out.push_str(" {");
  for one in set {
    match one {
      Made::Field {
        alias,
        name,
        first,
        on,
        below,
      } => {
        write_field(*alias, name, *first, *on, out);
        if let Some(below) = below {
          write(below, out);
        }
      }
      Made::Inline { to, on, below } => {
        out.push_str(&inline(*to, *on));
        write(below, out);
      }
      Made::Spread { at, on } => out.push_str(&format!(" ...F{at}{}", condition(*on))),
    }
  }
  out.push_str(" }");
}

/// What a variable of a request is.
type Given = BTreeMap<&'static str, bool>;

/// A field of an answer: its key, the field that is asked with its arguments, and what is below it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Shape(Vec<(String, String, Option<Shape>)>);

impl Shape {
  /// In the order of the keys: where a field is written twice under two conditions its place in an
  /// answer turns on them, and the plan has one order.
  fn sorted(mut self) -> Self {
    self.0 = self
      .0
      .into_iter()
      .map(|(key, asked, below)| (key, asked, below.map(Self::sorted)))
      .collect();
    self.0.sort_by(|a, b| a.0.cmp(&b.0));
    self
  }
}

/// A choice of the type of each value of an answer: the one at a path is the same whoever asks.
struct Choice<'c> {
  given: &'c Given,
  seed: u64,
}

impl Choice<'_> {
  fn of(&self, path: &str, most: usize) -> usize {
    let mixed = path
      .bytes()
      .fold(self.seed ^ 0x9e37_79b9_7f4a_7c15, |at, byte| {
        (at ^ u64::from(byte))
          .wrapping_mul(0x0100_0000_01b3)
          .rotate_left(23)
      });
    (mixed % most as u64) as usize
  }
}

fn name_of(model: &Model, ty: TyId) -> &str {
  match model.ty(ty).kind() {
    TyKind::Named(named) => model.def(named.def()).name(),
    _ => panic!("a named type"),
  }
}

fn holds(model: &Model, when: When<'_>, given: &Given) -> bool {
  when.is_always()
    || when.ways().any(|way| {
      way
        .iter()
        .all(|asks| given[model.name(asks.name())] == asks.value())
    })
}

/// `bound` as a text: a number, or a variable's name.
fn shown(model: &Model, bound: Bound<'_>) -> String {
  match bound.value().kind() {
    ValueKind::Int(value) => String::from(value.text()),
    ValueKind::Variable(used) => {
      // The operation has the variable, whoever writes it.
      let own = bound.variable(used).expect("the operation declares it");
      assert_eq!(model.member(own).name(), model.name(used.name()));
      format!("${}", model.name(used.name()))
    }
    other => panic!("no value of a test: {other:?}"),
  }
}

/// The answer's shape by the plan, from `place` down, and in `types` the type that stands at each
/// path.
fn by_plan(
  model: &Model,
  place: Place<'_>,
  path: &str,
  choice: &Choice<'_>,
  types: &mut BTreeMap<String, String>,
) -> Shape {
  let cases: Vec<Case<'_>> = place
    .cases()
    .into_iter()
    .map(|case| model.case(case))
    .collect();
  // Every type known to stand here: the braces of several merged fields can stand on several.
  let here: Vec<&str> = cases
    .iter()
    .flat_map(|case| case.types())
    .map(|&ty| name_of(model, ty))
    .collect();
  let ty = if here.is_empty() {
    "?"
  } else {
    here[choice.of(path, here.len())]
  };
  types.insert(String::from(path), String::from(ty));
  let case = cases
    .iter()
    .find(|case| case.types().iter().any(|&one| name_of(model, one) == ty))
    .unwrap_or(&cases[0]);
  let mut out = Vec::new();
  for site in case.sites() {
    let site = model.site(site);
    read(model, ty, *case, site);
    if !holds(model, site.when(), choice.given) {
      continue;
    }
    let asked = match site.field() {
      None => String::from("__typename"),
      Some(field) => {
        let arguments: Vec<String> = site
          .arguments()
          .map(|(argument, bound)| {
            format!("{}:{}", model.member(argument).name(), shown(model, bound))
          })
          .collect();
        format!("{}({})", model.member(field).name(), arguments.join(","))
      }
    };
    let below = match site.below() {
      Below::Place(below) => {
        let path = format!("{path}/{}", site.key());
        let below = model.place(below);
        if asked == "stock()" {
          types.insert(path.clone(), String::from("an entry"));
          let value = by_plan(model, below, &format!("{path}/value"), choice, types);
          Some(Shape(vec![
            (String::from("key"), String::from("key()"), None),
            (String::from("value"), String::from("value()"), Some(value)),
          ]))
        } else {
          Some(by_plan(model, below, &path, choice, types))
        }
      }
      _ => None,
    };
    out.push((String::from(site.key()), asked, below));
  }
  Shape(out)
}

/// At `place`, whose value is there in each of `there`, what the plan says is always there is there
/// in each of those, and nothing else is; and what is there in none of them is not in the plan. So
/// it is at every place below.
fn exact(model: &Model, place: Place<'_>, there: &[Given], source: &str) {
  let held = |when: When<'_>| -> Vec<Given> {
    let held: Vec<Given> = there
      .iter()
      .filter(|&given| holds(model, when, given))
      .cloned()
      .collect();
    assert!(!held.is_empty(), "never there: {when:?}\n{source}");
    assert_eq!(
      when.is_always(),
      held.len() == there.len(),
      "{when:?} within {there:?}\n{source}"
    );
    held
  };
  for case in place.cases() {
    let case = model.case(case);
    for spread in case.spreads() {
      held(model.spread(spread).when());
    }
    for site in case.sites() {
      let site = model.site(site);
      let there = held(site.when());
      if let Below::Place(below) = site.below() {
        exact(model, model.place(below), &there, source);
      }
    }
  }
}

/// What the object `ty` has at `site` is what the site says, or what `narrowed` says of it: and
/// that is of the site's type, and only where the case is no object's own.
fn read(model: &Model, ty: &str, case: Case<'_>, site: Site<'_>) {
  let (Some(field), true) = (site.field(), ty != "?") else {
    return;
  };
  let name = model.member(field).name();
  let object = model
    .lookup(Namespace::Type, format!("^::app::{ty}"))
    .expect("an object");
  let own = model
    .def(object)
    .fields()
    .into_iter()
    .find(|&one| model.member(one).name() == name)
    .unwrap_or_else(|| panic!("`{ty}` has no `{name}`, and cannot stand here"));
  let own_ty = model
    .type_expr(model.member(own).ty().expect("a type"))
    .ty();
  let narrowed = site
    .narrowed()
    .iter()
    .find(|narrowed| name_of(model, narrowed.of()) == ty);
  match narrowed {
    Some(narrowed) => {
      assert_eq!((narrowed.field(), narrowed.ty()), (own, own_ty));
      assert_ne!(own_ty, site.ty());
      assert!(case.object().is_none(), "`{ty}.{name}`");
      assert!(fits(model, own_ty, site.ty()), "`{ty}.{name}`");
    }
    None => assert_eq!(own_ty, site.ty(), "`{ty}.{name}`"),
  }
}

/// Whether a value of `own` is one of `said`: the same lists, but for a `!` more, and a type that
/// is always of the other.
fn fits(model: &Model, own: TyId, said: TyId) -> bool {
  let (one, other) = (model.ty(own), model.ty(said));
  if other.non_null() && !one.non_null() {
    return false;
  }
  match (one.kind(), other.kind()) {
    (TyKind::List(one), TyKind::List(other)) => fits(model, one, other),
    (TyKind::Named(one), TyKind::Named(other)) => {
      one.def() == other.def()
        || objects(model.def(one.def()).name())
          .iter()
          .all(|object| objects(model.def(other.def()).name()).contains(object))
    }
    _ => false,
  }
}

fn applies(directives: Option<&[Directive<&str>]>, given: &Given) -> bool {
  directives.unwrap_or_default().iter().all(|one| {
    let wanted = *one.name().source() == "include";
    let value = one
      .arguments()
      .and_then(|all| all.arguments().first())
      .map(|argument| argument.value());
    let value = match value {
      Some(InputValue::Variable(variable)) => given[*variable.name().source()],
      Some(InputValue::Boolean(value)) => value.value(),
      _ => panic!("no condition"),
    };
    value == wanted
  })
}

type Groups<'a> = Vec<(String, Vec<&'a Field<&'a str>>)>;

/// The specification's `CollectFields`, for a value of the object `ty`.
fn collect<'a>(set: &'a SelectionSet<&'a str>, ty: &str, given: &Given, groups: &mut Groups<'a>) {
  for one in set.selections() {
    match one {
      Selection::Field(field) => {
        if !applies(field.directives().map(|all| all.directives()), given) {
          continue;
        }
        let key = field
          .alias()
          .map_or(*field.name().source(), |alias| *alias.name().source());
        match groups.iter_mut().find(|(one, _)| one == key) {
          Some((_, fields)) => fields.push(field),
          None => groups.push((String::from(key), vec![field])),
        }
      }
      Selection::InlineFragment(inline) => {
        let of = inline.type_condition().is_none_or(|condition| {
          let to = *condition.name().source();
          to == ty
            || TYPES
              .iter()
              .any(|(one, _, can)| *one == to && can.contains(&ty))
        });
        if of && applies(inline.directives().map(|all| all.directives()), given) {
          collect(inline.selection_set(), ty, given, groups);
        }
      }
      Selection::FragmentSpread(_) => panic!("the text has no spread"),
    }
  }
}

/// The answer's shape by the specification, over a standard text, each value of the type that
/// `types` says.
fn by_text<'a>(
  sets: &[&'a SelectionSet<&'a str>],
  path: &str,
  given: &Given,
  types: &BTreeMap<String, String>,
) -> Shape {
  let ty = types.get(path).map_or("?", String::as_str);
  let mut groups: Groups<'a> = Vec::new();
  for set in sets {
    collect(set, ty, given, &mut groups);
  }
  let shape = groups.into_iter().map(|(key, fields)| {
    let first = fields[0];
    let arguments: Vec<String> = first
      .arguments()
      .map_or(&[][..], |all| all.arguments())
      .iter()
      .map(|argument| {
        let value = match argument.value() {
          InputValue::Int(value) => String::from(*value.source()),
          InputValue::Variable(value) => format!("${}", value.name().source()),
          other => panic!("no value of a test: {other:?}"),
        };
        format!("{}:{value}", argument.name().source())
      })
      .collect();
    let name = *first.name().source();
    let below: Vec<&'a SelectionSet<&'a str>> = fields
      .iter()
      .filter_map(|field| field.selection_set())
      .collect();
    let shape =
      (!below.is_empty()).then(|| by_text(&below, &format!("{path}/{key}"), given, types));
    let asked = if name == "__typename" {
      String::from(name)
    } else {
      format!("{name}({})", arguments.join(","))
    };
    (key, asked, shape)
  });
  Shape(shape.collect())
}

/// Whether GraphQL's validator takes `plain`: what it has against it is merging alone.
fn merges(schema: &Schema, plain: &str) -> bool {
  let document = syntactic::parse(executable_document, plain).expect("the text parses");
  let mut found = Vec::new();
  let _ = validate_executable_with(
    schema,
    &document,
    &mut Scratch::new(),
    &Budget::default(),
    RuleSet::ALL.without(Rule::AllVariablesUsed),
    &mut Collect::new(&mut found),
  );
  for one in &found {
    assert_eq!(one.rule(), Rule::FieldSelectionMerging, "{plain}");
  }
  found.is_empty()
}

/// The analysis of `documents` beside the schema, each in a module of its own.
fn analyzed(documents: &[(String, String)]) -> Analysis {
  let mut text = String::new();
  for (at, (source, _)) in documents.iter().enumerate() {
    text.push_str(&format!("mod d{at} {{ use ..::*\n{source}\n}}\n"));
  }
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std).with_files([
    SourceFile::new("schema.graphqlx", SCHEMA),
    SourceFile::new("z.graphqlx", text.as_str()),
  ]);
  let limits = Limits::new().with_max_selection_steps(u32::MAX);
  analyze(&root, &[], &limits, &Options::new())
}

/// Over fixed seeds: the verdict on merging is that of GraphQL's validator, and for each document
/// that is right, for each value of its variables and some choices of types, the plan's answer has
/// the keys, the fields and the arguments that the specification gives.
#[test]
fn the_plan_of_random_documents() {
  let plain = analyzed(&[]);
  assert!(plain.is_ok(), "{:#?}", plain.diagnostics());
  let lowered = Lowering::new().lower(&plain).expect("it is GraphQL");
  let schema = lowered.schema().expect("GraphQL accepts it");
  let (mut right, mut wrong) = (0, 0);
  for batch in 0..8_u64 {
    let documents: Vec<(String, String)> = (0..500_u64)
      .map(|at| {
        let seed = batch * 500 + at + 1;
        let mut maker = Maker {
          rng: Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
          fragments: Vec::new(),
          alias: if seed.is_multiple_of(2) { 9 } else { 1000 },
        };
        maker.document()
      })
      .collect();
    let analysis = analyzed(&documents);
    let model = analysis.model();
    // The one thing that a made document may have against it is merging.
    let mut refused: BTreeSet<ModuleId> = BTreeSet::new();
    for report in analysis.diagnostics() {
      let report: &Diagnostic = report;
      assert_eq!(
        report.code(),
        validation::FIELD_SELECTION_MERGING,
        "{report:#?}"
      );
      let start = report.primary().span().expect("a place").start();
      let holder = model
        .defs()
        .into_iter()
        .map(|def| model.def(def))
        .filter(|def| matches!(def.kind(), DefKind::Operation | DefKind::Fragment))
        .find(|def| {
          let extent = def.contributions().next().expect("its own").extent();
          let span = extent.span().expect("a place");
          extent.source() == report.primary().source()
            && (span.start()..span.end()).contains(&start)
        })
        .expect("an operation or a fragment");
      refused.insert(holder.module());
    }
    assert!(!analysis.diagnostics().truncated());
    for (at, (source, plain)) in documents.iter().enumerate() {
      let module = format!("d{at}");
      let query = model
        .lookup(Namespace::Operation, format!("query ^::app::{module}::Q"))
        .expect("the query");
      let place = model.def(query).place();
      let merges = merges(&schema, plain);
      assert_eq!(
        merges,
        place.is_some(),
        "two verdicts on merging:\n{source}\n{plain}"
      );
      if merges {
        // A fragment that nobody spreads may be refused.
        right += 1;
      } else {
        assert!(refused.contains(&model.def(query).module()), "{source}");
        wrong += 1;
        continue;
      }
      let place = model.place(place.expect("it is planned"));
      let parsed = syntactic::parse(executable_document, plain.as_str()).expect("it parses");
      let ExecutableDefinition::Operation(OperationDefinition::Named(operation)) =
        parsed.definitions()[0].node()
      else {
        panic!("an operation");
      };
      let all: Vec<Given> = (0..4_u8)
        .map(|bits| BTreeMap::from([("x", bits & 1 == 1), ("y", bits & 2 == 2)]))
        .collect();
      exact(model, place, &all, source);
      for given in &all {
        for turn in 0..6 {
          let choice = Choice {
            given,
            seed: (batch * 500 + at as u64) * 64 + turn,
          };
          let mut types = BTreeMap::new();
          let mine = by_plan(model, place, "", &choice, &mut types);
          let theirs = by_text(&[operation.selection_set()], "", given, &types);
          assert_eq!(
            mine.sorted(),
            theirs.sorted(),
            "{given:?}, {types:?}\n{source}\n{plain}"
          );
        }
      }
    }
  }
  // Both are many.
  assert!(right > 2_000 && wrong > 200, "{right} right, {wrong} wrong");
}
