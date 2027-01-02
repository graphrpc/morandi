//! What a document gives: the value of each argument against the type that the argument has where
//! its field stands; where a variable may stand, held against GraphQL's own validator over the same
//! documents; whether each variable is used; and the directives on operations, fragments and
//! selections.
#![cfg(all(any(feature = "std", feature = "alloc"), feature = "analysis"))]

use morandi::{
  analysis::graphqlx::{
    Analysis, Cx, Def, Diagnostic, DiagnosticKind, Layout, Limits, MemberId, Model, Namespace,
    Options, Package, Packages, Resolution, Selection, SelectionArgument, SelectionId, Site,
    SourceFile, SourceId, Tier, TyKind, ValueId, ValueKind, Visitor, analyze, test_support,
    validation, visit,
  },
  diagnostic::{Diagnose, DiagnoseExt, Location},
};

const ALLOWED: &str = validation::ALL_VARIABLE_USAGES_ARE_ALLOWED.as_str();
const UNUSED: &str = validation::ALL_VARIABLES_USED.as_str();
const VALUE: &str = validation::VALUES_OF_CORRECT_TYPE.as_str();
const NO_FIELD: &str = validation::INPUT_OBJECT_FIELD_NAMES.as_str();
const LEFT_OUT: &str = validation::INPUT_OBJECT_REQUIRED_FIELDS.as_str();
const ARGUMENT: &str = validation::ARGUMENT_NAMES.as_str();
const TARGET: &str = validation::FRAGMENT_SPREAD_TARGET_DEFINED.as_str();
const VARIABLE_TYPE: &str = validation::VARIABLES_ARE_INPUT_TYPES.as_str();
const DIRECTIVE: &str = validation::DIRECTIVES_ARE_DEFINED.as_str();
const REQUIRED: &str = validation::REQUIRED_ARGUMENTS.as_str();
const TWICE: &str = validation::INPUT_OBJECT_FIELD_UNIQUENESS.as_str();
const LOCATION: &str = validation::DIRECTIVES_ARE_IN_VALID_LOCATIONS.as_str();
const REPEATED: &str = validation::DIRECTIVES_ARE_UNIQUE_PER_LOCATION.as_str();
const OVERFLOW: &str = DiagnosticKind::WidthOverflow.code().as_str();
const COLLECTION: &str = DiagnosticKind::CollectionLiteral.code().as_str();
const AMBIGUOUS: &str = DiagnosticKind::AmbiguousUnionValue.code().as_str();
const GENERIC: &str = DiagnosticKind::GenericExecutable.code().as_str();
const LIMIT: &str = DiagnosticKind::ResourceLimit.code().as_str();

/// The schema the documents of these tests are of.
const SHOP: &str = "\
const PAGE: i32 = 20\n\
directive @on_operation(n: i32) on QUERY | FRAGMENT_DEFINITION\n\
directive @on_field(n: i32! = 1, list: [i32!]) on FIELD\n\
directive @often repeatable on FIELD | FRAGMENT_SPREAD | INLINE_FRAGMENT\n\
type Query {\n\
  products(first: i32! = PAGE, filter: Filter): [Product!]!\n\
  find(by: Find!): Product\n\
  mark(stars: u8!, big: i64, tags: HashSet<string>, prices: HashMap<string, i32>): i32\n\
  colour(is: Colour, all: [[Colour!]!]): i32\n\
  one(of: One): i32\n\
  slot: Slot<i32!>\n\
}\n\
type Product { id: id!  name: string! }\n\
type Slot<T> { at(key: T): T }\n\
enum Colour { RED GREEN }\n\
input ByName { name: string!  exact: bool! = false }\n\
input Filter { min: i32  max: i32! = 9  inner: Filter  ids: [id!] }\n\
input One @oneOf { a: i32  b: string }\n\
union Find = ByName | id\n";

/// The analysis of `document` beside [`SHOP`], within `limits`.
fn within(document: &str, limits: &Limits) -> Analysis {
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std).with_files([
    SourceFile::new("shop.graphqlx", SHOP),
    SourceFile::new("z.graphqlx", document),
  ]);
  analyze(&root, &[], limits, &Options::new())
}

fn shop(document: &str) -> Analysis {
  within(document, &Limits::new())
}

/// Each diagnostic's code, with what it points at in `document`, which each of them stands in.
fn reported<'t>(analysis: &Analysis, document: &'t str) -> Vec<(&'static str, &'t str)> {
  analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| {
      let at = report.primary();
      let source = analysis.sources().source(SourceId::new(at.source()));
      assert_eq!(source.len(), document.len(), "{report:#?}");
      (report.code().as_str(), slice(document, at))
    })
    .collect()
}

/// `at`, in `text`.
fn slice(text: &str, at: Location) -> &str {
  let span = at.span().expect("a place in the file");
  &text[span.start()..span.end()]
}

fn named<'a>(model: &'a Model, namespace: Namespace, name: &str) -> Def<'a> {
  let def = model
    .lookup(namespace, name)
    .unwrap_or_else(|| panic!("no `{name}`"));
  model.def(def)
}

/// The value `id` as one text: what a default filled in stands in brackets.
fn shown(model: &Model, id: ValueId) -> String {
  let value = model.value(id);
  let all = |items: &[ValueId]| -> String {
    let items: Vec<String> = items.iter().map(|&item| shown(model, item)).collect();
    items.join(", ")
  };
  let text = match value.kind() {
    ValueKind::Null => String::from("null"),
    ValueKind::Bool(value) => format!("{value}"),
    ValueKind::Int(value) => format!("{}", value.to_i128().expect("a small one")),
    ValueKind::String(value) => format!("{value:?}"),
    ValueKind::Enum(value) => String::from(model.member(value.value()).name()),
    ValueKind::Variable(used) => {
      let name = model.name(used.name());
      match used.declared() {
        Some(member) => {
          assert_eq!(model.member(member).name(), name);
          format!("${name}")
        }
        None => format!("${name}?"),
      }
    }
    ValueKind::List(items) => format!("[{}]", all(items)),
    ValueKind::Set(items) => format!("set({})", all(items)),
    ValueKind::Map(entries) => {
      let entries: Vec<String> = entries
        .iter()
        .map(|&(key, value)| format!("{} => {}", shown(model, key), shown(model, value)))
        .collect();
      format!("map({})", entries.join(", "))
    }
    ValueKind::Object(entries) => {
      let entries: Vec<String> = entries
        .iter()
        .map(|entry| {
          let name = model.member(entry.field()).name();
          format!("{name}: {}", shown(model, entry.value()))
        })
        .collect();
      format!("{{{}}}", entries.join(", "))
    }
    ValueKind::Variant(variant) => match variant.value() {
      Some(held) => format!("one of {}", shown(model, held)),
      None => String::from("one"),
    },
    other => format!("{other:?}"),
  };
  if value.written() {
    text
  } else {
    format!("[default {text}]")
  }
}

