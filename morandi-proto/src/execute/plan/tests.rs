//! An object is made of what it would have had collected for itself, and what is read off it is
//! answered as if it had been lent.
//!
//! What holds the shared rows to that is the executor without them: in a test build a plan can be
//! told to find nothing again, [`Plan::anew`], and then every object goes the way that the first one
//! goes. One request is run both ways, and the two may differ in how often a variable was asked for
//! and in the visits they were charged. They may differ in nothing else.
//!
//! What holds the text to it is the same driver, which is lent the fields that it could have read.
//!
//! A fixture that repeats something is smaller under Miri, where its size is beside the question.

use core::{fmt, num::NonZeroU32};
use std::{
  format,
  string::{String, ToString},
  vec::Vec,
};

use morandi_compiler::schema::{FieldRow, PackedType, RootOperation, Schema, Sym, TypeId};
use morandi_parser::graphql::syntactic::{self, executable_document, type_system_document};

use super::{Class, Collected, FieldSite, Plan, Site};
use crate::{
  Executor, FieldRequest, Kind, Leaf, Limits, ReqId, Resource, Values,
  execute::Charges,
  hold::Ref,
  json::{self, Json, write_response_with},
  response::{FlatRun, NONE},
};

pub(in crate::execute) fn schema(sdl: &str) -> Schema {
  let document = syntactic::parse(type_system_document, sdl).expect("the SDL parses");
  Schema::build(&document).expect("the SDL is a schema")
}

pub(in crate::execute) fn n(value: u32) -> NonZeroU32 {
  NonZeroU32::new(value).expect("a ceiling is not zero")
}

/// One of a row of numbers that looks like chance and is the same on every run.
fn mix(seed: u64, by: u64) -> u64 {
  let mixed = (seed ^ by).wrapping_mul(0x9E37_79B9_7F4A_7C15);
  mixed ^ (mixed >> 29)
}

// ---- one request, both ways

const SDL: &str = "
  interface Node { id: ID! }
  union Any = A | B | C
  type Query {
    a: A as: [A!] aa: [[A]] node: Node nodes: [Node] any: [Any!]! b(x: Int = 3, y: String): B
    q: Query qs: [Query!] n: Int!
  }
  type A implements Node { id: ID! a: Int self: A kids: [Node!] name(n: Int): String any: Any }
  type B implements Node { id: ID! b: Int! self: B nodes: [Node] }
  type C { c: Int! d: [Int!] q: Query }
";

/// Lists of one type and of several, lists of lists, keys that merge, aliases, arguments, fragments
/// that several selections spread, conditions that hold, that do not and that cannot be read, and
/// introspection beside and below other objects.
const DOCUMENTS: [&str; 9] = [
  "{ a { id a self { id a } } as { id a kids { id ... on A { a } ... on B { b } __typename } } }",
  "{ as { kids { id } kids { ... on A { name } } x: a x: a a } as { kids { __typename } } }",
  "{ nodes { ...N } node { ...N } any { ...N ... on C { c d q { nodes { ...N } } } } }
   fragment N on Node { id __typename ...M ... on B { nodes { ...M } } }
   fragment M on Node { ... on A { a self { id } } ... on B { b } }",
  "query($yes: Boolean!, $no: Boolean!) {
     as { id @skip(if: $yes) a @include(if: $yes)
       kids @skip(if: $no) { id @include(if: $no) ... on A @include(if: $yes) { name(n: 1) } } }
     aa { a @skip(if: true) id @include(if: true) } }",
  "query($gone: Boolean!) { as { id a @skip(if: $gone) } aa { id } }",
  "{ __schema { types { name kind fields { name type { name ofType { name } } args { name } } } }
     qs { __typename n __schema { queryType { name } }
       __type(name: \"A\") { name fields { name } } } }",
  "{ nodes { ... on B { nodes { id } } } b(x: 1) { id b } c: b(y: \"q\") { b self { b } } }",
  "{ aa { id a kids { id } }
     any { __typename ... on A { any { ... on C { c } ... on B { b } } } } }",
  "{ qs { ...Q } q { ...Q } } fragment Q on Query { n as { id } q { n } }",
];

/// A value is a number, and everything about it follows from the number.
#[derive(Clone, Copy, Debug)]
struct Seed(u64);

/// What a driver does with the fields that it could read off their parents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
  /// It is lent every one of them, and answers at once.
  Lent,
  /// It reads them, and writes no leaf.
  Read,
  /// It reads them and writes the leaves, but for a few.
  Written,
}

/// Answers by the numbers and writes down what it was asked.
struct World {
  /// Whether some values are null, of no type of the schema, no list, or no leaf.
  failing: bool,
  reading: Reading,
  /// The fields that can be read off their parents: a bit for each row of the schema.
  readable: u64,
  asked: Vec<String>,
  variables: usize,
  /// How often a field was read off its parent.
  read: usize,
}

impl World {
  /// What `field` is on `parent`, or `None` where that fails.
  fn answer(&self, parent: Seed, field: FieldRow) -> Option<Seed> {
    let seed = mix(parent.0, u64::from(field.get()) + 7);
    (!(self.failing && seed.is_multiple_of(19))).then_some(Seed(seed))
  }

  fn can_read(&self, field: FieldRow) -> bool {
    self.readable >> (field.get() % 64) & 1 == 1
  }

  /// Whether `field` of `parent`, which can be read, is settled by that: where reading it does not
  /// fail.
  fn settles(&self, parent: Seed, field: FieldRow) -> bool {
    self.answer(parent, field).is_some()
  }

  /// What a leaf is serialised as, which can be null as well.
  fn leaf(&self, value: Seed) -> Option<Seed> {
    (!(self.failing && value.0.is_multiple_of(17))).then_some(Seed(value.0 | 1))
  }
}

impl Values for World {
  type Value = Seed;

  fn is_null(&self, value: &Seed) -> bool {
    self.failing && value.0.is_multiple_of(11)
  }

  fn as_bool(&self, value: &Seed) -> Option<bool> {
    Some(value.0 == 1)
  }

  fn as_str<'a>(&'a self, _: &'a Seed) -> Option<&'a str> {
    None
  }

  fn list_len(&self, value: &Seed) -> Option<usize> {
    if self.failing && value.0.is_multiple_of(23) {
      return None;
    }
    const MAX_LIST: u64 = if cfg!(miri) { 2 } else { 4 };
    Some(1 + (value.0 % MAX_LIST) as usize)
  }

