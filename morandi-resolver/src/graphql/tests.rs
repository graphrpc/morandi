use core::error::Error;
use std::sync::{Arc, Mutex};

use morandi_compiler::schema::Schema;
use morandi_parser::{graphql::Syntactic, lexer::tokora::utils::IntoComponents as _};
use morandi_proto::{
  EnumLeaf, FieldRequest, Leaf, Limits, Owned, SourceField,
  coerce::Input as _,
  json::{self, DEFAULT_MAX_DEPTH, Json},
  session::{
    self, FieldCx, FieldError, OpRequest, OpenRefusal, OperationKinds, Resolution, Resolve,
    Session, SessionLimits, SourceCx,
  },
};

use super::{
  Table,
  value::{Datum, Space, leaf_of, write_leaf},
  written::arguments,
};
use crate::{
  Answers, Arguments, Failure, Fields, Held, Holds, Input, Kind, Local, Member, Object, Output,
  Resolver, Root, Shared, Type, Utf8Bytes, Value, Written, arguments as takes, enumeration, input,
  now, object, read,
  testing::{in_both_kinds, tables_of_both_kinds},
};

in_both_kinds!(
  a_leaf_is_what_its_type_allows,
  a_value_says_what_execution_asks,
  an_argument_is_what_the_schema_makes_of_it,
  an_argument_that_cannot_be_read_says_why,
  a_variable_is_read_before_anything_runs,
);

fn schema(sdl: &str) -> Arc<Schema> {
  let parsed = Syntactic::new().type_system_document(sdl, &mut ());
  Arc::new(Schema::build(parsed.unwrap().document()).unwrap())
}

// ---- what a resolver answers