/// What the first field of `def` is given, an argument at a time.
fn given(model: &Model, def: Def<'_>) -> Vec<String> {
  let field: Selection<'_> = def.selections().next().expect("a field");
  field
    .arguments()
    .map(|argument: SelectionArgument<'_>| {
      let value = argument.value().expect("a value");
      assert_eq!(Some(model.value(value).ty()), argument.ty());
      format!("{}: {}", argument.name(), shown(model, value))
    })
    .collect()
}

/// Each argument's value is coerced against the type that it has where the field stands, and says
/// of what it holds which part is written and which a default fills in.
#[test]
fn what_a_document_gives_is_in_the_model() {
  for (document, expected) in [
    (
      "query Q { products(filter: { min: 3 }, first: PAGE) { id } }",
      &["filter: {min: 3, max: [default 9]}", "first: 20"][..],
    ),
    (
      "query Q { find(by: { name: \"tea\" }) { id } }",
      &["by: one of {name: \"tea\", exact: [default false]}"],
    ),
    (
      "query Q { find(by: \"tea\") { id } }",
      &["by: one of \"tea\""],
    ),
    (
      "query Q { mark(stars: 5, tags: set!{ \"a\" }, prices: map!{ \"a\" => 1 }) }",
      &["stars: 5", "tags: set(\"a\")", "prices: map(\"a\" => 1)"],
    ),
    // A lone value stands for a list, as anywhere.
    (
      "query Q { colour(is: RED, all: GREEN) }",
      &["is: RED", "all: [[GREEN]]"],
    ),
    // Under the type arguments of the type that the field is selected from.
    (
      "fragment F on Slot<Colour> { at(key: GREEN) }",
      &["key: GREEN"],
    ),
    // Variables, wherever they stand.
    (
      "query Q($n: i32, $all: Filter, $id: id!) { \
       products(first: 1, filter: { min: $n, inner: $all, ids: [\"a\", $id] }) { id } }",
      &[
        "first: 1",
        "filter: {min: $n, max: [default 9], inner: $all, ids: [\"a\", $id]}",
      ],
    ),
    (
      "query Q($key: string!, $value: i32) { \
       mark(stars: 1, tags: set!{ $key }, prices: map!{ $key => $value }) }",
      &["stars: 1", "tags: set($key)", "prices: map($key => $value)"],
    ),
    ("query Q($by: Find!) { find(by: $by) { id } }", &["by: $by"]),
    // A fragment declares none: who spreads it does.
    (
      "fragment F on Query { products(first: $first) { id } }",
      &["first: $first?"],
    ),
  ] {
    let analysis = shop(document);
    assert!(
      analysis.is_ok(),
      "{document}: {:#?}",
      analysis.diagnostics()
    );
    let model = analysis.model();
    let def = if document.starts_with("query") {
      named(model, Namespace::Operation, "query ^::app::Q")
    } else {
      named(model, Namespace::Type, "^::app::F")
    };
    assert_eq!(given(model, def), expected, "{document}");
  }
}

/// What does not fit is refused where it stands: under the codes of GraphQL's validator of
/// documents, and what is refused of a value everywhere under its own.
#[test]
fn what_does_not_fit_is_refused() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    (
      "query Q { products(first: \"a\") { id } }",
      &[(VALUE, "\"a\"")],
    ),
    (
      "query Q { products(first: null) { id } }",
      &[(VALUE, "null")],
    ),
    ("query Q { mark(stars: 300) }", &[(OVERFLOW, "300")]),
    (
      "query Q { mark(stars: 1, tags: [\"a\"]) }",
      &[(COLLECTION, "[\"a\"]")],
    ),
    ("query Q { colour(is: BLUE) }", &[(VALUE, "BLUE")]),
    (
      "query Q { products(filter: { mn: 1 }) { id } }",
      &[(NO_FIELD, "mn")],
    ),
    (
      "query Q { products(filter: { max: null }) { id } }",
      &[(VALUE, "null")],
    ),
    ("query Q { find(by: {}) { id } }", &[(LEFT_OUT, "{}")]),
    // `null` for what is required leaves it out, and is told where it is named.
    ("query Q { mark(stars: null) }", &[(REQUIRED, "stars")]),
    (
      "const NONE: u8 = null query Q { mark(stars: NONE) }",
      &[(REQUIRED, "NONE")],
    ),
    (
      "input Need { max: i32! } extend type Query { need(of: Need): i32 } \
       query Q { need(of: { max: null }) }",
      &[(LEFT_OUT, "null")],
    ),
    // A field is given once, whatever takes the object.
    (
      "query Q { products(filter: { min: 1, min: 2 }) { id } }",
      &[(TWICE, "min")],
    ),
    (
      "scalar Json extend type Query { any(of: Json): i32 } query Q { any(of: { a: [{ b: 1, b: 2 }] }) }",
      &[(TWICE, "b")],
    ),
    // An `id` is an integer of any size.
    (
      "query Q { products(filter: { ids: [2147483648, 99999999999999999999999999999999999999999] }) { id } }",
      &[],
    ),
    (
      "query Q { one(of: { a: 1, b: \"b\" }) }",
      &[(VALUE, "{ a: 1, b: \"b\" }")],
    ),
    ("query Q { slot { at(key: \"a\") } }", &[(VALUE, "\"a\"")]),
    // What names no argument, and what stands below no field, is given to nothing.
    (
      "query Q { products(frist: { a: [1] }) { id } }",
      &[(ARGUMENT, "frist")],
    ),
    // One mistake for each, wherever it stands.
    (
      "query Q { products(first: \"a\", filter: { min: \"b\" }) { id } }",
      &[(VALUE, "\"a\""), (VALUE, "\"b\"")],
    ),
  ];
  for (document, expected) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
  }
}