  fn list_item(&mut self, value: &Seed, index: usize) -> Seed {
    self.asked.push(format!("item {index} of {}", value.0));
    Seed(mix(value.0, index as u64 + 1))
  }

  fn type_name<'a>(&'a self, value: &'a Seed) -> Option<&'a str> {
    if self.failing && value.0.is_multiple_of(13) {
      return value.0.is_multiple_of(2).then_some("Nope");
    }
    Some(["A", "B", "C"][(value.0 % 3) as usize])
  }

  fn coerce_leaf(&mut self, value: Seed, leaf: Leaf<'_>) -> Option<Seed> {
    self.asked.push(format!("{leaf} of {}", value.0));
    self.leaf(value)
  }

  fn variable(&mut self, name: &str) -> Option<Seed> {
    self.variables += 1;
    match name {
      "yes" => Some(Seed(1)),
      "no" => Some(Seed(2)),
      _ => None,
    }
  }

  fn reads(&self, field: FieldRow) -> bool {
    self.reading != Reading::Lent && self.can_read(field)
  }

  fn read(&mut self, field: FieldRow, parent: &Seed) -> Option<Seed> {
    self.read += 1;
    self.answer(*parent, field)
  }

  fn write_leaf<W: fmt::Write>(&self, value: &Seed, json: &mut Json<W>) -> bool {
    // One that is not written leaves something behind all the same.
    let is_written = self.reading == Reading::Written && !value.0.is_multiple_of(29);
    write_seed(value, json).is_ok() && is_written
  }
}

fn write_seed<W: fmt::Write>(value: &Seed, json: &mut Json<W>) -> Result<(), json::Error> {
  json.number((value.0 & 0xFFFF) as i64)
}

/// How a request is run.
#[derive(Clone, Copy, Debug)]
struct How {
  /// Whether every object has its selection collected for itself.
  anew: bool,
  failing: bool,
  /// Whether answers come when nothing more is offered, the last one first. Fields that can be read
  /// are answered at once in any case.
  late: bool,
  reading: Reading,
  readable: u64,
  /// The value of the root, from which all others follow.
  root: u64,
}

/// A field that the driver was asked for.
#[derive(Debug)]
struct Offer {
  what: String,
  /// Whether it would not have been if the driver read what it can.
  is_settled: bool,
}

/// What came of a request.
struct Outcome {
  /// The response as JSON, its errors with their messages, paths and locations among it.
  response: String,
  offers: Vec<Offer>,
  asked: Vec<String>,
  variables: usize,
  charges: Charges,
  /// The visits, but for what hangs on where a name stands in its bucket.
  repeatable: i64,
  given_back: u64,
  /// How many selections were collected.
  collected: usize,
  /// How many bytes of the response were written as it was executed.
  written: usize,
  /// What its errors are about.
  kinds: Vec<Kind>,
  /// How often a field was read off its parent.
  read: usize,
}

impl Outcome {
  /// Each field that the driver was asked for, and with `is_reading` those alone that it still is
  /// where it reads what it can.
  fn offers(&self, is_reading: bool) -> Vec<&str> {
    let offers = self.offers.iter();
    let offers = offers.filter(|offer| !(is_reading && offer.is_settled));
    offers.map(|offer| &*offer.what).collect()
  }
}

fn run(schema: &Schema, text: &str, limits: Limits, how: How) -> Outcome {
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut world = World {
    failing: how.failing,
    reading: how.reading,
    readable: how.readable,
    asked: Vec::new(),
    variables: 0,
    read: 0,
  };
  let mut executor = Executor::with_limits(schema, &document, limits);
  executor.split().1.plan.anew = how.anew;
  let mut offers = Vec::new();
  let mut held: Vec<(ReqId, Option<Seed>)> = Vec::new();
  let mut running = executor.start(&mut world, None, Seed(how.root)).is_ok();
  while running {
    while let Some(request) = executor.poll_resolve(&mut world) {
      let id = request.id();
      let (parent, field) = (*request.parent_value(), request.row());
      let definition = schema.field_at(field).expect("a field of the schema");
      let is_root = request.path().len() == 1;
      let can_read =
        world.can_read(field) && !is_root && schema.inputs(definition.args()).is_empty();
      offers.push(Offer {
        what: format!(
          "{}.{} at {} of {} from {:?}",
          request.parent_type(),
          request.name(),
          request.path(),
          request.merged().len(),
          request.location(),
        ),
        is_settled: can_read && world.settles(parent, field),
      });
      held.push((id, world.answer(parent, field)));
      if can_read || !how.late {
        answer_last(&mut executor, &mut world, &mut held);
      }
    }
    while executor.poll_abandoned().is_some() {}
    running = answer_last(&mut executor, &mut world, &mut held);
  }
  let charges = executor.charges();
  let state = executor.split().1;
  let given_back = state.given_back;
  let repeatable = state.visits.repeatable();
  let collected = state.plan.collected.len();
  let mut response = String::from("not started");
  let mut written = 0;
  let mut kinds = Vec::new();
  if let Some(finished) = executor.poll_response() {
    response.clear();
    write_response_with(&mut response, &finished, text, write_seed)
      .expect("a `String` takes everything");
    written = finished.written_len();
    assert!(written < response.len(), "{written} bytes of {response}");
    kinds.extend(finished.errors().map(|error| error.kind()));
  }
  Outcome {
    response,
    offers,
    asked: world.asked,
    variables: world.variables,
    charges,
    repeatable,
    given_back,
    collected,
    written,
    kinds,
    read: world.read,
  }
}

/// Answers the request that came last, and says whether there was one.
fn answer_last(
  executor: &mut Executor<'_, &str, World>,
  world: &mut World,
  held: &mut Vec<(ReqId, Option<Seed>)>,
) -> bool {
  let Some((id, answer)) = held.pop() else {
    return false;
  };
  match answer {
    Some(value) => executor.handle_resolved(world, id, value),
    None => executor.handle_field_error(id, "it failed"),
  }
  true
}

/// One request with shared rows, and the same with none.
fn both(
  schema: &Schema,
  text: &str,
  limits: Limits,
  (failing, late): (bool, bool),
) -> [Outcome; 2] {
  [false, true].map(|anew| {
    let how = How {
      anew,
      failing,
      late,
      reading: Reading::Lent,
      readable: 0,
      root: 3,
    };
    run(schema, text, limits, how)
  })
}

