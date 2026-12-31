//! What is written, what is not, and what either costs. That an answer is the same with and without
//! is for `execute::plan::tests`, which run whole requests both ways.

use core::fmt::Write as _;
use std::{
  format,
  string::{String, ToString},
  vec::Vec,
};

use morandi_parser::graphql::syntactic::{self, executable_document};

use super::{FIRST_BYTES, Text};
use crate::{
  Executor, Leaf, Limits, Node, Response, Values,
  execute::plan::tests::{n, schema},
  json::{Error, Json, write_response_with},
};
use morandi_compiler::schema::{FieldRow, Schema};

/// What a `String` is, and how many bytes it takes.
const LONG: u32 = if cfg!(miri) { 1 << 12 } else { 1 << 20 };

/// A driver that reads all fields but those of the names in `lent`. A value is a number. A field of
/// it is the same number, and the elements of a list count from 1.
struct Reader<'a> {
  schema: &'a Schema,
  lent: &'a [&'a str],
  /// The name of a field that is null.
  null: &'a str,
  /// The types of odd numbers and of even ones.
  types: [&'static str; 2],
  len: usize,
  /// A leaf that is begun and not written.
  unwritten: u32,
  /// Whether it says of every leaf that it was written, whatever became of it.
  is_blind: bool,
  /// What the variables are. Each is given away: it is there for whoever asks first.
  variables: Vec<(&'static str, u32)>,
  /// How often a variable was asked for.
  asked: usize,
  /// How often a field was read off its parent.
  read: usize,
}

impl<'a> Reader<'a> {
  fn new(schema: &'a Schema, lent: &'a [&'a str]) -> Self {
    Self {
      schema,
      lent,
      null: "",
      types: [""; 2],
      len: 2,
      unwritten: 0,
      is_blind: false,
      variables: Vec::new(),
      asked: 0,
      read: 0,
    }
  }
}

impl Values for Reader<'_> {
  type Value = u32;

  fn is_null(&self, value: &u32) -> bool {
    *value == 0
  }

  fn as_bool(&self, value: &u32) -> Option<bool> {
    (*value < 3).then_some(*value == 1)
  }

  fn as_str<'a>(&'a self, _: &'a u32) -> Option<&'a str> {
    None
  }

  fn list_len(&self, _: &u32) -> Option<usize> {
    Some(self.len)
  }

  fn list_item(&mut self, _: &u32, index: usize) -> u32 {
    index as u32 + 1
  }

  fn type_name<'a>(&'a self, value: &'a u32) -> Option<&'a str> {
    Some(self.types[usize::from(value.is_multiple_of(2))])
  }

  fn coerce_leaf(&mut self, value: u32, leaf: Leaf<'_>) -> Option<u32> {
    Some(if leaf == Leaf::String { LONG } else { value })
  }

  fn variable(&mut self, name: &str) -> Option<u32> {
    self.asked += 1;
    let at = self.variables.iter().position(|&(one, _)| one == name)?;
    Some(self.variables.swap_remove(at).1)
  }

  fn reads(&self, field: FieldRow) -> bool {
    let definition = self.schema.field_at(field).expect("a field of the schema");
    !self.lent.contains(&self.schema.name(definition.name()))
  }

  fn read(&mut self, field: FieldRow, parent: &u32) -> Option<u32> {
    self.read += 1;
    let definition = self.schema.field_at(field).expect("a field of the schema");
    let is_null = self.schema.name(definition.name()) == self.null;
    Some(if is_null { 0 } else { *parent })
  }

  fn write_leaf<W: core::fmt::Write>(&self, value: &u32, json: &mut Json<W>) -> bool {
    let is_written = write(value, json).is_ok() && *value != self.unwritten;
    is_written || self.is_blind
  }
}

fn write<W: core::fmt::Write>(value: &u32, json: &mut Json<W>) -> Result<(), Error> {
  match *value {
    LONG => json.string(&"x".repeat(LONG as usize)),
    value => json.number(i64::from(value)),
  }
}

/// Runs the operation in `executor`, answering every field with `value`, and returns the paths of
/// the fields that were asked for.
fn drive<'a>(
  executor: &mut Executor<'_, &str, Reader<'a>>,
  reader: &mut Reader<'a>,
  value: u32,
) -> Vec<String> {
  let mut asked = Vec::new();
  while let Some(request) = executor.poll_resolve(reader) {
    let id = request.id();
    asked.push(request.path().to_string());
    executor.handle_resolved(reader, id, value);
  }
  asked
}