/// A variable is one value, whatever that is: a set that has it twice holds an element twice, and a
/// map that has it as two keys a key. Of two variables, and of one beside what is written, nobody
/// knows it. It is said as it is of a value that is written twice, at the later.
#[test]
fn a_collection_holds_a_variable_once() {
  let many: Vec<String> = (0..70).map(|at| format!("$v{at}")).collect();
  let declared: Vec<String> = many.iter().map(|one| format!("{one}: string!")).collect();
  let (many, declared) = (many.join(", "), declared.join(", "));
  for (document, twice) in [
    (
      String::from("query Q($a: string!) { mark(stars: 1, tags: set!{ $a, $a }) }"),
      Some("$a"),
    ),
    (
      String::from(
        "query Q($a: string!, $b: string!) { \
         mark(stars: 1, prices: map!{ $a => 1, $b => 1, $a => 2 }) }",
      ),
      Some("$a"),
    ),
    // One of a fragment, which the operation declares.
    (
      String::from("fragment F on Query { mark(stars: 1, tags: set!{ \"a\", $a, $a }) }"),
      Some("$a"),
    ),
    (
      format!("query Q({declared}) {{ mark(stars: 1, tags: set!{{ {many}, $v7 }}) }}"),
      Some("$v7"),
    ),
    (
      format!("query Q({declared}) {{ mark(stars: 1, tags: set!{{ {many} }}) }}"),
      None,
    ),
    (
      String::from(
        "query Q($a: string!, $b: string!, $n: i32!) { mark(stars: 1, \
         tags: set!{ $a, $b, \"$a\", \"a\" }, prices: map!{ $a => $n, $b => $n, \"a\" => $n }) }",
      ),
      None,
    ),
  ] {
    let analysis = shop(&document);
    let found: Vec<(&str, usize, usize)> = analysis
      .diagnostics()
      .iter()
      .map(|report: &Diagnostic| {
        let start = |at: Location| at.span().expect("a place in the file").start();
        let first = report.labels_iter().next().expect("a label at the first");
        (
          report.code().as_str(),
          start(report.primary()),
          start(first.location()),
        )
      })
      .collect();
    let expected: Vec<(&str, usize, usize)> = twice
      .into_iter()
      .map(|name: &str| {
        // Behind the variables that the operation declares.
        let body = document.find("mark").expect("the field");
        let places = document[body..].match_indices(name);
        let places: Vec<usize> = places
          .map(|(at, _)| body + at)
          .filter(|&at| !document[at + name.len()..].starts_with(|c: char| c.is_ascii_digit()))
          .collect();
        (
          COLLECTION,
          *places.last().expect("the later"),
          *places.first().expect("the first"),
        )
      })
      .collect();
    assert_eq!(found, expected, "{document}");
  }
  // In a union it says as little of the member as what is written, and is as little of one.
  for members in ["HashSet<string> | i32", "HashSet<string> | HashSet<i32>"] {
    let said = |twice: &str| {
      let document = format!(
        "union Tags = {members} extend type Query {{ tagged(by: Tags): i32 }} \
         query Q($a: string!) {{ mark(stars: 1, tags: set!{{ $a }}) tagged(by: set!{{ {twice} }}) }}"
      );
      let analysis = shop(&document);
      reported(&analysis, &document)
        .into_iter()
        .map(|(code, _)| code)
        .collect::<Vec<_>>()
    };
    assert_eq!(said("$a, \"b\""), [""; 0], "{members}");
    assert_eq!(said("$a, $a"), said("\"a\", \"a\""), "{members}");
    assert_eq!(said("$a, $a").len(), 1, "{members}");
  }
}

/// A union takes a variable of its own type; what an object holds says its member, a variable in it
/// among the rest; and one of a member's type is of that type alone.
#[test]
fn a_variable_and_a_union() {
  let union = "union Many = [i32!] | [string!] input Holder { many: Many } \
               extend type Query { many(is: Many, in: Holder): i32 } ";
  for (document, expected) in [
    ("query Q($by: Find!) { find(by: $by) { id } }", &[][..]),
    (
      "query Q($by: Find) { find(by: $by) { id } }",
      &[(ALLOWED, "$by")],
    ),
    (
      "query Q($name: string!) { find(by: { name: $name }) { id } }",
      &[],
    ),
    (
      "query Q($name: string) { find(by: { name: $name }) { id } }",
      &[(ALLOWED, "$name")],
    ),
    (
      "query Q($key: id!) { find(by: $key) { id } }",
      &[(ALLOWED, "$key")],
    ),
    // Its elements say which list it is.
    ("query Q($n: i32!) { many(is: [1, $n]) }", &[]),
    ("query Q($n: i32!) { many(is: [$n]) }", &[]),
    ("query Q($n: bool!) { many(is: [$n]) }", &[(VALUE, "[$n]")]),
    // Of a fragment's variable nothing is known, so it fits both.
    (
      "fragment F on Query { many(is: [$n]) }",
      &[(AMBIGUOUS, "[$n]")],
    ),
  ] {
    let document = format!("{union}{document}");
    let analysis = shop(&document);
    assert_eq!(reported(&analysis, &document), expected, "{document}");
  }
}

/// Where a variable may stand, over GraphQLx's own types: nothing is widened, a key and an element
/// are never `null`, and a map and a set are what they are declared.
#[test]
fn where_a_variable_fits_over_graphqlx_types() {
  for (declared, used, fits) in [
    ("i32", "big: $v", false),
    ("i64", "big: $v", true),
    ("u8!", "stars: $v", true),
    ("u8", "stars: $v", false),
    ("u8 = 5", "stars: $v", true),
    ("HashSet<string>", "tags: $v", true),
    ("HashSet<string!>!", "tags: $v", true),
    ("HashSet<id>", "tags: $v", false),
    ("string", "tags: set!{ $v }", false),
    ("string = \"a\"", "tags: set!{ $v }", true),
    ("string!", "tags: set!{ $v }", true),
    ("string", "prices: map!{ $v => 1 }", false),
    ("string!", "prices: map!{ $v => 1 }", true),
    ("i32", "prices: map!{ \"a\" => $v }", true),
    ("HashMap<string, i32!>", "prices: $v", false),
    ("HashMap<string, i32>", "prices: $v", true),
  ] {
    let more = if used.starts_with("stars") {
      ""
    } else {
      "stars: 1, "
    };
    let document = format!("query Q($v: {declared}) {{ mark({more}{used}) }}");
    let analysis = shop(&document);
    let expected: &[(&str, &str)] = if fits { &[] } else { &[(ALLOWED, "$v")] };
    assert_eq!(reported(&analysis, &document), expected, "{document}");
  }
}

