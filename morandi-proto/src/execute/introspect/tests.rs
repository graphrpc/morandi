//! What reading `__type(name:)`'s literal costs: the allocations, and the passes charged for them.
//!
//! `morandi/tests/proto_introspection.rs` holds the answers a literal gets, escapes applied and a
//! block string dedented, from outside. What it cannot see is what an answer costs, because both
//! instruments are this crate's own: the counting allocator, which only a `std` build of these
//! tests installs, and the visit ledger's `spent`, which only a test build has.

use morandi_compiler::schema::Schema;
use morandi_parser::graphql::syntactic::{self, type_system_document};

use super::{Read, literal_type};
use crate::{
  collect::{Visits, byte_units},
  response::allocations,
};

/// A type name longer than thirty-two bytes, so that a `String` grown a byte at a time would
/// reallocate on the way to holding it.
const NAME: &str = "IntrospectionNameLongerThanThirtyTwo";

/// The schema the cases look [`NAME`] up in.
const SDL: &str = "type Query { a: Int } type IntrospectionNameLongerThanThirtyTwo { a: Int }";

/// [`SDL`], built.
fn schema() -> Schema {
  let document = syntactic::parse(type_system_document, SDL).expect("the SDL parses");
  Schema::build(&document).expect("the SDL is a schema")
}

/// [`NAME`] as an inline string, delimiters included, that the walk hands out whole.
fn plain() -> String {
  format!("\"{NAME}\"")
}

/// [`NAME`] as an inline string whose every character is a fixed-width escape, so that the walk
/// hands its value out a character, and a piece, at a time.
fn escaped() -> String {
  let mut spelling = String::from("\"");
  for ch in NAME.chars() {
    // `\u{5c}` is the backslash, so this writes the escape the walk reads.
    spelling.push_str(&format!("\u{5c}u{:04X}", u32::from(ch)));
  }
  spelling.push('"');
  spelling
}

/// A name its escapes split is assembled in one allocation, reserved at the length the first walk
/// added up; a name the walk hands out whole is looked up in place, with none.
///
/// [`NAME`] is past thirty-two bytes and its escaped spelling hands it out a byte at a time, so a
/// `String` that grew as the pieces arrived would reallocate on the way and read as more than one.
#[test]
fn an_escaped_name_is_assembled_in_one_allocation() {
  let schema = schema();
  let declared = schema.type_by_name(NAME.as_bytes()).map(|(id, _)| id);
  assert!(declared.is_some(), "the fixture declares `{NAME}`");

  // A spelling, and the allocations reading it may make.
  for (spelling, allowed) in [(plain(), 0), (escaped(), 1)] {
    let mut visits = Visits::new(u32::MAX);
    let before = allocations();
    let read = literal_type(&schema, spelling.as_bytes(), &mut visits);
    let allocated = allocations() - before;
    let Read::Named(found) = read else {
      panic!("`{spelling}` is a name, and the ledger has room to read it")
    };
    assert_eq!(found, declared, "`{spelling}` names the type");
    assert_eq!(
      allocated, allowed,
      "reading `{spelling}` allocated {allocated} times"
    );
  }
}

/// A name is charged one pass over its spelling per walk: one for a name the walk hands out whole,
/// whose lookup rides on that walk, and three for a name it assembles — the walk, the copy, and
/// the lookup of the copy.
#[test]
fn a_name_is_charged_a_pass_per_walk() {
  let schema = schema();

  // A spelling, and the passes over it that reading it is charged.
  for (spelling, passes) in [(plain(), 1), (escaped(), 3)] {
    let mut visits = Visits::new(u32::MAX);
    let read = literal_type(&schema, spelling.as_bytes(), &mut visits);
    assert!(
      matches!(read, Read::Named(Some(_))),
      "`{spelling}` names the type"
    );
    assert_eq!(
      visits.spent(),
      byte_units(spelling.len()) * passes,
      "`{spelling}`"
    );
  }
}