/// The response as JSON.
fn json(response: &Response<'_, u32>, text: &str) -> String {
  let mut json = String::new();
  write_response_with(&mut json, response, text, write).expect("a `String` takes everything");
  json
}

/// The nodes of a response, with the texts in quotation marks.
fn shape(node: &Node<'_, u32>) -> String {
  let below = |children: &crate::Children<'_, u32>| {
    let children = children.clone();
    let shown = children.map(|(key, child)| format!("{key}: {}", shape(&child)));
    shown.collect::<Vec<_>>().join(", ")
  };
  match node {
    Node::Leaf(value) => value.to_string(),
    Node::Written(text) => format!("written {text}"),
    Node::Siblings(text) => format!("siblings {text}"),
    Node::List(children) => format!("[{}]", below(children)),
    Node::Object(children) => format!("{{{}}}", below(children)),
    node => format!("{node:?}"),
  }
}

const SHOP: &str = "
  type Query { product: Product products: [Product] node: Node nodes: [Node] }
  type Mutation { first: Int second: Int }
  interface Node { id: Int }
  type Product implements Node { id: Int name: Int price: Money stock: Int part(size: Int): Int }
  type Money { cents: Int currency: Int shop: Shop }
  type Shop implements Node { id: Int stock: Int }
";

/// Runs `text` and returns the nodes of its response and the fields that were asked for.
fn shown(lent: &[&str], concrete: &'static str, text: &str) -> (String, String) {
  let schema = schema(SHOP);
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut reader = Reader::new(&schema, lent);
  reader.types = [concrete; 2];
  let mut executor = Executor::new(&schema, &document);
  executor.start(&mut reader, None, 1).expect("it starts");
  let asked = drive(&mut executor, &mut reader, 1).join(" ");
  let response = executor.poll_response().expect("everything was answered");
  assert_eq!(response.error_count(), 0);
  (shape(&response.data()), asked)
}

/// What nobody is asked for is one text for an object, one for fields that follow one another, and
/// one for the elements of a list behind its first. A field that is lent, and one with arguments,
/// has its own place.
#[test]
fn what_follows_one_another_is_one_text() {
  for (lent, text, nodes, asked) in [
    (
      &["product"][..],
      "{ product { id name price { cents } } }",
      r#"{product: written {"id":1,"name":1,"price":{"cents":1}}}"#,
      "product",
    ),
    (
      &["stock"],
      "{ product { id price { cents } stock name __typename } }",
      r#"{product: {id: siblings "id":1,"price":{"cents":1}, stock: 1, name: siblings "name":1,"__typename":"Product"}}"#,
      "product product.stock",
    ),
    (
      &[],
      "{ product { part price { currency } } }",
      r#"{product: {part: 1, price: siblings "price":{"currency":1}}}"#,
      "product product.part",
    ),
    (
      &[],
      "{ products { id } }",
      r#"{products: [0: written {"id":1}, 1: siblings {"id":2}]}"#,
      "products",
    ),
    (
      &["stock"],
      "{ products { id stock } }",
      r#"{products: [0: {id: siblings "id":1, stock: 1}, 1: {id: siblings "id":2, stock: 1}]}"#,
      "products products.0.stock products.1.stock",
    ),
  ] {
    let shown = shown(lent, "", text);
    assert_eq!((&*shown.0, &*shown.1), (nodes, asked), "{text}");
  }
}