/// Two spellings of a type that GraphQL has once are one type, where an operation uses a variable and
/// where a fragment does: a `!` of a type argument that says nothing keeps no variable out, and one
/// that says something does.
#[test]
fn a_variable_fits_in_either_spelling_of_its_type() {
  let inputs = "input Must<T> { value: T! } input May<T> { value: T } \
                input Both<A, B> { a: A! b: B } input Many<T> { all: [Must<T>] }";
  for (declared, wanted, fits) in [
    ("Must<i32!>", "Must<i32>", true),
    ("Must<i32>", "Must<i32!>", true),
    ("Must<i32!>!", "Must<i32>", true),
    ("Must<i32!>", "Must<i32>!", false),
    ("[Must<i32!>!]", "[Must<i32>]", true),
    ("[Must<i32!>]", "[Must<i32>!]", false),
    ("May<i32!>", "May<i32>", false),
    ("May<i32>", "May<i32!>", false),
    ("Both<i32!, i32>", "Both<i32, i32>", true),
    ("Both<i32, i32!>", "Both<i32, i32>", false),
    ("Many<i32!>", "Many<i32>", true),
    // At any depth, by what each type on the way says.
    ("May<Must<i32!>>", "May<Must<i32>>", true),
    ("May<Must<i32>!>", "May<Must<i32>>", false),
    ("Must<May<i32!>>", "Must<May<i32>>", false),
    ("Must<[i32]!>", "Must<[i32]>", true),
    ("Must<[i32!]>", "Must<[i32]>", false),
    ("Must<[Must<i32!>]!>", "Must<[Must<i32>]>", true),
    ("Must<[May<i32!>]!>", "Must<[May<i32>]>", false),
    (
      "HashMap<string, Must<i32!>>",
      "HashMap<string, Must<i32>>",
      true,
    ),
    (
      "HashMap<string, Must<i32>!>",
      "HashMap<string, Must<i32>>",
      false,
    ),
    ("Must<i64>", "Must<i32>", false),
    ("May<Must<i64!>>", "May<Must<i32>>", false),
    ("Must<May<i32>>", "Must<Must<i32>>", false),
  ] {
    for document in [
      format!("query Q($v: {declared}) {{ use(a: $v) }}"),
      format!("fragment F on Query {{ use(a: $v) }} query Q($v: {declared}) {{ ...F }}"),
    ] {
      let document = format!("{inputs} extend type Query {{ use(a: {wanted}): i32 }} {document}");
      let analysis = shop(&document);
      let expected: &[(&str, &str)] = if fits { &[] } else { &[(ALLOWED, "$v")] };
      assert_eq!(reported(&analysis, &document), expected, "{document}");
    }
  }
}

/// Where a variable may stand is what GraphQL's validator says of it: for each of these types, with
/// and without a default, in each of these places.
#[cfg(feature = "validator")]
#[test]
fn a_variable_stands_where_graphql_lets_it() {
  use morandi::{
    parser::graphql::syntactic::{self, executable_document, type_system_document},
    validator::{Budget, Collect, Rule, Schema, Scratch, validate_executable},
  };

  const PLAIN: &str = "\
type Query {\n\
  nullable(a: Int): Int  needed(a: Int!): Int  leaning(a: Int! = 1): Int\n\
  list(a: [Int]): Int  whole(a: [Int!]!): Int  nested(a: [[Int!]]): Int\n\
  text(a: String): Int  key(a: ID!): Int  colour(a: Colour!): Int\n\
  object(a: In): Int  objects(a: [In!]): Int  one(a: One): Int\n\
}\n\
enum Colour { RED }\n\
input In { n: Int  leaning: Int! = 1  must: Int!  list: [Int!]  inner: In }\n\
input One @oneOf { a: Int  b: String }\n";
  let types: &[(&str, &str)] = &[
    ("Int", "1"),
    ("Int!", "1"),
    ("[Int]", "[1]"),
    ("[Int!]", "[1]"),
    ("[Int!]!", "[1]"),
    ("[[Int!]]", "[[1]]"),
    ("String", "\"a\""),
    ("String!", "\"a\""),
    ("ID", "\"a\""),
    ("Colour", "RED"),
    ("In", "{ must: 1 }"),
    ("In!", "{ must: 1 }"),
    ("One", "{ a: 1 }"),
  ];
  let uses: &[&str] = &[
    "nullable(a: $v)",
    "needed(a: $v)",
    "leaning(a: $v)",
    "list(a: $v)",
    "list(a: [1, $v])",
    "whole(a: $v)",
    "whole(a: [$v])",
    "nested(a: $v)",
    "nested(a: [$v])",
    "nested(a: [[$v]])",
    "text(a: $v)",
    "key(a: $v)",
    "colour(a: $v)",
    "object(a: $v)",
    "object(a: { must: $v })",
    "object(a: { must: 1, n: $v })",
    "object(a: { must: 1, leaning: $v })",
    "object(a: { must: 1, list: $v })",
    "object(a: { must: 1, list: [$v] })",
    "object(a: { must: 1, inner: $v })",
    "object(a: { must: 1, inner: { must: $v } })",
    "objects(a: $v)",
    "objects(a: [$v])",
    "objects(a: [{ must: $v }])",
    "one(a: $v)",
    "one(a: { a: $v })",
    "one(a: { b: $v })",
  ];
  let mut documents: Vec<String> = Vec::new();
  for (ty, value) in types {
    let mut defaults = vec![String::new(), format!(" = {value}")];
    if !ty.ends_with('!') {
      defaults.push(String::from(" = null"));
    }
    for default in defaults {
      for used in uses {
        documents.push(format!("query Q($v: {ty}{default}) {{ {used} }}"));
      }
    }
  }
  // Each in a module of its own.
  let mut text = String::from(PLAIN);
  for (at, document) in documents.iter().enumerate() {
    text.push_str(&format!("mod d{at} {{ use ..::* {document} }}\n"));
  }
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("a.graphqlx", text.as_str())]);
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
  let model = analysis.model();
  let plain = syntactic::parse(type_system_document, PLAIN).expect("it parses");
  let schema = Schema::build(&plain).expect("a schema");
  let mut taken = 0;
  for (at, document) in documents.iter().enumerate() {
    let parsed = syntactic::parse(executable_document, document.as_str()).expect("it parses");
    let mut found = Vec::new();
    let _ = validate_executable(
      &schema,
      &parsed,
      &mut Scratch::new(),
      &Budget::default(),
      &mut Collect::new(&mut found),
    );
    let theirs: Vec<Rule> = found.iter().map(|one| one.rule()).collect();
    let query = named(
      model,
      Namespace::Operation,
      &format!("query ^::app::d{at}::Q"),
    );
    let extent = query.contributions().next().expect("its own").extent();
    let span = extent.span().expect("a place");
    let ours: Vec<&str> = analysis
      .diagnostics()
      .iter()
      .filter(|report: &&Diagnostic| {
        let at = report.primary().span().expect("a place").start();
        (span.start()..span.end()).contains(&at)
      })
      .map(|report: &Diagnostic| report.code().as_str())
      .collect();
    match theirs[..] {
      [] => {
        assert!(ours.is_empty(), "{document}: {ours:?}");
        taken += 1;
      }
      [Rule::AllVariableUsagesAreAllowed] => assert_eq!(ours, [ALLOWED], "{document}"),
      _ => panic!("{document}: {theirs:?}, {ours:?}"),
    }
  }
  assert!(taken > 60 && taken < documents.len() / 2, "{taken}");
}