/// Every order of answers, and values that fail and that do not.
const WAYS: &[(bool, bool)] = if cfg!(miri) {
  &[(false, false), (true, true)]
} else {
  &[(false, false), (false, true), (true, false), (true, true)]
};

#[test]
fn an_object_is_made_of_what_it_would_have_had_collected() {
  const MIN_SAVED: usize = if cfg!(miri) { 40 } else { 200 };

  let schema = schema(SDL);
  let open = Limits::default();
  let mut saved = 0;
  for (at, text) in DOCUMENTS.into_iter().enumerate() {
    for &way in WAYS {
      let [shared, alone] = both(&schema, text, open, way);
      let label = format!("document {at}, {way:?}");
      assert_eq!(shared.response, alone.response, "{label}");
      assert_eq!(shared.offers(false), alone.offers(false), "{label}");
      assert_eq!(shared.asked, alone.asked, "{label}");
      let [positions, _, rest @ ..] = charged(&shared);
      let [as_many, _, alike @ ..] = charged(&alone);
      assert_eq!((positions, rest), (as_many, alike), "{label}");
      assert!(shared.charges.visits <= alone.charges.visits, "{label}");
      assert!(shared.variables <= alone.variables, "{label}");
      saved += alone.collected - shared.collected;
    }
  }
  // Else the two would be one way, and the comparison empty.
  assert!(
    saved > MIN_SAVED,
    "only {saved} selections were not collected again"
  );
}

type Set = fn(Limits, NonZeroU32) -> Limits;

/// Each ceiling that something is charged against, with what `charges` has of it.
fn resources(charges: &Charges) -> [(Option<Resource>, u32, Set); 5] {
  let small = |count: u64| u32::try_from(count).expect("a small request");
  [
    (
      Some(Resource::SelectionVisits),
      charges.visits,
      Limits::with_max_selection_visits,
    ),
    (
      Some(Resource::ResponseSlots),
      small(charges.positions),
      Limits::with_max_response_slots,
    ),
    (
      Some(Resource::ResponseMetadata),
      small(charges.metadata),
      Limits::with_max_response_metadata,
    ),
    (
      Some(Resource::InternedBytes),
      small(charges.interned as u64),
      Limits::with_max_interned_bytes,
    ),
    (None, 4, Limits::with_max_in_flight),
  ]
}

/// `tried` ceilings up to `peak` for one document, and the three at its edge.
fn ceilings(document: usize, peak: u32, tried: u64) -> impl Iterator<Item = u32> {
  let chance = move |at| 1 + (mix(document as u64 + 1, at) % u64::from(peak)) as u32;
  let edge = [peak.saturating_sub(1).max(1), peak, peak + 1];
  (0..tried).map(chance).chain(edge)
}

/// The same under a ceiling that cannot hold the answer: the same field is refused, with the same
/// error, and what follows is as if every object had been collected for.
///
/// The visits are the exception that is meant to be. A use costs what a collection costs where every
/// name stands first in its bucket, and a name can stand further back. So an object can be let through
/// that is refused without shared rows, and a later field can be refused in its place. What fits
/// without them fits with them: the two may differ only where the ceiling was met without.
#[test]
fn a_ceiling_refuses_the_same_field() {
  /// How many ceilings are tried for one request and one resource, beside those at its edge.
  const TRIED: u64 = if cfg!(miri) { 0 } else { 12 };

  let schema = schema(SDL);
  let documents = if cfg!(miri) { 1 } else { DOCUMENTS.len() };
  let mut elsewhere = 0;
  for (at, text) in DOCUMENTS.into_iter().enumerate().take(documents) {
    for &way in WAYS {
      let [_, open] = both(&schema, text, Limits::default(), way);
      for (resource, peak, set) in resources(&open.charges) {
        for ceiling in ceilings(at, peak, TRIED) {
          let limits = set(Limits::default(), n(ceiling));
          let [shared, alone] = both(&schema, text, limits, way);
          let label = format!("document {at}, {way:?}, {resource:?} of {ceiling}");
          let same =
            shared.response == alone.response && shared.offers(false) == alone.offers(false);
          if resource == Some(Resource::SelectionVisits) && !same {
            // Not only an error about the ceiling can say so: one about something else loses a name.
            assert!(
              alone.response.contains("selection visits"),
              "{label}\n{}\n{}",
              shared.response,
              alone.response,
            );
            elsewhere += 1;
            continue;
          }
          assert_eq!(shared.response, alone.response, "{label}");
          assert_eq!(shared.offers(false), alone.offers(false), "{label}");
          assert!(shared.charges.visits <= alone.charges.visits, "{label}");
          // An object that is let through at the lower price can be refused at a later field of it.
          if resource != Some(Resource::SelectionVisits) {
            assert_eq!(shared.given_back, alone.given_back, "{label}");
          }
        }
      }
    }
  }
  assert!(
    cfg!(miri) || elsewhere > 0,
    "no request was refused elsewhere"
  );
}

// ---- the same request, with fields that are read off their parents

/// Which fields can be read, by the bits of their rows: all of them, and some.
const READABLE: &[u64] = if cfg!(miri) {
  &[u64::MAX, 0x5555_5555_5555_5555]
} else {
  &[
    u64::MAX,
    0x5555_5555_5555_5555,
    0x6DB6_DB6D_B6DB_6DB6,
    0xF0F0_A5A5_3C3C_FF00,
  ]
};

/// Runs a request from the value `root` with each of `readings`, for a driver that could read the
/// fields of `readable`.
fn read<const N: usize>(
  (schema, text): (&Schema, &str),
  limits: Limits,
  (failing, late): (bool, bool),
  (readable, root): (u64, u64),
  readings: [Reading; N],
) -> [Outcome; N] {
  readings.map(|reading| {
    let how = How {
      anew: false,
      failing,
      late,
      reading,
      readable,
      root,
    };
    run(schema, text, limits, how)
  })
}

/// What a request was charged: positions, visits, metadata entries, locations that errors list,
/// bytes of names, and what it gave back.
///
/// The visits are those that do not hang on where a name stands in its bucket. That hangs on the
/// order in which the names came, and a subtree that is written brings its names earlier.
fn charged(outcome: &Outcome) -> [i64; 6] {
  let Charges {
    positions,
    metadata,
    listed,
    interned,
    ..
  } = outcome.charges;
  let small = |count| i64::try_from(count).expect("a small request");
  [
    small(positions),
    outcome.repeatable,
    small(metadata),
    listed.into(),
    small(interned as u64),
    small(outcome.given_back),
  ]
}