/// An interface's `possibleTypes` charges each bitset word when entered rather than upfront, so a
/// slot refusal on an early implementor does not spend visits on unread trailing words and starve a
/// sibling field.
#[test]
fn possible_types_refusal_does_not_spend_visits_on_unread_words() {
  use core::{fmt::Write as _, num::NonZeroU32};

  use morandi_parser::graphql::syntactic::executable_document;

  use crate::{
    Executor, Kind, Leaf, Limits, Node, Resource, Segment, Values,
    json::{Json, write_response_with},
  };

  struct EmptySpace;

  impl Values for EmptySpace {
    type Value = ();

    fn is_null(&self, _: &()) -> bool {
      false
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

    fn coerce_leaf(&mut self, (): (), _: Leaf<'_>) -> Option<()> {
      Some(())
    }

    fn variable(&mut self, _: &str) -> Option<()> {
      None
    }
  }

  let mut sdl = String::from(
    "interface I { x: Int @deprecated }\n\
     type A implements I { x: Int @deprecated }\n\
     type Query { i: I }\n",
  );
  for i in 0..260 {
    let _ = writeln!(sdl, "type F{i} {{ x: Int }}");
  }
  let schema_doc =
    syntactic::parse(type_system_document, sdl.as_str()).expect("fixture SDL parses");
  let schema = Schema::build(&schema_doc).expect("fixture SDL builds");

  let query = r#"{ t: __type(name: "I") { t: possibleTypes { name } fields { name } } }"#;
  let document = syntactic::parse(executable_document, query).expect("fixture query parses");

  let limits = Limits::new()
    .with_max_response_slots(NonZeroU32::new(4).unwrap())
    .with_max_selection_visits(NonZeroU32::new(24).unwrap());

  let mut space = EmptySpace;
  let mut executor = Executor::with_limits(&schema, &document, limits);
  executor
    .start(&mut space, None, ())
    .expect("introspection query starts");
  assert!(executor.poll_resolve(&mut space).is_none());

  let response = executor.poll_response().expect("response is ready");
  let errors: Vec<_> = response.errors().collect();
  assert_eq!(errors.len(), 1, "expected only the ResponseSlots error");
  assert_eq!(errors[0].kind(), Kind::ExecutorBudget);
  assert_eq!(errors[0].resource(), Some(Resource::ResponseSlots));

  let fields_is_empty_list = match response.data() {
    Node::Object(mut root) => match root.next() {
      Some((_, Node::Object(mut ty))) => ty.any(|(k, v)| {
        if k != Segment::Field("fields") {
          return false;
        }
        match v {
          Node::List(mut items) => items.next().is_none(),
          _ => false,
        }
      }),
      _ => false,
    },
    _ => false,
  };
  assert!(
    fields_is_empty_list,
    "sibling `fields` should resolve to []"
  );

  let mut rendered = String::new();
  write_response_with(&mut rendered, &response, query, |(), json: &mut Json<_>| {
    json.null()
  })
  .expect("response renders to JSON");
  assert!(
    rendered.ends_with(r#","data":{"t":{"t":null,"fields":[]}}}"#),
    "unexpected rendered JSON: {rendered}"
  );
}

/// Repeated `possibleTypes` aliases stop scanning bitset words and allocating slots once
/// `given_back` crosses `max_response_slots`.
#[test]
fn possible_types_aliases_stop_scanning_after_rollback_exhaustion() {
  use core::{fmt::Write as _, num::NonZeroU32};

  use morandi_parser::graphql::syntactic::executable_document;

  use crate::{Executor, Kind, Leaf, Limits, Resource, Values};

  const MAX_SLOTS: u32 = if cfg!(miri) { 24 } else { 100 };
  const ALIASES: usize = if cfg!(miri) { 6 } else { 10 };
  const IMPLEMENTORS: usize = if cfg!(miri) { 18 } else { 90 };
  const PADDING_WORDS: usize = if cfg!(miri) { 2 } else { 10 };

  struct EmptySpace;

  impl Values for EmptySpace {
    type Value = ();

    fn is_null(&self, _: &()) -> bool {
      false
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
    fn coerce_leaf(&mut self, (): (), _: Leaf<'_>) -> Option<()> {
      Some(())
    }
    fn variable(&mut self, _: &str) -> Option<()> {
      None
    }
  }

  let run = |padding_words: usize| -> (u64, u32, usize) {
    let mut sdl = String::from("interface I { x: Int }\ntype Query { i: I }\n");
    for i in 0..(padding_words * 64) {
      let _ = writeln!(sdl, "type F{i} {{ x: Int }}");
    }
    for i in 0..IMPLEMENTORS {
      let _ = writeln!(sdl, "type T{i} implements I {{ x: Int }}");
    }
    let schema_doc =
      syntactic::parse(type_system_document, sdl.as_str()).expect("fixture SDL parses");
    let schema = Schema::build(&schema_doc).expect("fixture SDL builds");

    let mut query = String::from(r#"{ __type(name: "I") {"#);
    for i in 0..ALIASES {
      let _ = write!(query, " p{i}: possibleTypes {{ name }}");
    }
    query.push_str(" } }");
    let document =
      syntactic::parse(executable_document, query.as_str()).expect("fixture query parses");

    let limits = Limits::new()
      .with_max_response_slots(NonZeroU32::new(MAX_SLOTS).unwrap())
      .with_max_selection_visits(NonZeroU32::new(10_000).unwrap());

    let mut space = EmptySpace;
    let mut executor = Executor::with_limits(&schema, &document, limits);
    executor
      .start(&mut space, None, ())
      .expect("introspection query starts");
    assert!(executor.poll_resolve(&mut space).is_none());

    let given_back = executor.split_ref().1.given_back;
    let visits = executor.split_ref().1.visits.spent();
    let response = executor.poll_response().expect("response is ready");
    let slot_errors = response
      .errors()
      .filter(|err| {
        err.kind() == Kind::ExecutorBudget && err.resource() == Some(Resource::ResponseSlots)
      })
      .count();
    assert_eq!(response.error_count(), ALIASES);
    (given_back, visits, slot_errors)
  };

  let (base_given_back, base_visits, base_errors) = run(0);
  let (padded_given_back, padded_visits, padded_errors) = run(PADDING_WORDS);

  // Root (1) + `__type` (1) + `ALIASES` slots = `2 + ALIASES` live slots before `p0`, leaving
  // `free = MAX_SLOTS - (2 + ALIASES)`. `p0` and `p1` each build and roll back `free` slots
  // (`given_back = 2 * free > MAX_SLOTS`), and later aliases refuse on entry before scanning
  // bitset words.
  let expected_given_back = u64::from(2 * (MAX_SLOTS - 2 - u32::try_from(ALIASES).unwrap()));
  assert_eq!(base_given_back, expected_given_back);
  assert_eq!(padded_given_back, expected_given_back);
  assert_eq!(base_errors, ALIASES);
  assert_eq!(padded_errors, ALIASES);
  assert_eq!(
    padded_visits - base_visits,
    u32::try_from(2 * PADDING_WORDS).unwrap(),
    "only the first two aliases should scan the leading zero bitset words"
  );
}

/// Generic introspection lists (`fields`, `enumValues`, etc.) also refuse on entry before
/// scanning members once `given_back` exceeds `max_response_slots`.
#[test]
fn generic_introspection_list_aliases_stop_scanning_after_rollback_exhaustion() {
  use core::{fmt::Write as _, num::NonZeroU32};

  use morandi_parser::graphql::syntactic::executable_document;

  use crate::{Executor, Kind, Leaf, Limits, Resource, Values};

  const MAX_SLOTS: u32 = if cfg!(miri) { 24 } else { 100 };
  const ALIASES: usize = if cfg!(miri) { 6 } else { 10 };
  const LIVE_FIELDS: usize = if cfg!(miri) { 18 } else { 90 };
  const DEPRECATED_PREFIX: usize = if cfg!(miri) { 6 } else { 20 };

  struct EmptySpace;

  impl Values for EmptySpace {
    type Value = ();

    fn is_null(&self, _: &()) -> bool {
      false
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
    fn coerce_leaf(&mut self, (): (), _: Leaf<'_>) -> Option<()> {
      Some(())
    }
    fn variable(&mut self, _: &str) -> Option<()> {
      None
    }
  }

  let run = |deprecated_prefix: usize| -> (u64, u32, usize) {
    let mut sdl = String::from("type Query { b: Big }\ntype Big {\n");
    for i in 0..deprecated_prefix {
      let _ = writeln!(sdl, "  d{i}: Int @deprecated");
    }
    for i in 0..LIVE_FIELDS {
      let _ = writeln!(sdl, "  f{i}: Int");
    }
    sdl.push_str("}\n");
    let schema_doc =
      syntactic::parse(type_system_document, sdl.as_str()).expect("fixture SDL parses");
    let schema = Schema::build(&schema_doc).expect("fixture SDL builds");

    let mut query = String::from(r#"{ __type(name: "Big") {"#);
    for i in 0..ALIASES {
      let _ = write!(query, " a{i}: fields {{ name }}");
    }
    query.push_str(" } }");
    let document =
      syntactic::parse(executable_document, query.as_str()).expect("fixture query parses");

    let limits = Limits::new()
      .with_max_response_slots(NonZeroU32::new(MAX_SLOTS).unwrap())
      .with_max_selection_visits(NonZeroU32::new(10_000).unwrap());

    let mut space = EmptySpace;
    let mut executor = Executor::with_limits(&schema, &document, limits);
    executor
      .start(&mut space, None, ())
      .expect("introspection query starts");
    assert!(executor.poll_resolve(&mut space).is_none());

    let given_back = executor.split_ref().1.given_back;
    let visits = executor.split_ref().1.visits.spent();
    let response = executor.poll_response().expect("response is ready");
    let slot_errors = response
      .errors()
      .filter(|err| {
        err.kind() == Kind::ExecutorBudget && err.resource() == Some(Resource::ResponseSlots)
      })
      .count();
    assert_eq!(response.error_count(), ALIASES);
    (given_back, visits, slot_errors)
  };

  let (base_given_back, base_visits, base_errors) = run(0);
  let (dep_given_back, dep_visits, dep_errors) = run(DEPRECATED_PREFIX);

  let expected_given_back = u64::from(2 * (MAX_SLOTS - 2 - u32::try_from(ALIASES).unwrap()));
  assert_eq!(base_given_back, expected_given_back);
  assert_eq!(dep_given_back, expected_given_back);
  assert_eq!(base_errors, ALIASES);
  assert_eq!(dep_errors, ALIASES);
  assert_eq!(
    dep_visits - base_visits,
    u32::try_from(2 * DEPRECATED_PREFIX).unwrap(),
    "only the first two aliases should scan the leading deprecated fields"
  );
}

/// Oversized known-length introspection lists (such as a union's `possibleTypes`) refuse
/// immediately at the shared list door without building and rolling back elements, leaving the
/// rollback allowance intact for later siblings.
#[test]
fn oversized_union_possible_types_refuses_without_spending_rollback_allowance() {
  use core::num::NonZeroU32;

  use morandi_parser::graphql::syntactic::executable_document;

  use crate::{
    Executor, Kind, Leaf, Limits, Resource, Values,
    json::{Json, write_response_with},
  };

  #[derive(Clone, Copy, Debug)]
  enum Val {
    Root,
    Xs,
    Int(i32),
  }

  struct Sp;

  impl Values for Sp {
    type Value = Val;

    fn is_null(&self, _: &Val) -> bool {
      false
    }

    fn as_bool(&self, _: &Val) -> Option<bool> {
      None
    }

    fn as_str<'a>(&'a self, _: &'a Val) -> Option<&'a str> {
      None
    }

    fn list_len(&self, value: &Val) -> Option<usize> {
      match value {
        Val::Xs => Some(1),
        Val::Root | Val::Int(_) => None,
      }
    }

    fn list_item(&mut self, value: &Val, index: usize) -> Val {
      match (value, index) {
        (Val::Xs, 0) => Val::Int(1),
        _ => unreachable!("unexpected list access: {value:?}[{index}]"),
      }
    }

    fn type_name<'a>(&'a self, _: &'a Val) -> Option<&'a str> {
      None
    }

    fn coerce_leaf(&mut self, value: Val, _: Leaf<'_>) -> Option<Val> {
      Some(value)
    }

    fn variable(&mut self, _: &str) -> Option<Val> {
      None
    }
  }

  let sdl = "
    type Query { xs: [Int] u: U }
    union U = T1 | T2 | T3 | T4 | T5
    type T1 { x: Int }
    type T2 { x: Int }
    type T3 { x: Int }
    type T4 { x: Int }
    type T5 { x: Int }
  ";
  let query = r#"{
    __type(name: "U") {
      a: possibleTypes { name }
      b: possibleTypes { name }
      c: possibleTypes { name }
    }
    xs
  }"#;
  let schema_doc = syntactic::parse(type_system_document, sdl).expect("fixture SDL parses");
  let schema = Schema::build(&schema_doc).expect("fixture SDL builds");
  let document = syntactic::parse(executable_document, query).expect("fixture query parses");

  let limits = Limits::new().with_max_response_slots(NonZeroU32::new(10).unwrap());
  let mut space = Sp;
  let mut executor = Executor::with_limits(&schema, &document, limits);
  executor
    .start(&mut space, None, Val::Root)
    .expect("operation starts cleanly");

  while let Some(req) = executor.poll_resolve(&mut space) {
    let id = req.id();
    assert_eq!(req.name(), "xs");
    executor.handle_resolved(&mut space, id, Val::Xs);
  }

  assert_eq!(executor.split_ref().1.given_back, 0);

  let response = executor.poll_response().expect("response is ready");
  let errors: Vec<_> = response
    .errors()
    .map(|e| (e.kind(), e.resource(), e.path().to_string()))
    .collect();
  assert_eq!(
    errors,
    vec![
      (
        Kind::ExecutorBudget,
        Some(Resource::ResponseSlots),
        "__type.a".to_owned(),
      ),
      (
        Kind::ExecutorBudget,
        Some(Resource::ResponseSlots),
        "__type.b".to_owned(),
      ),
      (
        Kind::ExecutorBudget,
        Some(Resource::ResponseSlots),
        "__type.c".to_owned(),
      ),
    ]
  );

  let mut rendered = String::new();
  write_response_with(
    &mut rendered,
    &response,
    query,
    |val, json: &mut Json<_>| match val {
      Val::Int(n) => json.int_leaf(i64::from(*n)),
      _ => json.null(),
    },
  )
  .expect("response renders to JSON");
  assert!(
    rendered.ends_with(r#","data":{"__type":{"a":null,"b":null,"c":null},"xs":[1]}}"#),
    "unexpected rendered JSON: {rendered}"
  );
}

/// Every introspection list whose exact length is known without scanning (`interfaces`,
/// `Directive.locations`, and `directives`/`args`/`enumValues`/`inputFields` with
/// `includeDeprecated: true`) refuses immediately with `given_back == 0`, while filtered lists
/// (`includeDeprecated: false`, `fields`, and `types`) pass `None` and succeed when the emitted
/// length fits.
#[test]
fn known_length_introspection_lists_refuse_early_and_filtered_lists_fit() {
  use core::num::NonZeroU32;

  use morandi_parser::graphql::syntactic::executable_document;

  use crate::{Executor, Kind, Leaf, Limits, Resource, Values};

  struct EmptySpace;

  impl Values for EmptySpace {
    type Value = ();

    fn is_null(&self, _: &()) -> bool {
      false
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
    fn coerce_leaf(&mut self, (): (), _: Leaf<'_>) -> Option<()> {
      Some(())
    }
    fn variable(&mut self, _: &str) -> Option<()> {
      None
    }
  }

  let build = |sdl: &str| -> Schema {
    let schema_doc = syntactic::parse(type_system_document, sdl).expect("fixture SDL parses");
    Schema::build(&schema_doc).expect("fixture SDL builds")
  };
  let run_on = |schema: &Schema,
                query: &str,
                max_slots: u32|
   -> (u64, Vec<(Kind, Option<Resource>, String)>) {
    let document = syntactic::parse(executable_document, query).expect("fixture query parses");
    let limits = Limits::new().with_max_response_slots(NonZeroU32::new(max_slots).unwrap());
    let mut space = EmptySpace;
    let mut executor = Executor::with_limits(schema, &document, limits);
    executor
      .start(&mut space, None, ())
      .expect("operation starts cleanly");
    assert!(executor.poll_resolve(&mut space).is_none());
    let given_back = executor.split_ref().1.given_back;
    let response = executor.poll_response().expect("response is ready");
    let errors = response
      .errors()
      .map(|e| (e.kind(), e.resource(), e.path().to_string()))
      .collect();
    (given_back, errors)
  };
  let run = |sdl: &str, query: &str, max_slots: u32| {
    let schema = build(sdl);
    run_on(&schema, query, max_slots)
  };
  let minimal_schema = build("type Query { a: Int }");

  // 1. `interfaces`: 3 interfaces with 2 slots remaining -> immediate refusal, `given_back == 0`.
  let (given_back, errors) = run(
    "interface I1 { x: Int } interface I2 { x: Int } interface I3 { x: Int } \
     type O implements I1 & I2 & I3 { x: Int } type Query { o: O }",
    r#"{ __type(name: "O") { a: interfaces { name } b: interfaces { name } } }"#,
    6,
  );
  assert_eq!(given_back, 0);
  assert_eq!(
    errors,
    vec![
      (
        Kind::ExecutorBudget,
        Some(Resource::ResponseSlots),
        "__type.a".to_owned(),
      ),
      (
        Kind::ExecutorBudget,
        Some(Resource::ResponseSlots),
        "__type.b".to_owned(),
      ),
    ]
  );

  // 2. `Directive.locations`: `@d` has 5 locations; 10 slots live before `@d.locations`, so
  // `max_slots = 14` leaves 4 < 5 -> immediate refusal, `given_back == 0`.
  let (given_back, errors) = run(
    "directive @d on QUERY | MUTATION | SUBSCRIPTION | FIELD | OBJECT type Query { x: Int }",
    "{ __schema { directives { locations } } }",
    14,
  );
  assert_eq!(given_back, 0);
  assert_eq!(
    errors,
    vec![(
      Kind::ExecutorBudget,
      Some(Resource::ResponseSlots),
      "__schema.directives.0.locations".to_owned(),
    )]
  );

  // 3. `directives(includeDeprecated: true)`: 5 built-in directives, 3 slots live, `max_slots = 7`
  // leaves 4 < 5 -> immediate refusal, `given_back == 0`.
  let (given_back, errors) = run_on(
    &minimal_schema,
    "{ __schema { directives(includeDeprecated: true) { name } } }",
    7,
  );
  assert_eq!(given_back, 0);
  assert_eq!(
    errors,
    vec![(
      Kind::ExecutorBudget,
      Some(Resource::ResponseSlots),
      "__schema.directives".to_owned(),
    )]
  );

  // 4. `enumValues`: `includeDeprecated: true` (4 > 3 remaining) refuses with `given_back == 0`;
  // `includeDeprecated: false` (1 active + `name` = 2 <= 2 remaining) succeeds.
  let enum_schema =
    build("enum E { A B @deprecated C @deprecated D @deprecated } type Query { e: E }");
  let (given_back, errors) = run_on(
    &enum_schema,
    r#"{ __type(name: "E") { a: enumValues(includeDeprecated: true) { name } b: enumValues(includeDeprecated: true) { name } } }"#,
    7,
  );
  assert_eq!(given_back, 0);
  assert_eq!(errors.len(), 2);
  let (given_back, errors) = run_on(
    &enum_schema,
    r#"{ __type(name: "E") { enumValues { name } } }"#,
    5,
  );
  assert_eq!(given_back, 0);
  assert!(
    errors.is_empty(),
    "filtered enumValues should fit: {errors:?}"
  );

  // 5. `inputFields`: `includeDeprecated: true` (4 > 3 remaining) refuses with `given_back == 0`;
  // `includeDeprecated: false` (1 active + `name` = 2 <= 2 remaining) succeeds.
  let input_schema = build(
    "input In { a: Int b: Int @deprecated c: Int @deprecated d: Int @deprecated } type Query { q(i: In): Int }",
  );
  let (given_back, errors) = run_on(
    &input_schema,
    r#"{ __type(name: "In") { a: inputFields(includeDeprecated: true) { name } b: inputFields(includeDeprecated: true) { name } } }"#,
    7,
  );
  assert_eq!(given_back, 0);
  assert_eq!(errors.len(), 2);
  let (given_back, errors) = run_on(
    &input_schema,
    r#"{ __type(name: "In") { inputFields { name } } }"#,
    5,
  );
  assert_eq!(given_back, 0);
  assert!(
    errors.is_empty(),
    "filtered inputFields should fit: {errors:?}"
  );

  // 6. `args` (`__Field.args` and `__Directive.args`): `includeDeprecated: true` (4 > 3 remaining)
  // refuses with `given_back == 0`; `includeDeprecated: false` (1 active + `name` = 2 <= 2
  // remaining) succeeds. `__Field.args` is non-null (`[__InputValue!]!`), so failing `a` discards
  // `fields[0]` before sibling `b` runs.
  let args_schema = build(
    "type Query { f(a: Int, b: Int @deprecated, c: Int @deprecated, d: Int @deprecated): Int }",
  );
  let (given_back, errors) = run_on(
    &args_schema,
    r#"{ __type(name: "Query") { fields { a: args(includeDeprecated: true) { name } b: args(includeDeprecated: true) { name } } } }"#,
    9,
  );
  assert_eq!(given_back, 0);
  assert_eq!(
    errors,
    vec![(
      Kind::ExecutorBudget,
      Some(Resource::ResponseSlots),
      "__type.fields.0.a".to_owned(),
    )]
  );
  let (given_back, errors) = run_on(
    &args_schema,
    r#"{ __type(name: "Query") { fields { args { name } } } }"#,
    7,
  );
  assert_eq!(given_back, 0);
  assert!(errors.is_empty(), "filtered args should fit: {errors:?}");
  // `__Directive.args`: 10 slots live before `@d.args` (Root + `__schema` + `directives` + 6
  // directives + `args`), `max_slots = 13` leaves 3 < 4 -> immediate refusal, `given_back == 0`.
  let (given_back, errors) = run(
    "directive @d(a: Int, b: Int @deprecated, c: Int @deprecated, d: Int @deprecated) on FIELD \
     type Query { x: Int }",
    "{ __schema { directives { args(includeDeprecated: true) { name } } } }",
    13,
  );
  assert_eq!(given_back, 0);
  assert_eq!(
    errors,
    vec![(
      Kind::ExecutorBudget,
      Some(Resource::ResponseSlots),
      "__schema.directives.0.args".to_owned(),
    )]
  );

  // 7. `fields(includeDeprecated: true)` passes `None` so reserved meta-fields (`__typename`,
  // `__schema`, `__type`) do not cause a false refusal when the single user field fits.
  let (given_back, errors) = run_on(
    &minimal_schema,
    r#"{ __type(name: "Query") { fields(includeDeprecated: true) { name } } }"#,
    5,
  );
  assert_eq!(given_back, 0);
  assert!(errors.is_empty(), "Query.fields should fit: {errors:?}");

  // 8. `__Schema.types` passes `None` so unreferenced built-in scalars (`Float`, `ID`) do not
  // cause a false refusal when the introspected types fit exactly.
  let introspected = minimal_schema
    .types()
    .iter()
    .filter(|def| def.is_introspected())
    .count();
  assert!(
    introspected < minimal_schema.types().len(),
    "fixture should have unreferenced built-in scalars"
  );
  let (given_back, errors) = run_on(
    &minimal_schema,
    "{ __schema { types { name @skip(if: true) } } }",
    u32::try_from(3 + introspected).unwrap(),
  );
  assert_eq!(given_back, 0);
  assert!(
    errors.is_empty(),
    "introspected types should fit: {errors:?}"
  );
}