/// What is said of a variable that does not fit.
#[test]
fn what_is_said_of_a_variable() {
  let slot = "query Q($id: id) { find(by: { name: \"a\" }) { id } mark(stars: $id) }";
  for (document, message, label, declared, help) in [
    (
      "query Q($n: u8) { mark(stars: $n) }",
      "`$n` may be null, and `u8!` takes no null",
      "`u8!` is wanted here",
      "declared as `u8`",
      "declare it with a `!`, or with a default that is not `null`",
    ),
    (
      slot,
      "`$id` is of the type `id`, and `u8!` is wanted",
      "`u8!` is wanted here",
      "declared as `id`",
      "give what is of that type, or declare the variable of it",
    ),
    (
      "query Q($a: i32) { one(of: { a: $a }) }",
      "`$a` may be null, and the one field of a OneOf input object takes no null",
      "`i32!` is wanted here",
      "declared as `i32`",
      "declare it with a `!`, or with a default that is not `null`",
    ),
  ] {
    let analysis = shop(document);
    let mut reports = analysis.diagnostics().iter();
    let (Some(report), None) = (reports.next(), reports.next()) else {
      panic!("{document}: {:#?}", analysis.diagnostics());
    };
    assert_eq!(report.to_string(), message);
    assert_eq!(report.primary_label(), Some(label), "{document}");
    let other = report.labels_iter().next().expect("a label");
    assert_eq!(other.text(), declared, "{document}");
    assert!(slice(document, other.location()).starts_with('$'));
    assert_eq!(report.help(), Some(help), "{document}");
  }
}

/// What is said of a value that more than one member of a union takes, or none: in a document no
/// type stands before a value, so what the help says to write is what can be written there.
#[test]
fn what_is_said_of_a_unions_value() {
  let schema = "input Tea { name: string! } input Mug { name: string! } enum Size { SMALL } \
                enum Fit { SMALL } \
                union Any = Tea | Mug | Size | Fit | i32 | i64 | string | [i32!] | [i64!] \
                extend type Query { any(is: Any): i32 } ";
  let variable =
    "write a variable that is declared as `Any!`: no type can stand before a value here";
  for (document, help) in [
    ("query Q { any(is: { name: \"a\" }) }", variable),
    ("query Q { any(is: [1, 2]) }", variable),
    (
      "query Q { any(is: 5) }",
      "write the number's type after it, `5i32`, or a variable that is declared as `Any!`",
    ),
    (
      "query Q { any(is: SMALL) }",
      "write the enum before its value, such as `Size::SMALL`",
    ),
    (
      "query Q { any(is: Mug) }",
      "a member's name stands alone, for its own default, only in the default of an output field or \
       of a definition: write a value of `Mug` here",
    ),
  ] {
    let document = format!("{schema}{document}");
    let analysis = shop(&document);
    let mut reports = analysis.diagnostics().iter();
    let (Some(report), None) = (reports.next(), reports.next()) else {
      panic!("{document}: {:#?}", analysis.diagnostics());
    };
    assert_eq!(report.help(), Some(help), "{document}");
  }
}

/// A variable is used by its operation or by a fragment that the operation reaches, in a value or
/// in a directive. Where a spread names no fragment nothing is known, and nothing said.
#[test]
fn each_variable_is_used() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    ("query Q($n: i32!) { products(first: $n) { id } }", &[]),
    ("query Q($n: i32!) { products { id } }", &[(UNUSED, "$n")]),
    ("query Q($n: i32) @on_operation(n: $n) { __typename }", &[]),
    (
      "query Q($n: bool!) { products @include(if: $n) { id } }",
      &[],
    ),
    (
      "query Q($n: bool!) { ... @skip(if: $n) { __typename } }",
      &[],
    ),
    (
      "query Q($n: i32!, $b: bool!) { ...A } \
       fragment A on Query { ...B @include(if: $b) } fragment B on Query { products(first: $n) { id } }",
      &[],
    ),
    (
      "query Q($n: i32!) { ...A } query R($n: i32!) { __typename } \
       fragment A on Query { products(first: $n) { id } }",
      &[(UNUSED, "$n")],
    ),
    ("query Q($n: i32!) { ...Nope }", &[(TARGET, "Nope")]),
    // What uses it may be wrong itself: it is used.
    (
      "query Q($n: i32!) { products(frist: $n) { id } }",
      &[(ARGUMENT, "frist")],
    ),
    // One that is refused is not judged where it is used.
    (
      "query Q($n: Product) { products(first: $n) { id } }",
      &[(VARIABLE_TYPE, "Product")],
    ),
    (
      "query Q($n: Nope) { products(first: $n) { id } }",
      &[(VARIABLE_TYPE, "Nope")],
    ),
  ];
  for (document, expected) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
  }
  let document = "query Q($n: i32!) { products { id } }";
  let analysis = shop(document);
  let report = analysis.diagnostics().iter().next().expect("a report");
  assert_eq!(report.to_string(), "`$n` is declared, and nothing uses it");
  assert_eq!(
    report.help(),
    Some("give it to an argument, or take it out: a call would ask for it")
  );
}

/// Where a part of an operation, or of a fragment that it reaches, was refused before it was read,
/// nobody knows which variables it uses: only what is wrong there is said.
#[test]
fn what_was_not_read_may_use_a_variable() {
  let any = Limits::new();
  for (document, limits, expected) in [
    (
      "query Q($n: i32) @nope(n: $n) { __typename }",
      any,
      (DIRECTIVE, "nope"),
    ),
    (
      "query Q($n: i32) @on_operation(m: $n) { __typename }",
      any,
      (ARGUMENT, "m"),
    ),
    (
      "query Q($n: i32) { products @on_field(m: $n) { id } }",
      any,
      (ARGUMENT, "m"),
    ),
    (
      "query Q($n: i32) { ...F } fragment F on Query @nope(n: $n) { __typename }",
      any,
      (DIRECTIVE, "nope"),
    ),
    (
      "query Q($n: i32!) { ...F } fragment F<T> on Query { products(first: $n) { id } }",
      any,
      (GENERIC, "<T>"),
    ),
    (
      "query Q($n: i32!) { products(first: $n) { id } }",
      any.with_max_selections(1),
      (LIMIT, "Q"),
    ),
    // A directive that is given nothing uses nothing.
    (
      "query Q($n: i32) @on_operation { __typename }",
      any,
      (UNUSED, "$n"),
    ),
  ] {
    let analysis = within(document, &limits);
    assert_eq!(reported(&analysis, document), [expected], "{document}");
  }
}