/// The response is the same to the last byte, errors in their order with their paths and locations
/// among it, and the driver is asked for the same of all other fields, in the same order.
///
/// Where nothing fails it is charged the same as well, and every field is read once. Where a field
/// fails and takes others with it, a subtree among them can be written already that would not have
/// been begun yet.
#[test]
fn what_is_read_is_answered_as_what_is_lent() {
  const ROOTS: core::ops::Range<u64> = if cfg!(miri) { 3..4 } else { 3..11 };
  const SUBSET: &[&str] = if cfg!(miri) {
    &[DOCUMENTS[0], DOCUMENTS[2], DOCUMENTS[3], DOCUMENTS[4]]
  } else {
    &DOCUMENTS
  };

  let schema = schema(SDL);
  let mut written = 0;
  let mut kinds = Vec::new();
  for &text in SUBSET {
    for root in ROOTS {
      written += compare(&schema, text, root, &mut kinds);
    }
  }
  if cfg!(miri) {
    return;
  }
  // Else there was nothing to compare.
  assert!(written > 50_000, "only {written} bytes were written");
  for kind in [
    Kind::Resolver,
    Kind::NullInNonNull,
    Kind::NotAList,
    Kind::LeafCoercion,
    Kind::AbstractUnresolved,
    Kind::AbstractNotPossible,
  ] {
    assert!(kinds.contains(&kind), "nothing went wrong like {kind:?}");
  }
}

/// The same for requests that nobody thought of.
#[test]
fn a_request_by_chance_is_answered_the_same() {
  const REQUESTS: u64 = if cfg!(miri) { 1 } else { 60 };
  const DEPTH: usize = if cfg!(miri) { 2 } else { 3 };

  let schema = schema(SDL);
  let query = schema.root(RootOperation::Query).expect("a query root");
  let mut written = 0;
  for at in 0..REQUESTS {
    let mut text = String::new();
    by_chance(&schema, query, DEPTH, &mut mix(at, 0x5EED), &mut text);
    written += compare(&schema, &text, at, &mut Vec::new());
  }
  assert!(written > 0, "nothing was written");
}

/// Compares every way of reading `text` with being lent all of it. Returns how many bytes were
/// written, and adds to `kinds` what the errors were about.
fn compare(schema: &Schema, text: &str, root: u64, kinds: &mut Vec<Kind>) -> usize {
  let mut written = 0;
  for &way in WAYS {
    for &readable in READABLE {
      let ways = [Reading::Lent, Reading::Read, Reading::Written];
      let open = Limits::default();
      let [lent, others @ ..] = read((schema, text), open, way, (readable, root), ways);
      for (read, reading) in others.iter().zip([Reading::Read, Reading::Written]) {
        let label = format!("{text}\n{way:?}, {readable:#x}, root {root}, {reading:?}");
        assert_eq!(read.response, lent.response, "{label}");
        assert_eq!(read.offers(false), lent.offers(true), "{label}");
        let (is, was) = (charged(read), charged(&lent));
        if lent.kinds.is_empty() {
          assert_eq!(is, was, "{label}");
          let once = lent.offers(false).len() - lent.offers(true).len();
          assert_eq!(read.read, once, "{label}");
        } else {
          let mut pairs = is.into_iter().zip(was);
          assert!(pairs.all(|(is, was)| is >= was), "{label}");
        }
        written += read.written;
      }
      if readable == u64::MAX {
        kinds.extend(lent.kinds);
      }
    }
  }
  written
}

/// The number behind `seed`, which it becomes.
fn next(seed: &mut u64) -> u64 {
  *seed = mix(*seed, 0x2545_F491);
  *seed >> 7
}

/// Writes a selection set for the objects of `ty`, whose fields stand no deeper than `depth`. Each
/// has a key that is the same wherever the field is, so that some merge and none conflict.
fn by_chance(schema: &Schema, ty: TypeId, depth: usize, seed: &mut u64, text: &mut String) {
  text.push_str(" { __typename");
  if schema.type_def(ty).kind().is_abstract() {
    for name in ["A", "B", "C"] {
      let object = schema
        .sym(name.as_bytes())
        .and_then(|sym| schema.type_of_sym(sym))
        .filter(|&object| schema.is_possible_object(ty, object));
      if let Some(object) = object
        && next(seed) % 4 > 0
      {
        text.push_str(&format!(" ... on {name}"));
        by_chance(schema, object, depth, seed, text);
      }
    }
  } else {
    for field in schema.fields_of(ty) {
      let base = field.ty().base_id();
      let is_leaf = schema.type_def(base).kind().is_leaf();
      if next(seed).is_multiple_of(2) || !is_leaf && depth == 0 {
        continue;
      }
      text.push_str(&format!(" {}", schema.name(field.name())));
      if !is_leaf {
        by_chance(schema, base, depth - 1, seed, text);
      }
    }
  }
  text.push_str(" }");
}