/// It does not matter how far below it is that something is lent, nor that only one of the types
/// has it. What stands beside it is written all the same.
#[test]
fn a_subtree_with_a_lent_field_is_not_written() {
  let text =
    "{ node { id ... on Product { price { cents shop { id stock } } } ... on Shop { stock } } }";
  let (nodes, asked) = shown(&["stock"], "Product", text);
  assert_eq!(
    nodes,
    r#"{node: {id: siblings "id":1, price: {cents: siblings "cents":1, shop: {id: siblings "id":1, stock: 1}}}}"#
  );
  assert_eq!(asked, "node node.price.shop.stock");

  let text = "{ node { id ... on Product { name } ... on Shop { stock } } }";
  let (nodes, asked) = shown(&["stock"], "Product", text);
  assert_eq!(nodes, r#"{node: written {"id":1,"name":1}}"#);
  assert_eq!(asked, "node");
  let (nodes, asked) = shown(&["stock"], "Shop", text);
  assert_eq!(nodes, r#"{node: {id: siblings "id":1, stock: 1}}"#);
  assert_eq!(asked, "node node.stock");
}

/// The fields of the root are lent, whatever the driver says: those of a mutation run one after the
/// other.
#[test]
fn the_fields_of_the_root_are_lent() {
  let schema = schema(SHOP);
  for text in [
    "{ product { id } products { id } }",
    "mutation { first second }",
  ] {
    let document = syntactic::parse(executable_document, text).expect("the query parses");
    let mut reader = Reader::new(&schema, &[]);
    let mut executor = Executor::new(&schema, &document);
    executor.start(&mut reader, None, 1).expect("it starts");
    assert_eq!(drive(&mut executor, &mut reader, 1).len(), 2, "{text}");
  }
}

/// `depth` objects, each the child of the last, by fragments that stand side by side in the text.
/// The innermost has `end`.
fn chain(depth: usize, end: &str) -> String {
  let mut text = String::from("{ top { ...F0 } }");
  for at in 0..depth {
    let next = at + 1;
    write!(
      text,
      " fragment F{at} on Link {{ id next {{ ...F{next} }} }}"
    )
    .expect("a `String`");
  }
  write!(text, " fragment F{depth} on Link {{ {end} }}").expect("a `String`");
  text
}

const LINKS: &str = "type Query { top: Link } type Link { id: Int next: Link last: Int }";

/// A document nests as deep as it likes, and the native stack does not follow it.
#[cfg(feature = "std")]
#[test]
fn a_chain_of_any_length_is_written_on_a_small_stack() {
  const DEPTH: usize = if cfg!(miri) { 50 } else { 20_000 };

  let run = || {
    let schema = schema(LINKS);
    let text = chain(DEPTH, "id");
    let document = syntactic::parse(executable_document, text.as_str()).expect("the query parses");
    let mut reader = Reader::new(&schema, &[]);
    let mut executor = Executor::new(&schema, &document);
    executor.start(&mut reader, None, 1).expect("it starts");
    assert_eq!(drive(&mut executor, &mut reader, 1), ["top"]);
    assert_eq!(executor.split().1.slots.len(), 2);
    let response = executor.poll_response().expect("everything was answered");
    let Node::Object(mut fields) = response.data() else {
      panic!("the root is an object")
    };
    let Some((_, Node::Written(json))) = fields.next() else {
      panic!("`top` is written")
    };
    assert_eq!(json.matches("\"id\":1").count(), DEPTH + 1);
  };
  let small = std::thread::Builder::new().stack_size(256 * 1024);
  small.spawn(run).expect("a thread").join().expect("it fits");
}

/// Something that waits at the end of a chain makes nobody go through the chain again. Everything
/// is read once, and it is charged like a chain of which nothing is read.
#[test]
fn a_chain_is_read_once() {
  const DEPTH: usize = if cfg!(miri) { 100 } else { 4_000 };

  let schema = schema(LINKS);
  let text = chain(DEPTH, "id last");
  let document = syntactic::parse(executable_document, text.as_str()).expect("the query parses");
  let run = |lent: &[&str]| {
    let mut reader = Reader::new(&schema, lent);
    let mut executor = Executor::new(&schema, &document);
    executor.start(&mut reader, None, 1).expect("it starts");
    let asked = drive(&mut executor, &mut reader, 1).len();
    let charges = executor.charges();
    let state = executor.split().1;
    assert_eq!((state.given_back, state.is_full), (0, false));
    (reader.read, asked, state.slots.len(), charges)
  };
  let (read, asked, _, lent) = run(&["id", "next", "last"]);
  assert_eq!((read, asked), (0, 1 + 2 * DEPTH + 2));

  // The root and its one field, which is written whole.
  let (read, asked, slots, charges) = run(&[]);
  assert_eq!((read, asked, slots), (2 * DEPTH + 2, 1, 2));
  assert_eq!(charges, lent);

  // The root, each link with its `id`, and `last`.
  let (read, asked, slots, charges) = run(&["last"]);
  assert_eq!(
    (read, asked, slots),
    (2 * DEPTH + 1, 2, 1 + 2 * (DEPTH + 1) + 1)
  );
  assert_eq!(charges, lent);
}

/// It is the same for the objects of a list, whether what waits is in the first or in a later one.
#[test]
fn an_object_of_a_list_is_read_once() {
  const LEN: usize = 50;

  let schema = schema(SHOP);
  for (text, types, readings, asked) in [
    // `price`, `cents`, `shop` and `id` of each.
    (
      "{ products { price { cents shop { id stock } } } }",
      [""; 2],
      4 * LEN,
      LEN,
    ),
    // `id` of each, and `price`, `cents` and `shop` of each second.
    (
      "{ nodes { id ... on Product { price { cents shop { stock } } } } }",
      ["Shop", "Product"],
      LEN + 3 * LEN / 2,
      LEN / 2,
    ),
  ] {
    let document = syntactic::parse(executable_document, text).expect("the query parses");
    let mut reader = Reader::new(&schema, &["stock"]);
    reader.types = types;
    reader.len = LEN;
    let mut executor = Executor::new(&schema, &document);
    executor.start(&mut reader, None, 1).expect("it starts");
    assert_eq!(
      drive(&mut executor, &mut reader, 1).len(),
      1 + asked,
      "{text}"
    );
    assert_eq!(reader.read, readings, "{text}");
  }
}

/// What a ceiling has no room for is cut once in an execution, and nothing more is begun then that
/// could be cut. Each of these chains fits alone.
#[test]
fn it_is_cut_once() {
  const DEPTH: usize = if cfg!(miri) { 20 } else { 500 };
  const CHAINS: usize = if cfg!(miri) { 5 } else { 20 };

  let schema = schema(LINKS);
  let mut text = chain(DEPTH, "id").replace("{ top { ...F0 } }", "{ top { ALL } }");
  let all = (0..CHAINS).map(|at| format!("k{at}: next {{ ...F0 }} "));
  text = text.replace("ALL", &all.collect::<String>());
  let document = syntactic::parse(executable_document, text.as_str()).expect("the query parses");
  let run = |lent: &[&str]| {
    let limits = Limits::default().with_max_response_slots(n(5 * DEPTH as u32));
    let mut reader = Reader::new(&schema, lent);
    let mut executor = Executor::with_limits(&schema, &document, limits);
    executor.start(&mut reader, None, 1).expect("it starts");
    drive(&mut executor, &mut reader, 1);
    let is_full = executor.split().1.is_full;
    let response = executor.poll_response().expect("everything was answered");
    assert!(response.error_count() > 0);
    (reader.read, is_full)
  };
  let (read, is_full) = run(&[]);
  assert!(is_full);
  // As much as the ceiling holds is read in vain, and then once more in turn.
  assert!(read <= 2 * 5 * DEPTH + 2 * CHAINS, "{read} readings");
  assert_eq!(run(&["id", "next"]), (0, false));
}

/// So it is with a list. Of one whose elements are of several types the first says nothing of the
/// others, so it is read as far as there is room.
#[test]
fn a_list_is_cut_once() {
  const LEN: usize = if cfg!(miri) { 40 } else { 400 };

  let schema = schema(SHOP);
  let text = "{ nodes { id ... on Product { name } ... on Shop { stock } } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let limits = Limits::default().with_max_response_slots(n(2 * LEN as u32));
  let mut reader = Reader::new(&schema, &[]);
  reader.types = ["Shop", "Product"];
  reader.len = LEN;
  let mut executor = Executor::with_limits(&schema, &document, limits);
  executor.start(&mut reader, None, 1).expect("it starts");
  drive(&mut executor, &mut reader, 1);
  let response = executor.poll_response().expect("everything was answered");
  assert!(response.error_count() > 0);
  assert!((LEN..2 * LEN).contains(&reader.read), "{}", reader.read);
}

/// Whichever ceiling has no room for it, everything is as if nothing had been written ahead: the
/// response, and what was charged.
#[test]
fn a_cut_gives_everything_back() {
  const STEP: usize = if cfg!(miri) { 17 } else { 1 };

  let schema = schema(LINKS);
  // Every ceiling has something to refuse here at each level: fields that merge, names, positions,
  // and the pass over the fragments.
  let text = "{ top { id all: next { ...A } next { id long: id ...B } } }
    fragment A on Link { next { id last } next { first: last ...B } }
    fragment B on Link { next { id id behind: next { id } } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let run = |limits, lent: &[&str]| {
    let mut reader = Reader::new(&schema, lent);
    let mut executor = Executor::with_limits(&schema, &document, limits);
    if executor.start(&mut reader, None, 1).is_err() {
      return (String::new(), String::new(), executor.charges(), false);
    }
    drive(&mut executor, &mut reader, 1);
    let state = executor.split().1;
    let (written, is_full) = (String::from(state.text.as_str()), state.is_full);
    let response = executor.poll_response().expect("everything was answered");
    let json = json(&response, text);
    (json, written, executor.charges(), is_full)
  };
  let open = Limits::default();
  let (.., most, _) = run(open, &["last"]);
  let mut cut = [0u32; 4];
  for ceiling in (1..most.visits).step_by(STEP) {
    let ceiling = n(ceiling);
    for (at, limits) in [
      open.with_max_selection_visits(ceiling),
      open.with_max_response_slots(ceiling),
      open.with_max_response_metadata(ceiling),
      open.with_max_interned_bytes(ceiling),
    ]
    .into_iter()
    .enumerate()
    {
      let (json, written, charges, is_full) = run(limits, &["last"]);
      let (lent, _, was, _) = run(limits, &["id", "next", "last"]);
      assert_eq!(json, lent, "{limits:?}");
      if is_full {
        assert_eq!(charges, was, "{limits:?}");
        // Nothing is left of what was written, and nothing more is.
        assert_eq!(written, "", "{limits:?}");
        cut[at] += 1;
      }
    }
  }
  assert!(cfg!(miri) || cut.iter().all(|times| *times > 0), "{cut:?}");
}

/// A list is given up at its first element where the others cannot have room beside it, and nothing
/// of them is read.
#[test]
fn a_list_without_room_is_given_up_at_once() {
  const LEN: usize = if cfg!(miri) { 50 } else { 5_000 };

  let schema = schema(
    "type Query { items: [Item] shelf: Shelf } type Shelf { items: [Item] }
     type Item { id: Int name: Int part: Part } type Part { id: Int }",
  );
  for (text, readings) in [
    // The first element as any object, with its `id`, `name`, `part` and the `id` of that.
    ("{ items { id name part { id } } }", 4),
    // The list alone, ahead of its turn and in turn.
    ("{ shelf { items { id name part { id } } } }", 2),
  ] {
    let document = syntactic::parse(executable_document, text).expect("the query parses");
    // Each element takes five.
    let limits = Limits::default().with_max_response_slots(n(3 * LEN as u32));
    let mut reader = Reader::new(&schema, &[]);
    reader.len = LEN;
    let mut executor = Executor::with_limits(&schema, &document, limits);
    executor.start(&mut reader, None, 1).expect("it starts");
    drive(&mut executor, &mut reader, 1);
    let response = executor.poll_response().expect("everything was answered");
    let json = json(&response, text);
    assert!(json.contains(r#""items":null"#), "{json}");
    assert_eq!(reader.read, readings, "{text}");
  }
}

/// One that takes all the room to the last position is not given up.
#[test]
fn a_list_that_just_fits_is_written() {
  const LEN: u32 = 100;

  let schema = schema(SHOP);
  let text = "{ products { id name } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  // The root, its field, and three for each product.
  for (positions, errors, slots) in [(2 + 3 * LEN, 0, Some(4)), (1 + 3 * LEN, 1, None)] {
    let mut reader = Reader::new(&schema, &[]);
    reader.len = LEN as usize;
    let limits = Limits::default().with_max_response_slots(n(positions));
    let mut executor = Executor::with_limits(&schema, &document, limits);
    executor.start(&mut reader, None, 1).expect("it starts");
    drive(&mut executor, &mut reader, 1);
    let state = executor.split().1;
    assert_eq!(state.is_full, errors > 0);
    if let Some(slots) = slots {
      // The root, the list, its first element, and the others.
      assert_eq!(state.slots.len(), slots);
    }
    let response = executor.poll_response().expect("everything was answered");
    assert_eq!(response.error_count(), errors);
  }
}

/// A driver is asked for a variable once for a position, also where a selection is cut and
/// collected again: here a variable is there for as many as there are positions, and no more.
#[test]
fn a_condition_is_what_it_was_behind_a_cut() {
  const STEP: usize = if cfg!(miri) { 17 } else { 1 };

  let schema = schema(SHOP);
  let text = "query($v: Boolean!, $w: Boolean!) { product {
      a: price { ...P } b: price { ...P }
      c: price { cents @skip(if: $w) shop { id @include(if: $v) stock } }
      d: price { cents currency shop { id stock } } } }
    fragment P on Money { cents @include(if: $v) currency }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let run = |limits, lent: &[&str]| {
    let mut reader = Reader::new(&schema, lent);
    reader.variables = [("v", 1), ("v", 1), ("v", 1), ("w", 2)].to_vec();
    let mut executor = Executor::with_limits(&schema, &document, limits);
    executor.start(&mut reader, None, 1).expect("it starts");
    drive(&mut executor, &mut reader, 1);
    let is_full = executor.split().1.is_full;
    let response = executor.poll_response().expect("everything was answered");
    (json(&response, text), reader.asked, is_full)
  };
  let all = ["price", "cents", "currency", "shop", "id", "stock"];
  let open = Limits::default();
  assert_eq!(run(open, &["stock"]).1, 4);
  let mut cut = 0;
  for ceiling in (3..200).step_by(STEP) {
    let ceiling = n(ceiling);
    for limits in [
      open.with_max_response_slots(ceiling),
      open.with_max_response_metadata(ceiling),
    ] {
      let (is, asked, is_full) = run(limits, &["stock"]);
      let (was, as_often, _) = run(limits, &all);
      assert_eq!(is, was, "{limits:?}");
      assert!(asked <= 4 && as_often <= 4, "{limits:?}");
      cut += u32::from(is_full);
    }
  }
  assert!(cfg!(miri) || cut > 10, "{cut}");
}

/// What a condition was is of one operation, also where that was cut.
#[test]
fn the_next_operation_has_its_own_conditions() {
  let schema = schema(SHOP);
  let text = "query($v: Boolean!) { product {
      a: price { cents @include(if: $v) currency } b: price { cents currency shop { id } } } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let limits = Limits::default().with_max_response_slots(n(8));
  let mut executor = Executor::with_limits(&schema, &document, limits);
  for (value, a) in [
    (1, r#""a":{"cents":1,"currency":1}"#),
    (2, r#""a":{"currency":1}"#),
    (1, r#""a":{"cents":1,"currency":1}"#),
  ] {
    let mut reader = Reader::new(&schema, &[]);
    reader.variables.push(("v", value));
    executor.start(&mut reader, None, 1).expect("it starts");
    drive(&mut executor, &mut reader, 1);
    assert!(executor.split().1.is_full);
    let response = executor.poll_response().expect("everything was answered");
    let json = json(&response, text);
    assert!(json.contains(a), "{json}");
  }
}

/// A condition that cannot be read is no ceiling, and cuts like one: its error is the object's, and
/// is raised in turn.
#[test]
fn a_condition_that_cannot_be_read_cuts() {
  let schema = schema(SHOP);
  for (value, message) in [
    (None, "was not provided a runtime value"),
    (Some(0), "must not be null"),
    (Some(7), "must be a Boolean"),
  ] {
    let text = "query($v: Boolean!) { product { id price { cents }
      gone: price { cents @include(if: $v) currency } name } }";
    let document = syntactic::parse(executable_document, text).expect("the query parses");
    let run = |lent: &[&str]| {
      let mut reader = Reader::new(&schema, lent);
      reader.variables.extend(value.map(|value| ("v", value)));
      let mut executor = Executor::new(&schema, &document);
      executor.start(&mut reader, None, 1).expect("it starts");
      drive(&mut executor, &mut reader, 1);
      let is_full = executor.split().1.is_full;
      let response = executor.poll_response().expect("everything was answered");
      (json(&response, text), reader.asked, is_full)
    };
    let (is, asked, is_full) = run(&[]);
    assert_eq!((asked, is_full), (1, true), "{is}");
    assert!(is.contains(message), "{is}");
    assert_eq!(is, run(&["id", "price", "cents", "currency", "name"]).0);
  }
}

/// That an operation was cut is nothing to the next.
#[test]
fn the_next_operation_is_written_ahead() {
  let schema = schema(LINKS);
  let text = "query Long { top { next { next { next { next { next { id } } } } } } }
    query Short { top { next { id } } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut reader = Reader::new(&schema, &[]);
  let limits = Limits::default().with_max_response_slots(n(5));
  let mut executor = Executor::with_limits(&schema, &document, limits);
  for (name, errors, slots) in [("Long", 1, None), ("Short", 0, Some(2)), ("Long", 1, None)] {
    executor
      .start(&mut reader, Some(name), 1)
      .expect("it starts");
    drive(&mut executor, &mut reader, 1);
    let state = executor.split().1;
    assert_eq!(state.is_full, errors > 0, "{name}");
    if let Some(slots) = slots {
      assert_eq!(state.slots.len(), slots, "{name}");
    }
    let response = executor.poll_response().expect("everything was answered");
    assert_eq!(response.error_count(), errors, "{name}");
  }
}

/// The elements of a list take turns here: a shop is written whole, and something waits in the
/// product behind it.
#[test]
fn what_waits_stands_between_what_is_written() {
  let schema = schema(SHOP);
  let text = "{ nodes { id ... on Product { price { cents shop { stock } } } } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut reader = Reader::new(&schema, &["stock"]);
  reader.types = ["Shop", "Product"];
  reader.len = 6;
  let mut executor = Executor::new(&schema, &document);
  executor.start(&mut reader, None, 1).expect("it starts");
  let asked = drive(&mut executor, &mut reader, 1);
  let stocks = ["nodes.1", "nodes.3", "nodes.5"].map(|at| format!("{at}.price.shop.stock"));
  assert_eq!(asked[1..], stocks);
  let response = executor.poll_response().expect("everything was answered");
  let json = json(&response, text);
  let node = |at: u32| match at % 2 {
    1 => format!(r#"{{"id":{at}}}"#),
    _ => format!(r#"{{"id":{at},"price":{{"cents":{at},"shop":{{"stock":1}}}}}}"#),
  };
  let nodes = (1..=6).map(node).collect::<Vec<_>>().join(",");
  assert_eq!(json, format!(r#"{{"data":{{"nodes":[{nodes}]}}}}"#));
}

/// Of what gets a slot the text holds the members that are written, and no more than a key and a
/// bracket for each object around it.
#[test]
fn a_text_has_little_that_nobody_reads() {
  let schema = schema(SHOP);
  let text = "{ products { id price { cents shop { id stock } } name } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut reader = Reader::new(&schema, &["stock"]);
  let mut executor = Executor::new(&schema, &document);
  executor.start(&mut reader, None, 1).expect("it starts");
  drive(&mut executor, &mut reader, 1);
  let state = executor.split().1;
  // A run begins behind a byte that is not its own.
  assert_eq!(
    state.text.as_str(),
    concat!(
      r#"{"id":1,"price":{"cents":1,"shop":{"id":1{"name":1"#,
      r#"[{"id":2,"price":{"cents":2,"shop":{"id":2{"name":2"#,
    )
  );

  // Of the first product no leaf is written, though each is begun.
  reader.unwritten = 1;
  executor.start(&mut reader, None, 1).expect("it starts");
  drive(&mut executor, &mut reader, 1);
  let state = executor.split().1;
  assert_eq!(
    state.text.as_str(),
    r#"{"price":{"shop":[{"id":2,"price":{"cents":2,"shop":{"id":2{"name":2"#
  );

  // Of the even elements `stock` waits.
  let text = "{ nodes { id ... on Product { name } ... on Shop { stock } } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut reader = Reader::new(&schema, &["stock"]);
  reader.types = ["Product", "Shop"];
  reader.len = 4;
  let mut executor = Executor::new(&schema, &document);
  executor.start(&mut reader, None, 1).expect("it starts");
  drive(&mut executor, &mut reader, 1);
  let state = executor.split().1;
  assert_eq!(
    state.text.as_str(),
    r#"{"id":1,"name":1}[{"id":2[{"id":3,"name":3},{"id":4"#
  );
}

/// Wherever the text is full, in the middle of a key as well, the response is the same. A key is
/// longer here than what it stands for, so there is room behind one for which there was none.
#[test]
fn a_text_can_be_full_anywhere() {
  const STEP: usize = if cfg!(miri) { 17 } else { 1 };

  let schema = schema(SHOP);
  let text = "{ product { id
      the_price_of_it: price { cents }
      the_name_of_it: name
      what_it_is_of_all: __typename
      another_one_of_it: price { its_shop: shop { id } currency }
      stock } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let run = |bytes, is_blind| {
    let limits = Limits::default().with_max_written_bytes(n(bytes));
    let mut reader = Reader::new(&schema, &["stock"]);
    reader.is_blind = is_blind;
    let mut executor = Executor::with_limits(&schema, &document, limits);
    executor.start(&mut reader, None, 1).expect("it starts");
    drive(&mut executor, &mut reader, 1);
    let response = executor.poll_response().expect("everything was answered");
    assert!(response.written_len() <= bytes as usize);
    json(&response, text)
  };
  let open = run(1_000, false);
  assert!(open.len() < 250, "{open}");
  for bytes in (1..250).step_by(STEP) {
    assert_eq!(run(bytes, false), open, "{bytes} bytes");
    // The text knows better than a driver that does not look whether its leaf was written.
    assert_eq!(run(bytes, true), open, "{bytes} bytes");
  }
}

/// A list that is refused in the middle takes its text along, and the text before it stands.
#[test]
fn a_list_that_is_taken_back_takes_its_text_along() {
  let schema = schema(SHOP);
  let text = "{ product { id name } products { id name } }";
  let document = syntactic::parse(executable_document, text).expect("the query parses");
  let mut reader = Reader::new(&schema, &[]);
  reader.len = 4;
  // The root, its two fields, `product`'s two, and two of the four products.
  let limits = Limits::default().with_max_response_slots(n(1 + 2 + 2 + 2 * 3));
  let mut executor = Executor::with_limits(&schema, &document, limits);
  executor.start(&mut reader, None, 1).expect("it starts");
  drive(&mut executor, &mut reader, 1);
  let state = executor.split().1;
  assert_eq!(state.text.as_str(), r#"{"id":1,"name":1}"#);
  assert_eq!((state.positions, state.slots.len()), (1 + 2 + 2, 3));
  assert_eq!(state.given_back, 2 * 3);
  let response = executor.poll_response().expect("everything was answered");
  assert_eq!(response.error_count(), 1);
  let json = json(&response, text);
  assert!(
    json.ends_with(r#""data":{"product":{"id":1,"name":1},"products":null}}"#),
    "{json}"
  );
}

/// What was written of an object that is null now stands in the text and in no response, so it is not
/// told to whoever makes room for one.
#[test]
fn what_is_gone_is_not_counted_as_written() {
  let schema = schema("type Query { a: A } type A { big: String bad: Int! }");
  for (text, written, left) in [
    ("{ a { big bad } }", 1, 0),
    ("{ a { big bad } b: a { big } }", 2, 1),
    ("{ a { big } b: a { big } }", 2, 2),
  ] {
    let document = syntactic::parse(executable_document, text).expect("the query parses");
    let mut reader = Reader::new(&schema, &[]);
    reader.null = "bad";
    let mut executor = Executor::new(&schema, &document);
    executor.start(&mut reader, None, 1).expect("it starts");
    drive(&mut executor, &mut reader, 1);
    let longs = |len: usize| len / LONG as usize;
    assert_eq!(longs(executor.split().1.text.len()), written);
    let response = executor.poll_response().expect("everything was answered");
    let told = response.written_len();
    let json = json(&response, text);
    assert_eq!((longs(told), longs(json.len())), (left, left));
    assert!(told < json.len(), "{told} of {}", json.len());
    assert_eq!(json.contains(r#""a":null"#), text.contains("bad"));
  }
}

/// What a text and the list of what is unfinished hold after an operation is within their ceilings,
/// and the next operation finds it there.
#[test]
fn an_operation_leaves_no_more_than_its_ceilings() {
  const BYTES: u32 = 4_096;
  const POSITIONS: u32 = 512;

  let schema = schema(LINKS);
  // Of each link its `id`, its `next` and what stands around them: some twenty bytes.
  let text = chain(100, "id");
  let document = syntactic::parse(executable_document, text.as_str()).expect("the query parses");
  let limits = Limits::default()
    .with_max_response_slots(n(POSITIONS))
    .with_max_written_bytes(n(BYTES));
  let mut reader = Reader::new(&schema, &[]);
  let mut executor = Executor::with_limits(&schema, &document, limits);
  let mut settled = None;
  for _ in 0..4 {
    executor.start(&mut reader, None, 1).expect("it starts");
    drive(&mut executor, &mut reader, 1);
    let held = executor.retained();
    assert!(FIRST_BYTES < held.text && held.text <= BYTES as usize);
    assert!(100 <= held.unfinished && held.unfinished <= 2 * POSITIONS as usize);
    assert_eq!(*settled.get_or_insert(held), held);
  }
}

/// It takes no more than it may, and is never larger.
#[test]
fn a_text_says_where_it_is_full() {
  let mut text = Text::new(1_000);
  assert_eq!(text.capacity(), 0);
  text.push("ab").expect("there is room");
  assert_eq!(text.capacity(), FIRST_BYTES);
  text.push(&"c".repeat(597)).expect("there is room");
  assert_eq!((text.len(), text.capacity()), (599, 599));
  // Twice as much would be more than it may.
  text.push("d").expect("there is room");
  assert_eq!((text.len(), text.capacity()), (600, 1_000));
  text.push(&"e".repeat(399)).expect("there is room");
  text.push("fg").expect_err("there is room for one");
  text.push("f").expect("there is room for one");
  text.push("").expect("nothing needs no room");
  write!(text, "g").expect_err("it is full");
  assert_eq!((text.len(), text.capacity()), (1_000, 1_000));

  text.truncate(2);
  assert_eq!(text.as_str(), "ab");
  text.push_key(false, "id").expect("there is room");
  text.push_name("Product").expect("there is room");
  assert_eq!(text.as_str(), r#"ab,"id":"Product""#);
  assert_eq!(text.since(3).range(), 3..17);
}

/// Without memory it is as full as at its ceiling, and what was written stands.
#[cfg(feature = "std")]
#[test]
fn a_text_without_memory_is_full() {
  use crate::response::{allow_allocations, refuse_allocations_of_at_least};

  let mut text = Text::new(1 << 20);
  text.push("ab").expect("there is room");
  let long = "c".repeat(FIRST_BYTES);
  refuse_allocations_of_at_least(FIRST_BYTES);
  let refused = text.push(&long).is_err();
  let short = text.push("d").is_ok();
  allow_allocations();
  assert!(refused && short);
  assert_eq!(text.as_str(), "abd");
  text.push(&long).expect("there is memory again");
}