/// What was refused before it was read, and holds no variable, uses none: an unused one is told
/// beside it.
#[test]
fn what_was_not_read_and_holds_no_variable_uses_none() {
  for (document, expected) in [
    (
      "query Q($n: i32) @nope(x: 1) { __typename }",
      (DIRECTIVE, "nope"),
    ),
    (
      "query Q($n: i32) { products @nope(x: [{ a: 1 }]) { id } }",
      (DIRECTIVE, "nope"),
    ),
    (
      "query Q($n: i32) { products @on_field(m: 1) { id } }",
      (ARGUMENT, "m"),
    ),
    (
      "query Q($n: i32) { ...F } fragment F on Query @on_operation(m: 1) { __typename }",
      (ARGUMENT, "m"),
    ),
  ] {
    let analysis = shop(document);
    assert_eq!(
      reported(&analysis, document),
      [(UNUSED, "$n"), expected],
      "{document}"
    );
  }
  let document = "query Q($n: i32) { products @nope(x: [{ a: $n }]) { id } }";
  assert_eq!(
    reported(&shop(document), document),
    [(DIRECTIVE, "nope")],
    "{document}"
  );
}

/// A list for `bytes` is made of what is written, so a variable in it is refused for what it is, and
/// one for the whole is taken.
#[test]
fn a_variable_in_a_list_for_bytes() {
  let document = "extend type Query { raw(x: bytes!): i32 } query Q($x: u8!) { raw(x: [1, $x]) }";
  let analysis = shop(document);
  assert_eq!(reported(&analysis, document), [(VALUE, "$x")]);
  let report = analysis.diagnostics().iter().next().expect("a report");
  assert_eq!(
    report.to_string(),
    "a list given for `bytes` is written out, each element a byte, and `$x` is a variable"
  );
  assert_eq!(
    report.help(),
    Some("declare a variable of the type `bytes` for the whole value")
  );
  let document = "extend type Query { raw(x: bytes!): i32 } query Q($x: bytes!) { raw(x: $x) }";
  assert_eq!(reported(&shop(document), document), []);
}

/// The directives on operations, fragments and selections are held as those on a type are, and
/// their arguments may hold variables.
#[test]
fn directives_in_a_document() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    ("query Q @on_operation(n: 1) { __typename }", &[]),
    ("fragment F on Query @on_operation { __typename }", &[]),
    (
      "mutation M @on_operation { __typename } type Mutation { a: i32 }",
      &[(LOCATION, "on_operation")],
    ),
    ("query Q { products @on_field(n: 2, list: 3) { id } }", &[]),
    (
      "query Q { products @on_operation { id } }",
      &[(LOCATION, "on_operation")],
    ),
    (
      "query Q { ...F @on_field } fragment F on Query { __typename }",
      &[(LOCATION, "on_field")],
    ),
    (
      "query Q { ... @on_field { __typename } }",
      &[(LOCATION, "on_field")],
    ),
    (
      "query Q { products @often @often { id @often @on_field @often } }",
      &[],
    ),
    (
      "query Q { products @on_field @on_field { id } }",
      &[(REPEATED, "on_field")],
    ),
    (
      "query Q { ... @skip(if: true) @skip(if: false) { __typename } }",
      &[(REPEATED, "skip")],
    ),
    ("query Q { products @nope { id } }", &[(DIRECTIVE, "nope")]),
    (
      "query Q { products @on_field(m: 1) { id } }",
      &[(ARGUMENT, "m")],
    ),
    (
      "query Q { products @on_field(n: \"a\") { id } }",
      &[(VALUE, "\"a\"")],
    ),
    (
      "query Q { products @include { id } }",
      &[(REQUIRED, "include")],
    ),
    ("query Q($n: i32) { products @on_field(n: $n) { id } }", &[]),
    (
      "query Q($n: i32) { products @on_field(list: [$n]) { id } }",
      &[(ALLOWED, "$n")],
    ),
    (
      "query Q($n: i32!) { products @include(if: $n) { id } }",
      &[(ALLOWED, "$n")],
    ),
  ];
  for (document, expected) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
  }
}

/// That a directive lacks an argument has nothing to do with where it stands, with its standing there
/// twice, or with an argument that it is given twice: each is said.
#[test]
fn each_mistake_of_a_directive_is_told() {
  let argument_twice = validation::ARGUMENT_UNIQUENESS.as_str();
  let text = "directive @d(a: i32!, b: i32) on FIELD type Query { f: i32 } \
              query Q @skip { f @d(a: 1) @d(b: 1, b: 2) } fragment F on Query { f @nope @nope }";
  let root: Package<&str> =
    Package::new("app", Layout::Flat, Tier::Std).with_files([SourceFile::new("a.graphqlx", text)]);
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
  let mut found = reported(&analysis, text);
  found.sort_unstable();
  let mut expected = vec![
    (REQUIRED, "skip"),
    (LOCATION, "skip"),
    (REQUIRED, "d"),
    (REPEATED, "d"),
    (argument_twice, "b"),
    (DIRECTIVE, "nope"),
    (DIRECTIVE, "nope"),
  ];
  expected.sort_unstable();
  assert_eq!(found, expected);
}

/// The name of a directive is no name of a type, also where a primitive has it: no definition is
/// made for it.
#[test]
fn a_directives_name_makes_no_type() {
  let definitions = |name: &str| {
    let text = format!(
      "directive @{name} on FIELD | QUERY type Query {{ f: bool }} query Q @{name} {{ f @{name} }}"
    );
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("a.graphqlx", text.as_str())]);
    let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
    assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
    analysis.model().defs().into_iter().count()
  };
  for name in ["u8", "i128", "f64"] {
    assert_eq!(definitions(name), definitions("plain"), "{name}");
  }
}