/// The same under a ceiling that does not hold the answer. A subtree that is written takes what it
/// needs at once, so another field can be the one that is refused. But nothing goes past a ceiling,
/// and an answer without an error is refused either way or not at all.
///
/// One with an error can take less than it asks for, and there the two may differ: a list asks for
/// room for all of its elements, and an element that fails can take the others with it.
#[test]
fn what_is_read_is_refused_where_it_does_not_fit() {
  /// How many ceilings are tried for one request and one resource, beside those at its edge.
  const TRIED: u64 = if cfg!(miri) { 0 } else { 6 };

  let schema = schema(SDL);
  let documents = if cfg!(miri) { 1 } else { DOCUMENTS.len() };
  let mut elsewhere = 0;
  let mut fitted = 0;
  for (at, text) in DOCUMENTS.into_iter().enumerate().take(documents) {
    for &way in WAYS {
      for &readable in READABLE {
        let ways = [Reading::Lent, Reading::Written];
        let run = |limits| read((&schema, text), limits, way, (readable, 3), ways);
        let [open_lent, open] = run(Limits::default());
        for (resource, peak, set) in resources(&open.charges) {
          for ceiling in ceilings(at, peak, TRIED) {
            let limits = set(Limits::default(), n(ceiling));
            let [lent, written] = run(limits);
            let label = format!(
              "document {at}, {way:?}, {readable:#x}, {resource:?} of {ceiling} for {peak}"
            );
            if resource.is_none() {
              assert_eq!(written.response, lent.response, "{label}");
              assert_eq!(written.offers(false), lent.offers(true), "{label}");
              continue;
            }
            let Charges {
              visits,
              positions,
              metadata,
              interned,
              ..
            } = written.charges;
            let spent = match resource {
              Some(Resource::ResponseSlots) => positions,
              Some(Resource::SelectionVisits) => visits.into(),
              // The root's error has a place of its own, whatever there is room for.
              Some(Resource::ResponseMetadata) => metadata - 1,
              _ => interned as u64,
            };
            assert!(spent <= ceiling.into(), "{label}: {spent}");
            elsewhere += usize::from(written.response != lent.response);
            if open.response.starts_with("{\"errors\"") {
              continue;
            }
            // Between what the two take where nothing is in the way, one fits and the other does
            // not.
            let of_lent = resources(&open_lent.charges)
              .into_iter()
              .find(|(of, ..)| *of == resource)
              .map_or(peak, |(_, peak, _)| peak);
            let refused = [&written, &lent].map(|one| one.response != open.response);
            if ceiling >= peak.max(of_lent) {
              assert_eq!(refused, [false; 2], "{label}: what fits was refused");
              fitted += 1;
            } else if ceiling < peak.min(of_lent) {
              assert_eq!(
                refused, [true; 2],
                "{label}: what does not fit was not refused"
              );
            }
          }
        }
      }
    }
  }
  assert!(fitted > 0, "no request fitted");
  assert!(
    cfg!(miri) || elsewhere > 0,
    "no request was refused elsewhere"
  );
}

/// The ceiling of the text refuses nothing. What has no room there is answered from its slot.
#[test]
fn a_text_without_room_changes_no_answer() {
  const TRIED: u64 = if cfg!(miri) { 0 } else { 12 };

  let schema = schema(SDL);
  let documents = if cfg!(miri) { 3 } else { DOCUMENTS.len() };
  for (at, text) in DOCUMENTS.into_iter().enumerate().take(documents) {
    for &way in WAYS {
      let written = [Reading::Written];
      let run = |limits| read((&schema, text), limits, way, (u64::MAX, 5), written);
      let [open] = run(Limits::default());
      let peak = u32::try_from(open.written.max(1)).expect("a small response");
      for ceiling in ceilings(at, peak, TRIED).chain([1, 8]) {
        let limits = Limits::default().with_max_written_bytes(n(ceiling));
        let [tight] = run(limits);
        let label = format!("document {at}, {way:?}, {ceiling} bytes for {peak}");
        assert_eq!(tight.response, open.response, "{label}");
        assert_eq!(tight.offers(false), open.offers(false), "{label}");
        assert!(tight.written <= ceiling as usize, "{label}");
      }
    }
  }
}

// ---- what is collected, and what it is charged

/// Answers a list with `len` objects, whose types take turns, and everything else with a leaf.
struct Lists {
  len: usize,
  types: &'static [&'static str],
  variables: usize,
}

#[derive(Clone, Copy, Debug)]
enum Item {
  List,
  Object(&'static str),
  Leaf,
}

impl Values for Lists {
  type Value = Item;

  fn is_null(&self, _: &Item) -> bool {
    false
  }

  fn as_bool(&self, _: &Item) -> Option<bool> {
    Some(true)
  }

  fn as_str<'a>(&'a self, _: &'a Item) -> Option<&'a str> {
    None
  }

  fn list_len(&self, value: &Item) -> Option<usize> {
    matches!(value, Item::List).then_some(self.len)
  }

  fn list_item(&mut self, _: &Item, index: usize) -> Item {
    Item::Object(self.types[index % self.types.len()])
  }

  fn type_name<'a>(&'a self, value: &'a Item) -> Option<&'a str> {
    match value {
      Item::Object(name) => Some(name),
      Item::List | Item::Leaf => None,
    }
  }

  fn coerce_leaf(&mut self, value: Item, _: Leaf<'_>) -> Option<Item> {
    Some(value)
  }

  fn variable(&mut self, _: &str) -> Option<Item> {
    self.variables += 1;
    Some(Item::Leaf)
  }
}

/// What a request leaves behind.
struct Left {
  charges: Charges,
  /// How often a variable was asked for.
  variables: usize,
  sites: usize,
  collected: usize,
  merged: usize,
}

/// Runs a request to its end, each list of which has `len` objects of `types`.
fn listed(sdl: &str, text: &str, len: usize, types: &'static [&'static str]) -> Left {
  let schema = schema(sdl);
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut executor = Executor::new(&schema, &document);
  let mut values = Lists {
    len,
    types,
    variables: 0,
  };
  executor
    .start(&mut values, None, Item::Leaf)
    .expect("the operation starts");
  while let Some(request) = executor.poll_resolve(&mut values) {
    let id = request.id();
    let ty = request.field_type();
    let value = if ty.nullable().list_item().is_some() {
      Item::List
    } else if schema.type_def(ty.base_id()).kind().is_leaf() {
      Item::Leaf
    } else {
      Item::Object(types[0])
    };
    executor.handle_resolved(&mut values, id, value);
  }
  let charges = executor.charges();
  let plan = &executor.split().1.plan;
  let left = Left {
    charges,
    variables: values.variables,
    sites: plan.sites.len(),
    collected: plan.collected.len(),
    merged: plan.merged.len(),
  };
  let response = executor.poll_response().expect("everything was answered");
  assert_eq!(response.error_count(), 0);
  left
}

const ITEMS: &str = "type Query { items: [Item!]! }
  type Item { a: Int b: Int c: Int d: Int e: Int f: Int g: Int h: Int }";
const NODES: &str = "type Query { nodes: [Node!]! } interface Node { id: Int }
  type A implements Node { id: Int a: Int } type B implements Node { id: Int b: Int }
  type C implements Node { id: Int c: Int } type D implements Node { id: Int d: Int }";
const CHAIN: &str = "type Query { a: N l: [N!]! } type N { a: N l: [N!]! x: Int }";

const MANY: usize = if cfg!(miri) { 8 } else { 1_024 };