fn a_leaf_is_what_its_type_allows<K: Holds<Vec<i32>> + Holds<Root>>() {
  let schema = schema(
    "type Query { order: Order other: Other day: Day }
     enum Order { NEWEST OLDEST }
     enum Other { RANDOM }
     scalar Day",
  );
  let (order_id, _) = schema.type_by_name(b"Order").unwrap();
  let order = EnumLeaf::new(order_id, "Order");
  let told = |leaf: Leaf<'_>, value: Value<K>| {
    leaf_of(&schema, value, leaf).map(|value| {
      let mut json = Json::new(String::new());
      write_leaf(&Datum::Answered(value), &mut json).unwrap();
      json.into_inner()
    })
  };
  let text = |text: &'static str| Value::Text(text.into());
  let list = || Output::<K>::into_value(vec![1]);
  let some_object = || Value::Object(Object::named(Held::new(Root), "Order"));
  let rows: [(Leaf<'_>, Value<K>, Option<&str>); 39] = [
    (Leaf::Int, Value::Int(7), Some("7")),
    (Leaf::Int, Value::Int(2_147_483_647), Some("2147483647")),
    (Leaf::Int, Value::Int(2_147_483_648), None),
    (Leaf::Int, Value::Int(-2_147_483_648), Some("-2147483648")),
    (Leaf::Int, Value::Float(1.0), None),
    (Leaf::Int, text("7"), None),
    (Leaf::Float, Value::Float(1.5), Some("1.5")),
    (Leaf::Float, Value::Int(3), Some("3.0")),
    // The last whole number up to which a `Float` has each, and the first that it does not have.
    (
      Leaf::Float,
      Value::Int(9_007_199_254_740_992),
      Some("9007199254740992.0"),
    ),
    (Leaf::Float, Value::Int(9_007_199_254_740_993), None),
    (Leaf::Float, Value::Float(f64::NAN), None),
    (Leaf::Float, Value::Float(f64::INFINITY), None),
    (Leaf::Float, text("1.5"), None),
    (Leaf::String, text("a\"b"), Some(r#""a\"b""#)),
    (Leaf::String, Value::Int(7), None),
    (Leaf::String, Value::Enum("NEWEST"), None),
    (Leaf::Boolean, Value::Bool(true), Some("true")),
    (Leaf::Boolean, Value::Int(1), None),
    (Leaf::Id, text("a"), Some(r#""a""#)),
    // An `ID` is text, and so never a number that a client would round.
    (Leaf::Id, Value::Int(7), Some(r#""7""#)),
    (
      Leaf::Id,
      Value::Int(9_007_199_254_740_993),
      Some(r#""9007199254740993""#),
    ),
    (Leaf::Id, Value::Float(7.0), None),
    (
      Leaf::Enum(order),
      Value::Enum("NEWEST"),
      Some(r#""NEWEST""#),
    ),
    // Two that the enum does not have, and one of them is a name of the schema.
    (Leaf::Enum(order), Value::Enum("LOUDEST"), None),
    (Leaf::Enum(order), Value::Enum("RANDOM"), None),
    (Leaf::Enum(order), text("NEWEST"), None),
    (Leaf::Scalar("Day"), Value::Bool(false), Some("false")),
    (Leaf::Scalar("Day"), Value::Int(7), Some("7")),
    // As every number beyond an `Int` is written.
    (
      Leaf::Scalar("Day"),
      Value::Int(2_147_483_648),
      Some(r#""2147483648""#),
    ),
    (Leaf::Scalar("Day"), Value::Float(0.5), Some("0.5")),
    (Leaf::Scalar("Day"), Value::Float(f64::NAN), None),
    (Leaf::Scalar("Day"), text("monday"), Some(r#""monday""#)),
    (
      Leaf::Scalar("Day"),
      Value::Enum("MONDAY"),
      Some(r#""MONDAY""#),
    ),
    (Leaf::Scalar("Day"), list(), None),
    (Leaf::Scalar("Day"), some_object(), None),
    (Leaf::Enum(order), some_object(), None),
    (Leaf::String, list(), None),
    (Leaf::Boolean, text("true"), None),
    (Leaf::Int, Value::Bool(true), None),
  ];
  for (leaf, value, expected) in rows {
    let shown = format!("{leaf} of {value:?}");
    assert_eq!(told(leaf, value).as_deref(), expected, "{shown}");
  }
}

/// Execution asks a variable what a directive and introspection read of it, and an answer what it is
/// made of.
fn a_value_says_what_execution_asks<K>()
where
  K: Holds<Root> + Holds<Clerk> + Holds<()> + Holds<Whatever> + Days + Holds<Vec<i32>>,
{
  use session::Space as _;

  let clerk = Held::new(Clerk::default());
  let mut space = Sp::<K>::new(K::days(), clerk, Held::new(()));
  let text = || Written::Text("Day".into());
  let list = || Datum::Answered(Output::<K>::into_value(vec![7, 8]));
  let object = Datum::Answered(Value::Object(Object::named(Held::new(Root), "Query")));

  for null in [Datum::Answered(Value::Null), Datum::Written(Written::Null)] {
    assert!(space.is_null(&null));
  }
  for value in [Datum::Root, list(), Datum::Written(Written::Bool(false))] {
    assert!(!space.is_null(&value));
  }
  let bool = |value| Datum::Written(Written::Bool(value));
  assert_eq!(space.as_bool(&bool(true)), Some(true));
  assert_eq!(space.as_bool(&bool(false)), Some(false));
  assert_eq!(space.as_bool(&Datum::Written(text())), None);
  assert_eq!(space.as_str(&Datum::Written(text())), Some("Day"));
  assert_eq!(space.as_str(&bool(true)), None);

  assert_eq!(space.list_len(&list()), Some(2));
  assert_eq!(space.list_len(&object), None);
  let item = space.list_item(&list(), 1);
  assert!(matches!(item, Datum::Answered(Value::Int(8))), "{item:?}");
  assert_eq!(space.type_name(&object), Some("Query"));
  assert_eq!(space.type_name(&list()), None);
}

// ---- what a client writes

const FIELD: &str = "
  type Query {
    field(
      id: ID, int: Int, float: Float, text: String, flag: Boolean, order: Order, day: Day
      range: Range, list: [Int!], nested: [[Int]]
    ): Int
    has(first: Int! = 3, by: Order! = NEWEST, within: Range = {to: 5}, days: [Day!] = [1]): Int
  }
  enum Order { NEWEST OLDEST }
  input Range { from: Int = 1, to: Int!, within: Range }
  scalar Day
";

/// Whoever is asked for a field here writes down what was written for it.
struct Reads<K: Kind> {
  schema: Arc<Schema>,
  read: Vec<Result<Fields<K>, Failure>>,
}

type Sp<K> = Space<Clerk, K>;

impl<K: Kind> Resolve<'static, Utf8Bytes, Sp<K>, (), Owned<Utf8Bytes>> for Reads<K>
where
  Clerk: Resolver,
{
  fn field(
    &mut self,
    cx: &mut FieldCx<'_, Utf8Bytes, Sp<K>, ()>,
    field: &FieldRequest<'_, 'static, Utf8Bytes, Datum<K>, Owned<Utf8Bytes>>,
  ) -> Resolution<Datum<K>> {
    let read = arguments(&self.schema, field.arguments(), cx.variables());
    self.read.push(read);
    Resolution::Value(Datum::Answered(Value::Null))
  }

  fn source(
    &mut self,
    _: &mut SourceCx<'_, Utf8Bytes, Sp<K>, ()>,
    _: &SourceField<'_, 'static, Utf8Bytes, Datum<K>, Owned<Utf8Bytes>>,
  ) -> Resolution<(), Datum<K>> {
    Resolution::Error(FieldError::new("there is none"))
  }
}

/// The resolver here. It notes what is reported.
#[derive(Clone, Default)]
struct Clerk(Arc<Mutex<Vec<String>>>);

impl Resolver for Clerk {
  type Context = ();
  type Error = Failure;

  fn report(&self, _: &(), field: &str, error: &(dyn Error + 'static)) {
    self.0.lock().unwrap().push(format!("{field}: {error}"));
  }
}

/// A scalar of the schema's own, which is any whole number, or an object or a list.
struct Day;

impl<K: Kind> Input<K> for Day {
  fn describe() -> Type {
    Type::Named("Day")
  }

  fn read(written: &Written<K>) -> Result<Self, Failure> {
    match written {
      Written::Int(-1) => Err(Failure::internal("the calendar is gone")),
      Written::Int(_) | Written::Object(_) | Written::List(_) => Ok(Self),
      written => Err(written.mismatch("a day")),
    }
  }
}

/// Reads whatever was written for `field` or `has`.
struct Whatever;

impl<K: Kind> Arguments<K> for Whatever {
  fn describe() -> Vec<Member<K>> {
    vec![Member::of::<Option<Day>>("day")]
  }

  fn read(_: &Fields<K>) -> Result<Self, Failure> {
    Ok(Self)
  }
}

/// A table that reads a `Day`, over a schema of which the rows need no more.
trait Days: Kind {
  fn days() -> Table<Clerk, Self>;
}

macro_rules! days {
  ($kind:ty) => {
    impl Days for $kind {
      fn days() -> Table<Clerk, Self> {
        let day = now(|_: &Clerk, _: &Root, _: &Whatever, _| Ok::<_, Failure>(1));
        let answers = [object("Query", [("day", day)])];
        let answers = answers.into_iter().collect::<Answers<Clerk, Self>>();
        let schema = schema("type Query { day(day: Day): Int } scalar Day");
        answers.check(&schema).unwrap()
      }
    }
  };
}

days!(Shared);
days!(Local);

/// Opens `query` and reads what was written for its fields. `Err` is what refuses the request.
fn reads<K: Holds<Root> + Holds<Clerk> + Holds<()> + Holds<Whatever> + Days>(
  clerk: &Clerk,
  query: &str,
  variables: &str,
) -> Result<Vec<Result<String, String>>, String> {
  let schema = schema(FIELD);
  let query = Utf8Bytes::copy_from_str(query);
  let parsed = Syntactic::new().executable_document(&query, &mut ());
  let document = parsed.unwrap().into_components().document;
  let holder = Owned::new(Arc::clone(&schema), Arc::new(document), query).unwrap();
  let tape = json::read(variables, DEFAULT_MAX_DEPTH).unwrap();
  let variables = tape.root();
  assert!(variables.kind().is_object());
  let mut session = Session::new(SessionLimits::new(1));
  let op = session.reserve(None).unwrap();
  let request = OpRequest::new(
    holder,
    None,
    &variables,
    Sp::<K>::new(K::days(), Held::new(clerk.clone()), Held::new(())),
    Datum::Root,
    (),
    OperationKinds::QUERY,
    None,
    Limits::new(),
  );
  match session.open(op, request) {
    Ok(_) => {}
    Err(OpenRefusal::Variables(errors)) => {
      let errors: Vec<_> = errors.errors().map(|error| error.to_string()).collect();
      return Err(errors.join("; "));
    }
    Err(other) => panic!("{other:?}"),
  }
  let mut reads = Reads::<K> {
    schema,
    read: Vec::new(),
  };
  session.poll_resolve(&mut reads, usize::MAX);
  let read = reads.read.into_iter();
  Ok(
    read
      .map(|read| {
        read
          .map(|read| fields(&read))
          .map_err(|failure| failure.message().to_owned())
      })
      .collect(),
  )
}

/// `from: 1, to: 2`, in the order of the names.
fn fields<K: Kind>(fields: &Fields<K>) -> String {
  let mut shown: Vec<_> = fields
    .iter()
    .map(|(name, written)| format!("{name}: {}", value(written)))
    .collect();
  shown.sort();
  shown.join(", ")
}

fn value<K: Kind>(written: &Written<K>) -> String {
  match written {
    Written::Null => "null".to_owned(),
    Written::Bool(value) => value.to_string(),
    Written::Int(value) => value.to_string(),
    Written::Float(value) => format!("{value:?}"),
    Written::Text(text) => format!("{text:?}"),
    Written::Enum(name) => name.to_string(),
    Written::List(items) => {
      let items: Vec<_> = items.iter().map(value).collect();
      format!("[{}]", items.join(", "))
    }
    Written::Object(object) => format!("{{{}}}", fields(object)),
    Written::Own(_) => "its own".to_owned(),
  }
}

fn an_argument_is_what_the_schema_makes_of_it<
  K: Holds<Root> + Holds<Clerk> + Holds<()> + Holds<Whatever> + Days,
>() {
  let rows = [
    // Written out, with each coercion that a schema asks for.
    (
      r#"{ field(id: 7, int: 1, float: 1, text: "a\n", flag: true, order: OLDEST) }"#,
      "{}",
      r#"flag: true, float: 1.0, id: "7", int: 1, order: OLDEST, text: "a\n""#,
    ),
    (
      "{ field(list: 1, nested: 2, range: {to: 2}) }",
      "{}",
      "list: [1], nested: [[2]], range: {from: 1, to: 2}",
    ),
    (
      "{ field(nested: [1, [2, null], null]) }",
      "{}",
      "nested: [[1], [2, null], null]",
    ),
    // `null` is no argument that is left out.
    ("{ field(int: null) }", "{}", "int: null"),
    ("{ field }", "{}", ""),
    // The schema's defaults.
    (
      "{ has }",
      "{}",
      "by: NEWEST, days: [1], first: 3, within: {from: 1, to: 5}",
    ),
    (
      "{ has(first: 4, within: null, days: []) }",
      "{}",
      "by: NEWEST, days: [], first: 4, within: null",
    ),
    // Variables: of the request, of the operation's own default, and none.
    (
      "query($id: ID, $range: Range, $order: Order, $float: Float) {
         field(id: $id, range: $range, order: $order, float: $float)
       }",
      r#"{"id": 8, "range": {"to": 2, "within": {"to": 3, "from": null}}, "order": "NEWEST", "float": 2}"#,
      r#"float: 2.0, id: "8", order: NEWEST, range: {from: 1, to: 2, within: {from: null, to: 3}}"#,
    ),
    (
      "query($int: Int = 4, $text: String) { field(int: $int, text: $text) }",
      "{}",
      "int: 4",
    ),
    (
      "query($int: Int = 4) { field(int: $int) }",
      r#"{"int": null}"#,
      "int: null",
    ),
    (
      "query($first: Int) { has(first: $first) }",
      "{}",
      "by: NEWEST, days: [1], first: 3, within: {from: 1, to: 5}",
    ),
    // Variables inside of what is written out. One that is left out leaves its field out.
    (
      "query($to: Int!, $from: Int) { field(range: {from: $from, to: $to}, list: [$to, 9]) }",
      r#"{"to": 4}"#,
      "list: [4, 9], range: {from: 1, to: 4}",
    ),
    // A scalar of the schema's own, in any form.
    (
      r#"{ field(day: {week: 3, names: ["a", RED, null], deep: {at: 1.5, on: true}}) }"#,
      "{}",
      r#"day: {deep: {at: 1.5, on: true}, names: ["a", RED, null], week: 3}"#,
    ),
    (
      "query($x: Int, $y: Int) { field(day: {a: $x, b: [$x, $y], c: $y}) }",
      r#"{"x": 4}"#,
      "day: {a: 4, b: [4, null]}",
    ),
    (
      "query($day: Day) { field(day: $day) }",
      r#"{"day": {"a": [1, 2.5, "x", true, null], "b": -9223372036854775808}}"#,
      r#"day: {a: [1, 2.5, "x", true, null], b: -9223372036854775808}"#,
    ),
  ];
  for (query, variables, expected) in rows {
    let read = reads::<K>(&Clerk::default(), query, variables);
    assert_eq!(read, Ok(vec![Ok(expected.to_owned())]), "{query}");
  }
  // Signed zero and extreme decimal underflow normalize cleanly instead of rounding to 1.0.
  let signed_zero = reads::<K>(
    &Clerk::default(),
    "{ field(day: [-0.0, 0.0, -1e-500]) }",
    "{}",
  );
  assert_eq!(
    signed_zero,
    Ok(vec![Ok("day: [-0.0, 0.0, -0.0]".to_owned())])
  );
  let underflow_query = format!("{{ field(day: 1{}e-999999) }}", "0".repeat(99_999));
  let underflow = reads::<K>(&Clerk::default(), &underflow_query, "{}");
  assert_eq!(underflow, Ok(vec![Ok("day: 0.0".to_owned())]));
}

fn an_argument_that_cannot_be_read_says_why<
  K: Holds<Root> + Holds<Clerk> + Holds<()> + Holds<Whatever> + Days,
>() {
  let rows = [
    (
      "{ field(day: 9223372036854775808) }",
      "{}",
      "`day`: a whole number does not fit 64 bits with a sign",
    ),
    (
      "{ field(day: 1e999) }",
      "{}",
      "`day`: a number is not finite",
    ),
    // The document is valid: the variable has a default. The request takes it away.
    (
      "query($to: Int = 1) { field(range: {to: $to}) }",
      r#"{"to": null}"#,
      "`range`: Variable \"$to\" of non-null type \"Int!\" must not be null.",
    ),
  ];
  for (query, variables, expected) in rows {
    let read = reads::<K>(&Clerk::default(), query, variables);
    assert_eq!(read, Ok(vec![Err(expected.to_owned())]), "{query}");
  }
  // A decimal whose fraction offsets an exponent past core's direct-parse limit still overflows.
  let huge = format!("0.{}1e999999", "0".repeat(99_998));
  let huge_query = format!("{{ field(day: {huge}) }}");
  assert_eq!(
    reads::<K>(&Clerk::default(), &huge_query, "{}"),
    Ok(vec![Err("`day`: a number is not finite".to_owned())])
  );
  let huge_var = format!(r#"{{"day": {huge}}}"#);
  assert_eq!(
    reads::<K>(
      &Clerk::default(),
      "query($day: Day) { field(day: $day) }",
      &huge_var
    ),
    Err("Variable \"$day\" got invalid value: a number is not finite".to_owned())
  );
}

/// A scalar of the schema's own is asked of what reads it, for a variable and for its default.
fn a_variable_is_read_before_anything_runs<
  K: Holds<Root> + Holds<Clerk> + Holds<()> + Holds<Whatever> + Days,
>() {
  let clerk = Clerk::default();
  let rows = [
    (
      "query($day: Day) { field(day: $day) }",
      r#"{"day": "monday"}"#,
      "Variable \"$day\" got invalid value: expected a day, found a String",
    ),
    (
      "query($day: Day = MONDAY) { field(day: $day) }",
      "{}",
      "Variable \"$day\" default value is invalid: expected a day, found MONDAY",
    ),
    (
      "query($day: Day) { field(day: $day) }",
      r#"{"day": 9223372036854775808}"#,
      "Variable \"$day\" got invalid value: a whole number does not fit 64 bits with a sign",
    ),
    (
      "query($int: Int) { field(int: $int) }",
      r#"{"int": 2147483648}"#,
      "Variable \"$int\" got invalid value: Int cannot represent value: 2147483648.",
    ),
  ];
  for (query, variables, expected) in rows {
    let read = reads::<K>(&clerk, query, variables);
    assert_eq!(read, Err(expected.to_owned()), "{query}");
  }
  assert!(clerk.0.lock().unwrap().is_empty());
  // What a reader keeps from the client is reported, under the name of the scalar.
  let read = reads::<K>(
    &clerk,
    "query($day: Day) { field(day: $day) }",
    r#"{"day": -1}"#,
  );
  assert_eq!(
    read,
    Err("Variable \"$day\" got invalid value: internal error".to_owned())
  );
  assert_eq!(*clerk.0.lock().unwrap(), ["Day: the calendar is gone"]);
}

// ---- a table and a schema

struct Product {
  id: Utf8Bytes,
}

object!(Product = "Product");

struct Range {
  to: i32,
}
input!(Range = "Range" { to: "to" });
#[derive(Clone, Copy)]
enum Order {
  Newest,
}
enumeration!(Order = "Order" { Newest = "NEWEST" });
struct Asked {
  first: i32,
  range: Option<Range>,
  by: Order,
}
takes!(Asked {
  first: "first",
  range: "range",
  by: "by"
});

tables_of_both_kinds! {
fn a_table_agrees_with_a_schema() {
  // What introspection reads has rows too, and nobody has to answer them.
  let schema = schema(
    "type Query { product: Product found: Found node: Node }
     union Found = Product
     interface Node { id: ID! }
     type Product implements Node { id: ID! }",
  );
  // An object stands for a union or an interface that it is one of.
  let product = || read(|_: &Root| Some(Product { id: "tea".into() }));
  let query = object(
    "Query",
    [
      ("product", product()),
      ("found", product()),
      ("node", product()),
    ],
  );
  let id = read(|product: &Product| product.id.clone());
  let table = [query, object("Product", [("id", id)])]
    .into_iter()
    .collect::<Answers<Clerk, K>>()
    .check(&schema)
    .unwrap();
  assert!(Arc::ptr_eq(&table.schema, &schema));
  assert_eq!(
    format!("{:?}", table.clone()),
    "[Query.product, Query.found, Query.node, Product.id]"
  );
  // A field is found by its row in the schema.
  for (of, field) in [("Query", "product"), ("Product", "id")] {
    let (of, _) = schema.type_by_name(of.as_bytes()).unwrap();
    let field = schema.sym(field.as_bytes()).unwrap();
    let (row, _) = schema.field_row(of, field).unwrap();
    assert!(table.rows.asked(row.get()).is_some());
  }
}

/// All that a schema says is compared: types, lists and nulls, arguments, enums and input objects.
fn each_mismatch_with_a_schema_is_said() {
  let schema = schema(
    "type Query {
       count(first: Int, range: Range, by: Order!, last: Int): Int!
       names: [String!]! found: Found other: Int
     }
     union Found = Cat type Cat { lives: Int }
     input Range { to: Int! from: Int }
     enum Order { NEWEST OLDEST }",
  );
  let count = now(|_: &Clerk, _: &Root, args: &Asked, _| {
    let Order::Newest = args.by;
    Ok::<_, Failure>(args.range.as_ref().map(|range| range.to + args.first))
  });
  let query = object(
    "Query",
    [
      ("count", count),
      ("names", read(|_: &Root| vec![None::<String>])),
      ("found", read(|_: &Root| 1)),
    ],
  );
  let answers = [query].into_iter().collect::<Answers<Clerk, K>>();
  let wrong = answers.check(&schema).unwrap_err();
  let mut wrong: Vec<_> = wrong.iter().collect();
  // Its fields stand in the order that the schema keeps them in.
  wrong.sort_unstable();
  assert_eq!(
    wrong,
    [
      "`Order` has the value `OLDEST`, which \
        `morandi_resolver::graphql::tests::Order` does not read",
      "`Query.count` is `Int!`, and its answer gives `Int`",
      "`Query.count` takes `last`, which nothing reads",
      "`Query.found` is `Found`, and its answer gives `Int!`",
      "`Query.names` is `[String!]!`, and its answer gives `[String]!`",
      "`Range` takes `from`, which nothing reads",
      "nothing answers `Cat`",
      "nothing answers `Query.other`",
      "the argument `first` of `Query.count` is `Int`, and it is read as `Int!`",
    ]
  );
}
}

#[test]
fn a_table_of_a_shared_program_crosses_threads() {
  const fn crosses<T: Send + Sync>() {}
  crosses::<Table<Clerk, Shared>>();
}

/// What an error prints is not said again by its source, so that a chain of them says each thing once.
#[test]
fn a_program_that_is_none_says_why_once() {
  let refused = |text: &str| {
    let none: [crate::ObjectAnswers<Clerk, Shared>; 0] = [];
    let refused = super::Program::of(text, none, Clerk(Arc::default())).err();
    let refused = refused.expect("there is no program");
    let source = refused.source().expect("it has a cause");
    assert!(source.source().is_none());
    (refused.to_string(), source.to_string())
  };
  let (told, cause) = refused("type Query { one: One }");
  assert_eq!(told, "the text of the program is no schema");
  assert!(cause.contains("One"), "{cause}");
  assert_eq!(
    refused("type Query { one: Int }"),
    (
      String::from("the answers of the program do not agree with its schema"),
      String::from("nothing answers `Query`"),
    )
  );
}

/// A text nests as deep as whoever gives it allows, and 24 levels where nobody says more.
#[test]
fn a_program_of_a_deep_text_is_given_its_depth() {
  let text = |lists: usize| {
    let (open, close) = ("[".repeat(lists), "]".repeat(lists));
    format!("scalar Any type Query {{ one(of: Any = {open}{close}): Int }}")
  };
  let refused = |text: &str, depth: Option<usize>| {
    let none: [crate::ObjectAnswers<Clerk, Shared>; 0] = [];
    let clerk = Clerk(Arc::default());
    let program = match depth {
      Some(depth) => super::Program::of_depth(text, depth, none, clerk),
      None => super::Program::of(text, none, clerk),
    };
    // What nobody answers is found behind the text.
    matches!(program.err(), Some(super::ProgramError::Schema(_)))
  };
  // The type's own brackets and the arguments' are two more.
  assert!(!refused(&text(22), None));
  assert!(refused(&text(23), None));
  assert!(!refused(&text(23), Some(25)));
  assert!(refused(&text(24), Some(25)));
  assert!(super::schema(&text(22)).is_ok() && super::schema(&text(23)).is_err());
}

/// Each error of a schema's text says where it is, whether the text does not parse or states nothing
/// that can be served.
#[test]
fn a_schema_that_is_wrong_says_where() {
  let wrong = |text: &str| super::schema(text).unwrap_err().to_string();
  let missing = wrong("type Query {\n  one: One!\n  two: Two!\n}");
  let at: Vec<_> = missing
    .lines()
    .filter_map(|line| line.split_once(": "))
    .collect();
  for (line, name) in [("2:", "One"), ("3:", "Two")] {
    let is_it = |(at, said): &(&str, &str)| at.starts_with(line) && said.contains(name);
    assert!(at.iter().any(is_it), "{missing}");
  }
  let torn = wrong("type Query {\n  one: }\n");
  assert!(torn.starts_with("2:8: "), "{torn}");
  // A carriage return ends a line too, by itself or in front of a line feed.
  for ends in ["\r", "\r\n"] {
    let torn = wrong(&format!("type Query {{{ends}  one: }}{ends}"));
    assert!(torn.starts_with("2:8: "), "{torn}");
  }
}