/// What was found of an operation is said, also where the steps run out in a later one, or when a
/// plan is made behind them all.
#[test]
fn an_unused_variable_is_told_where_a_later_operation_runs_out() {
  let text = "type Query { f: bool } query A($x: bool) { __typename } \
              query B($y: bool!) { __typename @skip(if: $y) }";
  let root: Package<&str> =
    Package::new("app", Layout::Flat, Tier::Std).with_files([SourceFile::new("a.graphqlx", text)]);
  let found = |max: u32| {
    let limits = Limits::new().with_max_selection_steps(max);
    reported(&analyze(&root, &[], &limits, &Options::new()), text)
  };
  assert_eq!(found(2), [(UNUSED, "$x"), (LIMIT, "B")]);
  assert_eq!(found(5), [(LIMIT, "A"), (UNUSED, "$x")]);
  assert_eq!(found(64), [(UNUSED, "$x")]);
}

/// A mistake in an operation keeps nobody from being told another: what a rule says of a variable
/// and of a directive rests on neither.
#[test]
fn mistakes_that_rest_on_nothing_of_each_other_are_all_told() {
  let document = "query Q($unused: bool) { mark(stars: \"wrong\") \
                  products @skip(if: true) @skip(if: false) { id } }";
  let analysis = shop(document);
  assert_eq!(
    reported(&analysis, document),
    [
      (UNUSED, "$unused"),
      (VALUE, "\"wrong\""),
      (REPEATED, "skip")
    ]
  );
}

/// A help proposes what may be written there: no field and no argument that is given already, and
/// no member of a union whose range the number is past.
#[test]
fn a_help_in_a_document_can_be_followed() {
  for (document, expected) in [
    (
      "query Q { products(filter: { min: 1, mim: 2 }) { id } }",
      None,
    ),
    (
      "query Q { products(filter: { max: 1, mim: 2 }) { id } }",
      Some("did you mean `min`?"),
    ),
    (
      "query Q { products @skip(if: true, iff: false) { id } }",
      None,
    ),
    (
      "union Num = i8 | i16 extend type Query { num(x: Num): i32 } query Q { num(x: 300) }",
      Some("write the number's type after it, `300i16`, or a variable that is declared as `Num!`"),
    ),
    (
      "union Num = f32 | f64 extend type Query { num(x: Num): i32 } query Q { num(x: 1e300) }",
      Some(
        "write the number's type after it, `1e300f64`, or a variable that is declared as `Num!`",
      ),
    ),
  ] {
    let analysis = shop(document);
    let report = analysis.diagnostics().iter().next().expect("a report");
    assert_eq!(report.help(), expected, "{document}: {report:#?}");
  }
}

/// The type of an argument that a selection gives is the one it has where the field stands.
#[test]
fn an_arguments_type_is_read_where_its_field_stands() {
  let document = "type Box<T> { f(x: T): Int } type Two { a: Box<Int> b: Box<Boolean!> } \
                  fragment F on Two { a { f(x: 1) } b { f(x: true) } }";
  let analysis = shop(document);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let of = |selection: Selection<'_>| -> Vec<String> {
    selection
      .selections()
      .flat_map(|field: Selection<'_>| field.arguments().collect::<Vec<_>>())
      .map(|argument: SelectionArgument<'_>| {
        let ty = model.ty(argument.ty().expect("a type"));
        let TyKind::Named(of) = ty.kind() else {
          panic!("{:?}", ty.kind());
        };
        let end = if ty.non_null() { "!" } else { "" };
        format!("{}{end}", model.def(of.def()).name())
      })
      .collect()
  };
  let found: Vec<String> = named(model, Namespace::Type, "^::app::F")
    .selections()
    .flat_map(of)
    .collect();
  assert_eq!(found, ["i32", "bool!"]);
}

/// A value is held against the type that the argument has where the field stands.
#[test]
fn a_value_is_judged_by_the_type_where_its_field_stands() {
  for (a, b, expected) in [
    ("1", "\"s\"", vec![]),
    ("\"t\"", "1", vec![(VALUE, "\"t\""), (VALUE, "1")]),
    ("null", "null", vec![(REQUIRED, "x")]),
  ] {
    let document = format!(
      "type Lookup<T> {{ get(x: T): i32 }} type Two {{ a: Lookup<i32!> b: Lookup<string> }} \
       fragment F on Two {{ a {{ get(x: {a}) }} b {{ get(x: {b}) }} }}"
    );
    let analysis = shop(&document);
    assert_eq!(reported(&analysis, &document), expected, "{document}");
  }
}

/// A literal that a custom scalar keeps as it is written says which variables are in it: each with
/// its declaration and its place, and a walk comes to each.
#[test]
fn a_kept_literal_has_its_variables() {
  #[derive(Default)]
  struct Variables(Vec<(Location, bool, Option<Site>)>);
  impl Visitor for Variables {
    fn value(&mut self, cx: &mut Cx<'_>, value: ValueId) {
      let value = cx.model().value(value);
      if let ValueKind::Variable(used) = value.kind() {
        self
          .0
          .push((value.location(), used.declared().is_some(), cx.site()));
      }
    }
  }
  let document = "scalar Json extend type Query { any(a: Json, b: [Json], c: i32): i32 } \
                  directive @say(what: Json) on FIELD \
                  query Q($x: i32, $y: string) { \
                    any(a: { one: $x, all: [1, $y, { deep: $x }] }, b: [[$x], [$y], 7], c: $x) \
                      @say(what: [$y]) } \
                  fragment F on Query { any(a: [$theirs]) }";
  let analysis = shop(document);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let mut found = Variables::default();
  assert!(visit(&analysis, Packages::Supplied, &mut found).is_empty());
  let found: Vec<(&str, bool, bool)> = found
    .0
    .iter()
    .map(|&(at, declared, site)| {
      let given = site.is_some_and(|site| site == Site::SelectionArgument);
      (slice(document, at), declared, given)
    })
    .collect();
  let (x, y) = (("$x", true, true), ("$y", true, true));
  let mut expected = vec![x, y, x, x, y, x, ("$y", true, false)];
  // The walk takes the definitions in the order of their ids.
  let theirs = ("$theirs", false, true);
  let at = if found.first() == Some(&theirs) {
    0
  } else {
    expected.len()
  };
  expected.insert(at, theirs);
  assert_eq!(found, expected);

  let field = named(model, Namespace::Operation, "query ^::app::Q")
    .selections()
    .next()
    .expect("a field");
  let first = field.arguments().next().expect("an argument");
  let value = model.value(first.value().expect("a value"));
  let ValueKind::Literal(literal) = value.kind() else {
    panic!("{:?}", value.kind());
  };
  let places: Vec<usize> = literal
    .variables()
    .iter()
    .map(|&id| model.value(id).location().span().expect("a place").start())
    .collect();
  let text = document.find("{ one").expect("the literal");
  let expected: Vec<usize> = document[text..]
    .match_indices('$')
    .take(3)
    .map(|(at, _)| text + at)
    .collect();
  assert_eq!(places, expected);
}