/// One walk of the document for the objects of a list, or one for each of their types, and one answer
/// of a variable for all of them.
#[test]
fn a_list_has_its_selection_collected_once() {
  let text = "query($v: Boolean!) { items { a b @include(if: $v) c @skip(if: $v) } }";
  let left = listed(ITEMS, text, MANY, &["Item"]);
  // The root, its list, and what each item has: [`Lists`] holds every condition for true.
  assert_eq!((left.sites, left.merged), (1 + 1 + 2, 1 + 2));
  assert_eq!(left.collected, 2);
  assert_eq!(left.variables, 2);
  assert_eq!(left.charges.positions, 2 + 3 * MANY as u64);

  let text = "{ nodes { id ... on A { a } ... on B { b } ... on C { c } } }";
  let left = listed(NODES, text, MANY, &["A", "B", "C", "D"]);
  assert_eq!(left.collected, 1 + 4);
  assert_eq!(left.sites, 1 + 1 + 2 + 2 + 2 + 1);
}

/// Every object is charged for what it is made of, whether or not it was collected for: as many
/// positions and metadata entries as it has, and the visits of a collection.
///
/// The numbers are written out for one object and for each one more, so that a row says which of the
/// two moved.
#[test]
fn every_object_is_charged_for_what_it_is_made_of() {
  let nested = |field: &str, depth: usize| {
    let open = format!("{{ {field} ").repeat(depth);
    format!("{open}{{ x }}{}", " }".repeat(depth))
  };
  // The schema, the query, the types that take turns, how many objects, and the charges: visits,
  // positions, metadata entries and bytes of names.
  type Row = (
    &'static str,
    String,
    &'static [&'static str],
    usize,
    [usize; 4],
  );
  let many = MANY;
  let mut rows: Vec<Row> = Vec::new();
  for len in [1, 2, many] {
    let more = len - 1;
    // `items`, `a` and `Item`'s row: five visits an object, and a new name costs no comparison.
    let charges = [9 + 5 * more, 4 + 2 * more, 4 + 2 * more, 6];
    rows.push((ITEMS, "{ items { a } }".into(), &["Item"], len, charges));
    let charges = [40 + 40 * more, 11 + 9 * more, 18 + 16 * more, 13];
    let eight = "{ items { a b c d e f g h } }".into();
    rows.push((ITEMS, eight, &["Item"], len, charges));
  }
  let four = "{ nodes { ...F } } fragment F on Node {
    id ... on A { a } ... on B { b } ... on C { c } ... on D { d } }";
  let nodes: &[&str] = &["A", "B", "C", "D"];
  rows.push((NODES, four.into(), nodes, 4, [102, 14, 18, 11]));
  let charges = [102 + 24 * (many - 4), 2 + 3 * many, 2 + 4 * many, 11];
  rows.push((NODES, four.into(), nodes, many, charges));
  rows.push((CHAIN, nested("a", 16), &["N"], 1, [85, 18, 34, 2]));
  if cfg!(miri) {
    rows.push((CHAIN, nested("l", 3), &["N"], 3, [199, 80, 80, 2]));
  } else {
    rows.push((CHAIN, nested("l", 5), &["N"], 4, [6_824, 2_730, 2_730, 2]));
  }
  for (sdl, text, types, len, expected) in rows {
    let charges = listed(sdl, &text, len, types).charges;
    let Charges {
      visits,
      positions,
      metadata,
      interned,
      ..
    } = charges;
    let charges = [
      visits as usize,
      positions as usize,
      metadata as usize,
      interned,
    ];
    assert_eq!(charges, expected, "{len} objects for `{text}`");
  }
}

/// A field without a selection set that merged with one that has a set is looked at for every object,
/// and every object pays for the look. Validation refuses such a document.
#[test]
fn a_field_without_a_selection_set_costs_a_visit() {
  const OBJECTS: usize = 4;

  let visits = |bare: usize| {
    let text = format!("{{ {}items {{ a }} }}", "items ".repeat(bare));
    listed(ITEMS, &text, OBJECTS, &["Item"]).charges.visits as usize
  };
  let none = visits(0);
  let counts: &[usize] = if cfg!(miri) { &[1, 2, 8] } else { &[1, 2, 40] };
  for &bare in counts {
    // At the root each costs what a repeated key does: the selection, two passes over its bytes and
    // one entry compared. Then one for each object.
    let expected = bare * (4 + OBJECTS);
    assert_eq!(visits(bare) - none, expected, "{bare} bare fields");
  }
}

/// Widgets of one page, each with an alias, that spread one fragment, and into whose object each
/// merges a field of its own. No two of them have the same merged fields, and all share the first
/// one.
#[test]
fn a_page_that_spreads_one_fragment_stays_linear() {
  const WIDGETS: usize = if cfg!(miri) { 16 } else { 3_000 };

  let sdl = "type Query { t: T } type T { a: A n: Int } type A { x: Int y: Int }";
  let mut text = String::from("{");
  for at in 0..WIDGETS {
    text.push_str(&format!(" w{at}: t {{ ...F a {{ y }} }}"));
  }
  text.push_str(" } fragment F on T { a { x } }");
  let left = listed(sdl, &text, 0, &["T"]);
  // Some 29 for a widget, so a hundred thousand for three thousand.
  let visits = left.charges.visits as usize;
  assert!(
    visits * 3 <= 100 * WIDGETS,
    "{WIDGETS} widgets took {visits} visits"
  );
  // The root, and for each widget itself, its `a` and the two leaves below that.
  assert_eq!(left.sites, 1 + 4 * WIDGETS);
}

/// `depth` levels, at each of which `a` and `b` lead on, and each of them merges a chain of its own
/// into every level below: so what merges into a field says which way led to it, and there are twice
/// as many of them at each level.
fn doubling(depth: usize) -> String {
  let mut text = String::from("{ ...M0 }\n");
  let last = depth - 1;
  for at in 0..last {
    let next = at + 1;
    text.push_str(&format!(
      "fragment M{at} on T {{ a {{ ...M{next} ...A{at}_{next} }} b {{ ...M{next} ...B{at}_{next} }} }}\n"
    ));
    for side in ["A", "B"] {
      for below in next..last {
        let further = below + 1;
        text.push_str(&format!(
          "fragment {side}{at}_{below} on T {{ a {{ ...{side}{at}_{further} }} b {{ ...{side}{at}_{further} }} }}\n"
        ));
      }
      text.push_str(&format!(
        "fragment {side}{at}_{last} on T {{ a {{ x }} b {{ x }} }}\n"
      ));
    }
  }
  text + &format!("fragment M{last} on T {{ a {{ x }} b {{ x }} }}\n")
}