/// Whether the default of a variable can be `null` is found once, however often the variable is
/// given: that it names a constant costs the same turns with many uses as with few.
#[test]
fn a_variables_default_is_read_once() {
  let turns = |uses: usize, default: &str| {
    let all = vec!["$v"; uses].join(", ");
    let document = format!(
      "const ONE: Int = TWO const TWO: Int = 1 extend type Query {{ all(xs: [Int!]): Int }} \
       query Q($v: Int = {default}) {{ all(xs: [{all}]) }}"
    );
    let analysis = shop(&document);
    assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
    test_support::work(&analysis)
  };
  let more = |uses: usize| turns(uses, "ONE") - turns(uses, "1");
  assert_eq!(more(100), more(200));
}

/// A walk comes to a selection, to what it is given and to its directives, and says where it is.
#[test]
fn a_walk_comes_to_what_a_document_gives() {
  #[derive(Default)]
  struct Reached(Vec<String>);
  impl Visitor for Reached {
    fn selection(&mut self, cx: &mut Cx<'_>, selection: SelectionId) {
      assert_eq!(cx.selection(), Some(selection));
      self.0.push(format!("{}", selection.get()));
    }

    fn application(
      &mut self,
      cx: &mut Cx<'_>,
      application: morandi::analysis::graphqlx::ApplicationId,
    ) {
      let model = cx.model();
      if let Resolution::Resolved(directive) = model.application(application).directive()
        && cx
          .def()
          .is_some_and(|def| model.def(def).operation().is_some())
      {
        let at = cx
          .selection()
          .map_or(String::from("Q"), |at| at.get().to_string());
        self.0.push(format!("{at}@{}", model.def(directive).name()));
      }
    }

    fn value(&mut self, cx: &mut Cx<'_>, value: ValueId) {
      let model = cx.model();
      if cx
        .def()
        .is_some_and(|def| model.def(def).operation().is_some())
      {
        let site = match cx.site() {
          Some(Site::SelectionArgument) => "given",
          Some(Site::ApplicationArgument) => "applied",
          _ => "other",
        };
        self.0.push(format!("{site} {}", shown(model, value)));
      }
    }

    fn enter_member(&mut self, cx: &mut Cx<'_>, member: MemberId) {
      let model = cx.model();
      if model.member(member).kind().is_variable() {
        assert_eq!(cx.selection(), None);
      }
    }
  }
  let document = "query Q($n: i32!) @on_operation(n: 7) { \
                  products(first: $n) @on_field(n: 2) { id } ... @often { __typename } }";
  let analysis = shop(document);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let mut reached = Reached::default();
  let reports = visit(&analysis, Packages::Supplied, &mut reached);
  assert!(reports.is_empty());
  assert_eq!(
    reached.0,
    [
      "Q@on_operation",
      "applied 7",
      "0",
      "given $n",
      "0@on_field",
      "applied 2",
      "1",
      "2",
      "2@often",
      "3"
    ]
  );
}

/// What documents give counts against the limit of values, as what a schema writes does.
#[test]
fn a_documents_values_count_against_the_limit() {
  let document = "query Q($id: id!) { a: products(filter: { ids: [1, 2, 3, 4] }) { id } \
                  b: products(filter: { ids: [1, 2, 3, $id] }) { id } }";
  let whole = (0..200)
    .find(|&max| within(document, &Limits::new().with_max_values(max)).is_ok())
    .expect("they are few");
  let analysis = within(document, &Limits::new().with_max_values(whole - 1));
  assert_eq!(
    reported(&analysis, document),
    [(LIMIT, "{ ids: [1, 2, 3, $id] }")]
  );
}

/// A variable of the very type that is expected takes no step; of any other each list and each type
/// argument that is looked at takes one, however often the variable is given. Two types are looked
/// at once, however often they stand in a type: one that doubles at each level has no more than two
/// for each.
#[test]
fn a_variables_type_is_looked_at_for_steps() {
  let doubled = |of: &str| format!("{}{of}{}", "Twice<".repeat(20), ">".repeat(20));
  let (one, other) = (doubled("Must<i32!>"), doubled("Must<i32>"));
  for (own, wanted, each) in [
    ("i32!", "i32!", 0),
    ("i32!", "i32", 0),
    ("[[i32!]!]!", "[[i32!]!]!", 0),
    ("[[i32!]!]!", "[[i32]]", 2),
    ("HashMap<string, [i32]>!", "HashMap<string, [i32]>", 2),
    ("Must<i32!>", "Must<i32>", 1),
    ("[Must<[i32]!>!]", "[Must<[i32]>]", 3),
    ("Two<Must<i32!>, i32>", "Two<Must<i32>, i32>", 3),
    ("Two<[Must<i32!>], i32>", "Two<[Must<i32>], i32>", 4),
    (one.as_str(), other.as_str(), 41),
  ] {
    // The fewest steps for a document that gives the variable so often.
    let needed = |uses: usize| -> u32 {
      let fields: String = (0..uses).map(|at| format!("f{at}: f(a: $n) ")).collect();
      let text = format!(
        "input Must<T> {{ value: T! }} input Two<A, B> {{ a: A b: B }} \
         type Twice<T> = Two<T, T> \
         type Query {{ f(a: {wanted}): i32 }} query Q($n: {own}) {{ {fields} }}"
      );
      let runs_out = |max: u32| {
        let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
          .with_files([SourceFile::new("a.graphqlx", text.as_str())]);
        let limits = Limits::new().with_max_value_steps(max);
        let analysis = analyze(&root, &[], &limits, &Options::new());
        analysis
          .diagnostics()
          .iter()
          .any(|report: &Diagnostic| report.code().as_str() == LIMIT)
      };
      (0..2_000)
        .find(|&max| !runs_out(max))
        .expect("they are few")
    };
    assert_eq!(needed(3), needed(1) + 2 * each, "{own} for {wanted}");
  }
}

/// Where the limit ends before it is known whether a value of the variable's own type can be given
/// at all, the limit is what is said.
#[test]
fn a_limit_that_the_type_of_a_variable_meets_is_said() {
  let document =
    "type Query { f(a: i32): i32 } union U = i32 | string query Q($n: U!) { f(a: $n) }";
  for (max, expected) in [(0, LIMIT), (100, ALLOWED)] {
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("a.graphqlx", document)]);
    let limits = Limits::new().with_max_value_steps(max);
    let analysis = analyze(&root, &[], &limits, &Options::new());
    assert_eq!(
      reported(&analysis, document),
      [(expected, "$n")],
      "within {max} steps"
    );
  }
}