/// Thirteen kilobytes that stand for a hundred thousand fields. What is written down is what objects
/// came for, so a request whose first answers are null has the rows of the root and of nothing else,
/// and one that goes on has no more rows than positions.
#[test]
fn nothing_is_collected_before_its_object_came() {
  const POSITIONS: u32 = if cfg!(miri) { 64 } else { 4_096 };
  const DEPTH: usize = if cfg!(miri) { 7 } else { 16 };

  /// Every field is an object, or none is.
  struct Same {
    null: bool,
  }

  impl Values for Same {
    type Value = ();

    fn is_null(&self, _: &()) -> bool {
      self.null
    }

    fn as_bool(&self, _: &()) -> Option<bool> {
      None
    }

    fn as_str<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }

    fn list_len(&self, _: &()) -> Option<usize> {
      None
    }

    fn list_item(&mut self, _: &(), _: usize) {}

    fn type_name<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }

    fn coerce_leaf(&mut self, _: (), _: Leaf<'_>) -> Option<()> {
      Some(())
    }

    fn variable(&mut self, _: &str) -> Option<()> {
      None
    }
  }

  let schema = schema("schema { query: T } type T { a: T b: T x: Int }");
  let text = doubling(DEPTH);
  assert!(text.len() < 14_000);
  let document = syntactic::parse(executable_document, text.as_str()).expect("the query parses");
  let run = |null, anew| {
    let limits = Limits::default().with_max_response_slots(n(POSITIONS));
    let mut executor = Executor::with_limits(&schema, &document, limits);
    executor.split().1.plan.anew = anew;
    let mut values = Same { null };
    executor
      .start(&mut values, None, ())
      .expect("the operation starts");
    while let Some(request) = executor.poll_resolve(&mut values) {
      let id = request.id();
      executor.handle_resolved(&mut values, id, ());
    }
    let charges = executor.charges();
    let plan = &executor.split().1.plan;
    (charges, plan.sites.len(), plan.collected.len())
  };

  let (_, sites, collected) = run(true, false);
  assert_eq!((sites, collected), (1 + 2, 1));

  let (shared, sites, collected) = run(false, false);
  assert!(sites <= POSITIONS as usize, "{sites} sites");
  assert!(collected <= POSITIONS as usize, "{collected} answers");
  let (alone, ..) = run(false, true);
  // Nothing here repeats, so each object is charged for its own collection either way.
  assert_eq!(shared, alone);
}

/// A list that does not fit is taken back, and with it what was collected for its elements. What is
/// collected next takes the room in the table that came free, and the next list of the first field
/// finds none of it, though its elements are of the same type.
#[test]
fn a_list_that_is_taken_back_takes_its_answers_along() {
  let sdl = "type Query { outer: [Outer] } type Outer { items: [Item] more: [Item] }
    type Item { a: Int b: Int c: Int }";
  let schema = schema(sdl);
  let text = "{ outer { items { a b c } more { b } } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  // The root, `outer`, and two elements with two fields each: eight. An element of `items` takes
  // four, so the first list has no room for the fourth of its five. What comes behind it takes
  // twelve in all.
  let limits = Limits::default().with_max_response_slots(n(8 + 12));
  let mut executor = Executor::with_limits(&schema, &document, limits);
  let mut values = Lists {
    len: 2,
    types: &["Item"],
    variables: 0,
  };
  executor
    .start(&mut values, None, Item::Leaf)
    .expect("the operation starts");
  let mut lens = [2, 5, 1, 2, 1].into_iter();
  let mut offers = Vec::new();
  while let Some(request) = executor.poll_resolve(&mut values) {
    let id = request.id();
    offers.push(request.path().to_string());
    let is_list = request.field_type().list_item().is_some();
    let value = if is_list { Item::List } else { Item::Leaf };
    if is_list {
      values.len = lens.next().expect("five lists are asked for");
    }
    executor.handle_resolved(&mut values, id, value);
    if offers.len() == 2 {
      // The root's answer and the outer objects', with `outer`, `items` and `more`.
      let plan = &executor.split().1.plan;
      assert_eq!((plan.sites.len(), plan.collected.len()), (1 + 3, 2));
    }
  }
  assert_eq!(
    offers,
    [
      "outer",
      "outer.0.items",
      "outer.0.more",
      "outer.1.items",
      "outer.1.more",
      "outer.0.more.0.b",
      "outer.1.items.0.a",
      "outer.1.items.0.b",
      "outer.1.items.0.c",
      "outer.1.items.1.a",
      "outer.1.items.1.b",
      "outer.1.items.1.c",
      "outer.1.more.0.b",
    ]
  );
  let plan = &executor.split().1.plan;
  assert_eq!((plan.sites.len(), plan.collected.len()), (4 + 1 + 3, 4));
  let response = executor.poll_response().expect("everything was answered");
  let errors: Vec<_> = response
    .errors()
    .map(|error| (error.path().to_string(), error.resource()))
    .collect();
  let refused = Some(Resource::ResponseSlots);
  assert_eq!(errors, [("outer.0.items".to_string(), refused)]);
}

// ---- the number of a request

/// What a request says of its field: where each field stands that merged into it, its row and its
/// parent's type.
fn field(request: &FieldRequest<'_, '_, &str, Item>) -> (Vec<usize>, u32, String) {
  let merged = request.merged().iter();
  (
    merged.map(|field| field.span().start()).collect(),
    request.row().get(),
    request.parent_type().to_string(),
  )
}

/// Requests with one number ask for one field, and a field that an execution collected once has one
/// number for all its parents.
#[test]
fn requests_with_one_number_ask_for_one_field() {
  let schema = schema(NODES);
  let text = "{ nodes { ...F other: id } again: nodes { ...F } }
    fragment F on Node { id ... on A { id a } ... on B { b } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut executor = Executor::new(&schema, &document);
  let mut values = Lists {
    len: 6,
    types: &["A", "B", "C"],
    variables: 0,
  };
  let mut epochs = Vec::new();
  for _ in 0..2 {
    executor
      .start(&mut values, None, Item::Leaf)
      .expect("the operation starts");
    let mut seen: Vec<(FieldSite, _)> = Vec::new();
    let mut offers = 0;
    while let Some(request) = executor.poll_resolve(&mut values) {
      offers += 1;
      let (id, site) = (request.id(), request.site());
      match seen.iter().find(|(known, _)| *known == site) {
        Some((_, known)) => assert_eq!(*known, field(&request)),
        None => seen.push((site, field(&request))),
      }
      let is_list = request.field_type().nullable().list_item().is_some();
      let value = if is_list { Item::List } else { Item::Leaf };
      if epochs.last() != Some(&id.epoch()) {
        epochs.push(id.epoch());
      }
      executor.handle_resolved(&mut values, id, value);
    }
    // Two lists, and in them `id`, `other`, `a` for an `A`, `id`, `other`, `b` for a `B`, and `id`
    // and `other` for a `C`; `again` has no `other`.
    assert_eq!(offers, 2 + 2 * (3 + 3 + 2) + 2 * (2 + 2 + 1));
    // One for each field and type, though six parents ask, and `F`'s are numbered for each list.
    assert_eq!(seen.len(), 2 + (3 + 3 + 2) + (2 + 2 + 1));
    let mut numbers: Vec<_> = seen.iter().map(|(site, _)| site.get()).collect();
    numbers.sort_unstable();
    // The root has the first, and every other one was asked for.
    assert_eq!(numbers, (1..=seen.len() as u32).collect::<Vec<_>>());
  }
  // Each execution counts for itself.
  assert_eq!(epochs.len(), 2);
}

// ---- the table alone

type Table = Plan<'static, &'static str, Ref<'static>>;

/// A plan with `sites` sites and nothing collected.
fn table(sites: usize) -> Table {
  let mut plan = Plan::new();
  add_sites(&mut plan, sites);
  plan
}

fn add_sites(plan: &mut Table, sites: usize) {
  let none = FlatRun { start: 0, len: 0 };
  let ty = PackedType::named(Sym::new(0), TypeId::new(0));
  for _ in 0..sites {
    let row = super::NO_ROW;
    plan.push_site(Site::new(
      row,
      TypeId::new(0),
      ty,
      0,
      Class::Offered,
      none,
      0,
    ));
  }
}

/// Collects for `ty` at `site`: an answer that names the two by its price.
fn add(plan: &mut Table, site: u32, ty: u32) {
  let none = FlatRun { start: 0, len: 0 };
  let price = site * 1_000 + ty;
  let id = plan.push_collected(Collected::new(
    FieldSite(site),
    TypeId::new(ty),
    none,
    price,
    0,
    0,
  ));
  assert_eq!(id as usize, plan.collected.len() - 1);
}

/// What is found for `ty` at `site`, by its price.
fn found(plan: &Table, site: u32, ty: u32) -> Option<u32> {
  let id = plan.find(FieldSite(site), TypeId::new(ty))?;
  Some(plan.collected(id).price)
}

/// How many answers stand below `at`, and how deep the last of them does.
fn measure(plan: &Table, at: u32) -> (usize, usize) {
  if at == NONE {
    return (0, 0);
  }
  let below = plan.collected[at as usize].next.map(|at| measure(plan, at));
  let [(few, high), (others, higher)] = below;
  (1 + few + others, 1 + high.max(higher))
}

/// The types of a schema of `len`, in an order that looks like chance.
fn shuffled(len: u32, seed: u64) -> Vec<u32> {
  let mut types: Vec<u32> = (0..len).collect();
  types.sort_by_key(|&ty| mix(seed, u64::from(ty)));
  types
}

/// In whatever order the types come, each is found, and no further away than its number has bits.
#[test]
fn an_answer_is_found_by_its_site_and_type() {
  const TYPES: u32 = if cfg!(miri) { 24 } else { 300 };
  const BITS: usize = if cfg!(miri) { 5 } else { 9 };

  let rising: Vec<u32> = (0..TYPES).collect();
  // Every one of these shares its lowest bits with the one before.
  let apart: Vec<u32> = (0..BITS as u32).map(|bit| (1 << bit) - 1).collect();
  for order in [rising, shuffled(TYPES, 1), shuffled(TYPES, 2), apart] {
    let mut plan = table(2);
    for (at, &ty) in order.iter().enumerate() {
      assert_eq!(found(&plan, 1, ty), None);
      add(&mut plan, 1, ty);
      for &known in &order[..=at] {
        assert_eq!(found(&plan, 1, known), Some(1_000 + known));
      }
    }
    // Another site has none of them.
    assert!(order.iter().all(|&ty| found(&plan, 0, ty).is_none()));
    let (answers, deepest) = measure(&plan, plan.sites[1].collected);
    assert_eq!(answers, order.len());
    assert!(deepest <= BITS + 1, "{deepest} steps for {TYPES} types");
  }
}

/// What was added after a mark is gone, from the table and from every link, and what was there
/// before is found as before.
#[test]
fn a_restore_takes_back_answers_and_what_leads_to_them() {
  const COUNT: u32 = if cfg!(miri) { 12 } else { 40 };

  let types = shuffled(COUNT, 3);
  for kept in 0..types.len() {
    let (before, after) = types.split_at(kept);
    let mut plan = table(2);
    for &ty in before {
      add(&mut plan, 1, ty);
    }
    let mark = plan.mark();
    add_sites(&mut plan, 2);
    for &ty in after {
      add(&mut plan, 1, ty);
      // One site that the mark keeps and had no answer, and one that it does not keep.
      add(&mut plan, 0, ty);
      add(&mut plan, 3, ty);
    }
    assert_eq!(plan.sites_since(&mark), 2);
    plan.restore(mark);
    assert_eq!(plan.sites_since(&mark), 0);
    assert_eq!((plan.sites.len(), plan.collected.len()), (2, kept));
    for &ty in &types {
      let known = before.contains(&ty).then_some(1_000 + ty);
      assert_eq!(found(&plan, 1, ty), known);
      assert_eq!(found(&plan, 0, ty), None);
    }
    assert_eq!(measure(&plan, plan.sites[1].collected).0, kept);
    // The numbers that came free are given again, to other types.
    for &ty in after.iter().rev() {
      add(&mut plan, 1, ty);
    }
    for &ty in &types {
      assert_eq!(found(&plan, 1, ty), Some(1_000 + ty));
    }
  }
}

/// An answer that is there already for a site and type stays the one that is found.
#[test]
fn the_first_answer_for_a_type_stays() {
  let mut plan = table(1);
  for ty in [5, 1, 5] {
    add(&mut plan, 0, ty);
  }
  assert_eq!(plan.find(FieldSite::ROOT, TypeId::new(5)), Some(0));
  assert_eq!(plan.find(FieldSite::ROOT, TypeId::new(1)), Some(1));
}
