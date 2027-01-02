//! What operations and fragments select, held against the types it is selected from: which type
//! each pair of braces chooses from, through lists, sets, maps and the type arguments of the type
//! before it; which field a name is, and of which type its value; which arguments it gives; and
//! what is refused of all that, each once and at its place.
#![cfg(all(any(feature = "std", feature = "alloc"), feature = "analysis"))]

use morandi::{
  analysis::graphqlx::{
    Analysis, Def, DefKind, Diagnostic, DiagnosticKind, Layout, Limits, Model, Namespace, Options,
    Package, Selection, SelectionArgument, SelectionKind, SourceFile, SourceId, Tier, TyId, TyKind,
    analyze, schema, validation,
  },
  diagnostic::{Diagnose, Location},
};

const ROOT: &str = validation::OPERATION_TYPE_EXISTENCE.as_str();
const FIELD: &str = validation::FIELD_SELECTIONS.as_str();
const LEAF: &str = validation::LEAF_FIELD_SELECTIONS.as_str();
const ARGUMENT: &str = validation::ARGUMENT_NAMES.as_str();
const TWICE: &str = validation::ARGUMENT_UNIQUENESS.as_str();
const REQUIRED: &str = validation::REQUIRED_ARGUMENTS.as_str();
const COMPOSITE: &str = validation::FRAGMENTS_ON_COMPOSITE_TYPES.as_str();
const CIRCLE: &str = validation::FRAGMENT_SPREADS_MUST_NOT_FORM_CYCLES.as_str();
const INTROSPECTION: &str = validation::NO_SCHEMA_INTROSPECTION.as_str();
const UNDEFINED: &str = schema::UNDEFINED_TYPE.as_str();
const CONDITION: &str = validation::FRAGMENT_SPREAD_TYPE_EXISTENCE.as_str();
const ROOT_KIND: &str = schema::ROOT_OPERATION_TYPE_NOT_OBJECT.as_str();
const OUTSIDE: &str = DiagnosticKind::OperationOutsideRoot.code().as_str();
const MARKER: &str = DiagnosticKind::MarkerMisuse.code().as_str();
const TIER: &str = DiagnosticKind::Tier.code().as_str();
const LIMIT: &str = DiagnosticKind::ResourceLimit.code().as_str();
const ARITY: &str = DiagnosticKind::GenericArity.code().as_str();
const ORPHAN: &str = DiagnosticKind::OrphanExtension.code().as_str();
const MIXED: &str = DiagnosticKind::MixedUnion.code().as_str();
const NOT_OUTPUT: &str = schema::FIELD_TYPE_NOT_OUTPUT_TYPE.as_str();

/// The schema the documents of these tests are of.
const SHOP: &str = "\
type Query {\n\
  product(id: id!): Product\n\
  products(first: i32! = 20, after: string): Page<Product>!\n\
  boxed(key: string): Slot<string!, Review!>\n\
  node(id: id!): Node\n\
  find(by: string!): [Hit!]!\n\
  shelves: [HashMap<string, Stock!>!]!\n\
  hits: HashMap<string, [Hit!]!>\n\
  colours: HashMap<Colour, i32!>\n\
  lucky: [NonZero<u8>!]\n\
}\n\
interface Node { id: id! }\n\
interface Named implements Node { id: id!  name: string! }\n\
type Product implements Node & Named {\n\
  id: id!\n\
  name: string!\n\
  colour: Colour\n\
  reviews(first: i32! = 10, stars: u8): [Review!]!\n\
  stock: HashMap<string, Stock!>!\n\
  tags: HashSet<string!>!\n\
  self: Product!\n\
}\n\
type Customer implements Node & Named { id: id!  name: string! }\n\
type Order implements Node { id: id!  total: i32! }\n\
type Review { stars: u8!  by: Customer }\n\
type Stock { count: u32!  shelf: string }\n\
type Page<T> { items: [T!]!  next: string  total: i32! }\n\
type Slot<K, V> { at(key: K, other: K): V  key: K }\n\
enum Colour { RED }\n\
input Find { name: string }\n\
union Hit = Product | Customer | Review\n\
type Products = [Product!]\n\
type Item = Product\n";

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

/// The analysis of a package of the one file `text`, with nothing beside it, within `limits`.
fn alone(text: &str, limits: &Limits) -> Analysis {
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("app.graphqlx", text)]);
  analyze(&root, &[], limits, &Options::new())
}

/// The analysis of the package `app` of the file `text`, on the packages `below` it, each named,
/// with its file and with what it depends on: `app` depends on the last alone.
fn beside(text: &str, tier: Tier, below: &[(&str, &str, &[&'static str])]) -> Analysis {
  let dependencies: Vec<Package<&str>> = below
    .iter()
    .map(|&(name, text, on)| {
      Package::new(name, Layout::Flat, Tier::Std)
        .with_dependencies(on.iter().copied())
        .with_files([SourceFile::new("lib.graphqlx", text)])
    })
    .collect();
  let root: Package<&str> = Package::new("app", Layout::Flat, tier)
    .with_dependencies(below.last().map(|&(name, ..)| name))
    .with_files([SourceFile::new("app.graphqlx", text)]);
  analyze(&root, &dependencies, &Limits::new(), &Options::new())
}

/// Each diagnostic's code, with what it points at in the one of `texts` that it stands in, which no
/// other is as long as.
fn told<'t>(analysis: &Analysis, texts: &[&'t str]) -> Vec<(&'static str, &'t str)> {
  analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| {
      let at = report.primary();
      let length = analysis.sources().source(SourceId::new(at.source())).len();
      let text = texts
        .iter()
        .find(|text| text.len() == length)
        .unwrap_or_else(|| panic!("no such text: {report:#?}"));
      (report.code().as_str(), slice(text, at))
    })
    .collect()
}

/// The help of the one diagnostic of `analysis`.
fn helped(analysis: &Analysis) -> Option<&str> {
  let mut reports = analysis.diagnostics().iter();
  let (Some(report), None) = (reports.next(), reports.next()) else {
    panic!("one report: {:#?}", analysis.diagnostics());
  };
  report.help()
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

/// The one diagnostic of `document`: its message, its label, what each other label says and points
/// at, and its help.
fn said(document: &str) -> (String, String, Vec<(String, String)>, Option<String>) {
  let analysis = shop(document);
  let mut reports = analysis.diagnostics().iter();
  let (Some(report), None) = (reports.next(), reports.next()) else {
    panic!("{document}: one report: {:#?}", analysis.diagnostics());
  };
  let shop_len = SHOP.len();
  let labels = (0..report.labels())
    .map(|index| {
      let label = report.label(index).expect("a label");
      let at = label.location();
      let source = analysis.sources().source(SourceId::new(at.source()));
      let text = if source.len() == shop_len {
        SHOP
      } else {
        document
      };
      (String::from(slice(text, at)), String::from(label.text()))
    })
    .collect();
  (
    report.to_string(),
    String::from(report.primary_label().unwrap_or_default()),
    labels,
    report.help().map(String::from),
  )
}

fn named<'a>(model: &'a Model, namespace: Namespace, name: &str) -> Def<'a> {
  let def = model
    .lookup(namespace, name)
    .unwrap_or_else(|| panic!("no `{name}`"));
  model.def(def)
}

/// `id` as the schema writes it.
fn ty(model: &Model, id: TyId) -> String {
  let ty = model.ty(id);
  let mut out = match ty.kind() {
    TyKind::Named(named) => {
      let args: Vec<String> = named
        .args()
        .iter()
        .map(|&arg| self::ty(model, arg))
        .collect();
      let name = model.def(named.def()).name();
      if args.is_empty() {
        String::from(name)
      } else {
        format!("{name}<{}>", args.join(", "))
      }
    }
    TyKind::List(element) => format!("[{}]", self::ty(model, element)),
    _ => String::from("?"),
  };
  if ty.non_null() {
    out.push('!');
  }
  out
}

/// `selections`, each with the type of its value, as one text.
fn written<'a>(model: &'a Model, selections: impl Iterator<Item = Selection<'a>>) -> String {
  let mut out = Vec::new();
  for selection in selections {
    let mut text = match selection.kind() {
      SelectionKind::Field(field) => {
        let (key, name) = (model.name(field.key()), model.name(field.name()));
        let arguments: Vec<&str> = selection
          .arguments()
          .map(|argument: SelectionArgument<'_>| {
            let taken = argument.argument().map(|id| model.member(id).name());
            assert_eq!(taken, Some(argument.name()));
            argument.name()
          })
          .collect();
        let owner = field
          .field()
          .map(|member| model.def(model.member(member).owner()).name());
        assert_eq!(owner.is_none(), name == "__typename");
        format!(
          "{key}={}.{name}({}): {}",
          owner.unwrap_or_default(),
          arguments.join(" "),
          ty(model, field.ty())
        )
      }
      SelectionKind::Spread(_) => String::from("..."),
      SelectionKind::Inline(None) => String::from("... on"),
      SelectionKind::Inline(Some(condition)) => {
        format!("... on {}", ty(model, model.type_expr(condition).ty()))
      }
      _ => panic!("a kind that is not told"),
    };
    let below = written(model, selection.selections());
    if !below.is_empty() {
      text.push_str(&format!(" {{ {below} }}"));
    }
    out.push(text);
  }
  out.join(", ")
}

/// What stands in the braces is in the model as it is written: each field with its key, the field
/// that it is and the type of its value, under the type arguments of the type it is selected from.
#[test]
fn a_document_holds_what_it_selects() {
  for (document, expected) in [
    // Through an object, a list of a type parameter's values, and an alias.
    (
      "query Q { all: products(first: 3) { items { id called: name } next total __typename } }",
      "all=Query.products(first): Page<Product>! { items=Page.items(): [Product!]! { \
       id=Product.id(): id!, called=Product.name(): string! }, next=Page.next(): string, \
       total=Page.total(): i32!, __typename=.__typename(): string! }",
    ),
    // A map holds its values, in a list and around one, and its key comes by itself.
    (
      "query Q { shelves { count shelf } hits { ... on Review { stars } } colours }",
      "shelves=Query.shelves(): [HashMap<string!, Stock!>!]! { count=Stock.count(): u32!, \
       shelf=Stock.shelf(): string }, hits=Query.hits(): HashMap<string!, [Hit!]!> { \
       ... on Review { stars=Review.stars(): u8! } }, \
       colours=Query.colours(): HashMap<Colour!, i32!>",
    ),
    // What a set and `NonZero` hold comes whole.
    (
      "fragment F on Product { tags stock { count } } query Q { lucky }",
      "tags=Product.tags(): HashSet<string!>!, \
       stock=Product.stock(): HashMap<string!, Stock!>! { count=Stock.count(): u32! }",
    ),
    // An argument's type is the instantiation's, and so is a value's.
    (
      "fragment F on Slot<string!, Review!> { at(key: \"a\", other: \"b\") { stars } key }",
      "at=Slot.at(key other): Review! { stars=Review.stars(): u8! }, key=Slot.key(): string!",
    ),
    // An interface's own fields, an inline fragment on another type, one without a type, and a
    // spread.
    (
      "fragment F on Node { id ... on Named { name ... { id } ...G } } fragment G on Node { id }",
      "id=Node.id(): id!, ... on Named { name=Named.name(): string!, \
       ... on { id=Named.id(): id! }, ... }",
    ),
    // A type alias is the type it stands for.
    (
      "fragment F on Item { name ... on Item { id } }",
      "name=Product.name(): string!, ... on Product { id=Product.id(): id! }",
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
    assert_eq!(written(model, def.selections()), expected, "{document}");
  }
}

/// The rows of the model say where each selection is written, whose it is, and what lies in its
/// braces.
#[test]
fn a_selection_says_where_it_is_written() {
  let document = "\
    query Q { one: product(id: \"1\") { ...Card ... { id } ... on Node { id } } }\n\
    fragment Card on Product { name }\n";
  let analysis = shop(document);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let q = named(model, Namespace::Operation, "query ^::app::Q");
  let card = named(model, Namespace::Type, "^::app::Card");
  let of = |def: Def<'_>| -> Vec<(&str, &str, Option<&str>)> {
    def
      .selected()
      .into_iter()
      .map(|id| {
        let selection = model.selection(id);
        assert_eq!((selection.id(), selection.owner()), (id, def.id()));
        (
          slice(document, selection.location()),
          slice(document, selection.extent()),
          selection.braces().map(|at| slice(document, at)),
        )
      })
      .collect()
  };
  let braces = "{ ...Card ... { id } ... on Node { id } }";
  assert_eq!(
    of(q),
    [
      (
        "product",
        "one: product(id: \"1\") { ...Card ... { id } ... on Node { id } }",
        Some(braces)
      ),
      ("Card", "...Card", None),
      ("...", "... { id }", Some("{ id }")),
      ("id", "id", None),
      ("Node", "... on Node { id }", Some("{ id }")),
      ("id", "id", None),
    ]
  );
  assert_eq!(of(card), [("name", "name", None)]);
  assert_eq!(model.selections().len(), 7);
  let product = q.selections().next().expect("a selection");
  let argument = product.arguments().next().expect("an argument");
  assert_eq!(slice(document, argument.location()), "id");
  assert_eq!(product.selections().count(), 3);
  // Nothing else has any.
  let page = named(model, Namespace::Type, "^::app::Page");
  assert_eq!(page.selections().count(), 0);
  assert!(page.selected().is_empty());
}

/// Each place, and what may stand in its braces: what is refused of it is refused once, at the
/// name, or at the braces that may not be there.
#[test]
fn what_may_be_selected_from_each_type() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    // The type before it says what `T` is.
    (
      "query Q { products { items { nmae } } }",
      &[(FIELD, "nmae")],
    ),
    (
      "query Q { products { items { stars } } }",
      &[(FIELD, "stars")],
    ),
    (
      "query Q { boxed { at(key: \"a\", other: \"b\") { stars id } } }",
      &[(FIELD, "id")],
    ),
    // A map's braces are its value's, and nobody names its key.
    (
      "query Q { shelves { key value { count } } }",
      &[(FIELD, "key"), (FIELD, "value")],
    ),
    ("query Q { hits { name } }", &[(FIELD, "name")]),
    // Braces where nothing can be chosen, and none where something is to be.
    ("query Q { colours { RED } }", &[(LEAF, "{ RED }")]),
    ("query Q { lucky { a } }", &[(LEAF, "{ a }")]),
    ("fragment F on Product { tags { a } }", &[(LEAF, "{ a }")]),
    (
      "fragment F on Product { name { a } colour { b } }",
      &[(LEAF, "{ a }"), (LEAF, "{ b }")],
    ),
    ("query Q { products { items } }", &[(LEAF, "items")]),
    (
      "query Q { shelves hits }",
      &[(LEAF, "shelves"), (LEAF, "hits")],
    ),
    ("fragment F on Product { called: self }", &[(LEAF, "self")]),
    // An interface has its own fields, and a union none.
    ("fragment F on Node { id name }", &[(FIELD, "name")]),
    ("fragment F on Hit { __typename name }", &[(FIELD, "name")]),
    (
      "fragment F on Hit { ... on Product { name } ... { name } }",
      &[(FIELD, "name")],
    ),
    // `__typename` stands everywhere and is a name.
    (
      "fragment F on Page<Node> { __typename kind: __typename }",
      &[],
    ),
    (
      "fragment F on Node { __typename(a: 1) { b } }",
      &[(ARGUMENT, "a"), (LEAF, "{ b }")],
    ),
    // Nobody asks for the schema.
    (
      "query Q { __schema { types { name } } it: __type(name: \"A\") { name } }",
      &[(INTROSPECTION, "__schema"), (INTROSPECTION, "__type")],
    ),
    // One mistake is one report: nothing is said of what stands below it.
    ("query Q { nope(a: 1) { b { c } } }", &[(FIELD, "nope")]),
    (
      "fragment F on Nothing { a { b } }",
      &[(CONDITION, "Nothing")],
    ),
    ("fragment F on Colour { a { b } }", &[(COMPOSITE, "Colour")]),
    (
      "fragment F on Node { ... on Find { a } ... on Nope { a } id }",
      &[(COMPOSITE, "Find"), (CONDITION, "Nope")],
    ),
  ];
  for (document, expected) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
  }
}

/// What nothing can be chosen from, a fragment cannot be on.
#[test]
fn a_fragment_is_on_an_object_an_interface_or_a_union() {
  for on in ["Product", "Page<Product>", "Node", "Hit", "Item"] {
    let analysis = shop(&format!("fragment F on {on} {{ __typename }}"));
    assert!(analysis.is_ok(), "{on}: {:#?}", analysis.diagnostics());
  }
  for on in [
    "Colour",
    "Find",
    "string",
    "u8",
    "HashMap<string, Product>",
    "Products",
  ] {
    for document in [
      format!("fragment F on {on} {{ __typename }}"),
      format!("query Q {{ ... on {on} {{ __typename }} }}"),
    ] {
      let analysis = shop(&document);
      assert_eq!(
        reported(&analysis, &document),
        [(COMPOSITE, on)],
        "{document}"
      );
    }
  }
  // A union of what is given alone, input objects, is no type of an answer either: under its type
  // arguments too. One that holds both is refused where it is declared, and that alone is said; one
  // that nobody refuses there, since its type arguments make it so or since a member names its type
  // parameter, is refused here.
  let types = "type Query { o: O } input A { a: i32 } input B { b: i32 } type O { o: i32 } \
               union U = A | B union Or<T> = T | i32 union With<T> = O | T \
               union Both<K, V> = K | V union Deep<T> = With<T> | i32 \
               type Box<T> { x: T } union Open<T> = Box<T> | A ";
  for (on, refused) in [
    ("U", true),
    ("Or<A>", true),
    ("Or<O>", false),
    ("With<A>", true),
    ("With<[A]>", true),
    ("With<U>", true),
    ("With<i32>", false),
    ("Both<A, O>", true),
    ("Both<A, B>", true),
    ("Both<Colour, O>", false),
    ("Deep<A>", true),
    ("Deep<[O]>", false),
    // Its declaration mixes them whatever `T` is, and nobody says it there.
    ("Open<i32>", true),
    ("Open<O>", true),
    ("Deep<Open<O>>", true),
  ] {
    for selected in [
      format!("fragment F on {on} {{ __typename }}"),
      format!("query Q {{ o {{ ... on {on} {{ __typename }} }} }}"),
    ] {
      let document = format!("{types}enum Colour {{ RED }} {selected}");
      let expected: &[(&str, &str)] = if refused { &[(COMPOSITE, on)] } else { &[] };
      let analysis = alone(&document, &Limits::new());
      assert_eq!(reported(&analysis, &document), expected, "{document}");
      // What stands in the braces is not looked at where the type is refused.
      let document = document.replace("__typename", "bogus");
      let expected = if refused {
        expected
      } else {
        &[(FIELD, "bogus")]
      };
      let analysis = alone(&document, &Limits::new());
      assert_eq!(reported(&analysis, &document), expected, "{document}");
    }
  }
  // Of one whose declaration is refused nothing more is said, however often it is named, and where it
  // is a type argument of another. One that only holds it has no error of its own, and is refused at
  // each condition that names it.
  let bad = "union Bad<T> = O | A | T";
  let far = "union Bad<T> = O | A | T union Far<T> = [Bad<T>] union Map<T> = HashMap<i32, Far<T>>";
  let given = "union Less<T> = Nope | O | T union Kept<T> = Both<string, Less<T>>";
  for (declared, on, holds) in [
    ("union M = A | O", ["M", "Or<M>", "Or<[M]>"], false),
    ("union M = O | Open<i32>", ["M", "Or<M>", "Or<[M]>"], false),
    ("union M = Nope | A | O", ["M", "Or<M>", "Or<[M]>"], false),
    (
      "union L<T> = Nope | O | T",
      ["L<A>", "L<[A]>", "Both<L<A>, B>"],
      false,
    ),
    (
      "union L<T> = Nope | A | T",
      ["L<O>", "L<[O]>", "Both<L<O>, B>"],
      false,
    ),
    (
      bad,
      ["Bad<i32>", "Both<Bad<i32>, B>", "Both<B, Bad<i32>>"],
      false,
    ),
    (far, ["Far<i32>", "Map<i32>", "Both<B, Map<i32>>"], true),
    (given, ["Kept<A>", "Kept<[A]>", "Kept<B>"], true),
  ] {
    let mut document = format!("{types}{declared}");
    for (at, on) in on.iter().enumerate() {
      document.push_str(&format!(
        " fragment F{at} on {on} {{ nope }} fragment G{at} on O {{ ... on {on} {{ nope }} }}"
      ));
    }
    let analysis = alone(&document, &Limits::new());
    let mut reports = reported(&analysis, &document);
    let all = reports.len();
    reports.retain(|&(code, _)| code != COMPOSITE);
    assert_eq!(reports.len(), 1, "{declared}: {reports:?}");
    let expected = if holds { 2 * on.len() } else { 0 };
    assert_eq!(all - 1, expected, "{declared}");
  }
  let document = format!("{types}union M = A | O fragment F on M {{ nope }}");
  let analysis = alone(&document, &Limits::new());
  assert_eq!(reported(&analysis, &document), [(MIXED, "O")]);
  // But a mistake beside it, in the same definition or in another, says nothing of the union, and
  // neither does one of a union that holds it, or that is only written in it: `Lone` holds nothing
  // of what it is given.
  let document = format!(
    "{types}fragment F on O {{ nope ... on Open<i32> {{ o }} }} fragment G on Open<O> {{ o }} \
     union Around = Open<i32> | Nope type P {{ p: i32 }} union Lone<T> = P | [Lone<T>] union Bad<T> = O | A | T \
     union Way<T> = O | T | Lone<Bad<i32>> fragment H on Way<A> {{ o }}"
  );
  let analysis = alone(&document, &Limits::new());
  assert_eq!(
    reported(&analysis, &document),
    [
      (FIELD, "nope"),
      (COMPOSITE, "Open<i32>"),
      (COMPOSITE, "Open<O>"),
      (schema::UNDEFINED_UNION_MEMBER.as_str(), "Nope"),
      (MIXED, "A"),
      (COMPOSITE, "Way<A>"),
    ]
  );
  // Nor is a field of such a type said again where it is selected.
  for (ty, selected) in [
    ("A", "x { a }"),
    ("A", "x"),
    ("[A!]!", "x { a }"),
    ("U", "x { a }"),
    ("U", "x"),
  ] {
    let document =
      format!("type Query {{ x: {ty} }} input A {{ a: i32 }} union U = A query Q {{ {selected} }}");
    let analysis = alone(&document, &Limits::new());
    let codes: Vec<&str> = reported(&analysis, &document)
      .iter()
      .map(|&(code, _)| code)
      .collect();
    assert_eq!(codes, [NOT_OUTPUT], "{document}");
  }
  // A marker is a word on other types, and no type of a value: that is said where it is named, and
  // nothing of what is chosen from it.
  for document in [
    "interface Sold @marker fragment F on Node { ... on Sold { nope } }",
    "interface Sold @marker fragment F on Sold { nope } query Q { product(id: \"1\") { ...F } }",
    "interface Sold @marker extend type Query { sold: Sold } query Q { sold { nope } }",
    "interface Sold @marker extend type Query { sold: Sold } query Q { sold }",
  ] {
    let analysis = shop(document);
    assert_eq!(
      reported(&analysis, document),
      [(MARKER, "Sold")],
      "{document}"
    );
  }
}

/// Arguments are found by their names; whether one is required is read under the type arguments of
/// the type that the field is selected from.
#[test]
fn the_arguments_of_a_field() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    (
      "query Q { product(id: \"1\") { reviews(stars: 1) { stars } } }",
      &[],
    ),
    ("query Q { product { id } }", &[(REQUIRED, "product")]),
    (
      "query Q { one: product() { id } }",
      &[(REQUIRED, "product")],
    ),
    (
      "query Q { products(frist: 1) { total } }",
      &[(ARGUMENT, "frist")],
    ),
    (
      "query Q { product(ID: 1) { id } }",
      &[(REQUIRED, "product"), (ARGUMENT, "ID")],
    ),
    (
      "query Q { products(first: 1, after: \"a\", first: 2, first: 3) { total } }",
      &[(TWICE, "first"), (TWICE, "first")],
    ),
    // `K` is `string!` here, and `string` there.
    (
      "fragment F on Slot<string!, i32> { at(key: \"a\", other: \"b\") }",
      &[],
    ),
    (
      "fragment F on Slot<string!, i32> { at(key: \"a\") }",
      &[(REQUIRED, "at")],
    ),
    ("fragment F on Slot<string, i32> { at }", &[]),
    // A name that is given again is that alone, whether the field takes it or not.
    (
      "query Q { products(last: 1, last: 2) { total } }",
      &[(ARGUMENT, "last"), (TWICE, "last")],
    ),
    (
      "query Q { nope(a: 1, b: 2, a: 3) { nope(a: 1, a: 2) } }",
      &[(FIELD, "nope"), (TWICE, "a")],
    ),
    (
      "fragment F on Product { __typename(a: 1, b: 2, a: 3) }",
      &[(ARGUMENT, "a"), (ARGUMENT, "b"), (TWICE, "a")],
    ),
  ];
  for (document, expected) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
  }
  // One that is declared twice is refused there: it is asked once, by its name.
  let types = "type Query { f(a: i32!, b: i32!, a: i32!): i32 } ";
  let declared = (schema::DUPLICATE_ARGUMENT_NAME.as_str(), "a");
  for (selected, expected) in [
    ("query Q { f(a: 1, b: 1) }", &[declared][..]),
    (
      "query Q { f }",
      &[declared, (REQUIRED, "f"), (REQUIRED, "f")],
    ),
  ] {
    let document = format!("{types}{selected}");
    let analysis = alone(&document, &Limits::new());
    assert_eq!(reported(&analysis, &document), expected, "{document}");
  }
}

/// A document, and what is said of it: the message, its label, the other labels with what each
/// points at, and the help.
type Said<'r> = (
  &'r str,
  &'r str,
  &'r str,
  &'r [(&'r str, &'r str)],
  Option<&'r str>,
);

/// What is said names the type as the schema does, and says what to write.
#[test]
fn what_is_said_of_a_selection() {
  let rows: &[Said<'_>] = &[
    (
      "query Q { products { totl } }",
      "`Page<Product>` has no field `totl`",
      "no such field",
      &[],
      Some("did you mean `total`?"),
    ),
    (
      "fragment F on Product { __typenam }",
      "`Product` has no field `__typenam`",
      "no such field",
      &[],
      Some("did you mean `__typename`?"),
    ),
    (
      "fragment F on Product { nothing_like_it }",
      "`Product` has no field `nothing_like_it`",
      "no such field",
      &[],
      None,
    ),
    (
      "query Q { node(id: \"1\") { id name } }",
      "`Node` has no field `name`",
      "no such field",
      &[],
      Some("`Product` and `Customer` have one: choose it in `... on Product { .. }`"),
    ),
    (
      "query Q { node(id: \"1\") { total } }",
      "`Node` has no field `total`",
      "no such field",
      &[],
      Some("`Order` has one: choose it in `... on Order { .. }`"),
    ),
    (
      "query Q { find(by: \"a\") { stars } }",
      "`Hit` has no field `stars`",
      "no such field",
      &[],
      Some("`Review` has one: choose it in `... on Review { .. }`"),
    ),
    (
      "query Q { find(by: \"a\") { nothing_like_it } }",
      "`Hit` has no field `nothing_like_it`",
      "no such field",
      &[],
      Some("a union has no field of its own: choose from its members, each in an inline fragment"),
    ),
    (
      "query Q { product(id: \"1\") { stock } }",
      "`stock` is a map of `Stock`, and nothing says what of each is wanted",
      "braces are missing",
      &[],
      Some(
        "write it in braces, `{ .. }`. Its fields are `count` and `shelf`; the key comes by itself",
      ),
    ),
    (
      "query Q { products { items } }",
      "`items` is a list of `Product`, and nothing says what of each is wanted",
      "braces are missing",
      &[],
      Some(
        "write it in braces, `{ .. }`. Among its fields are `id`, `name`, `colour`, `reviews`, \
         `stock`, `tags`",
      ),
    ),
    (
      "query Q { node(id: \"1\") }",
      "`node` is of the type `Node`, and nothing says what of it is wanted",
      "braces are missing",
      &[],
      Some("write it in braces, `{ .. }`. Its field is `id`"),
    ),
    (
      "query Q { find(by: \"a\") }",
      "`find` is a list of `Hit`, and nothing says what of each is wanted",
      "braces are missing",
      &[],
      Some("write it in braces, `{ .. }`"),
    ),
    (
      "fragment F on Product { tags { a } }",
      "`tags` is of the type `HashSet<string>!`, and nothing can be chosen from it",
      "nothing to choose",
      &[],
      Some("remove the braces: the value comes whole"),
    ),
    (
      "fragment F on Product { reviews(frist: 1) { stars } }",
      "`Product.reviews` takes no argument `frist`",
      "no such argument",
      &[("reviews", "the field is defined here")],
      Some("did you mean `first`?"),
    ),
    (
      "query Q { product { id } }",
      "`Query.product` needs `id: id!`",
      "an argument is missing",
      &[("id", "it is declared here")],
      Some("give it here, `id: ..`: a value or a variable"),
    ),
    (
      "query Q { products(first: 1, first: 2) { total } }",
      "`first` is given twice",
      "given again",
      &[("first", "given here first")],
      Some("give it once"),
    ),
    (
      "mutation Rate { rate }",
      "`Rate` is a mutation, and the schema has no mutation root",
      "the schema has no such root",
      &[],
      Some("name the object that is its root, `extend schema { mutation: .. }`"),
    ),
    (
      "fragment F on Colour { a }",
      "a fragment cannot be on `Colour`: nothing can be chosen from its values",
      "no object, no interface and no union",
      &[],
      Some("write the type whose fields the fragment chooses"),
    ),
    (
      "input In { a: i32 } union Given = In fragment F on Given { a }",
      "a fragment cannot be on `Given`: no answer has one",
      "a union of what is given",
      &[],
      Some("write the type whose fields the fragment chooses"),
    ),
    (
      "union With<T> = Product | T fragment F on With<Find> { id }",
      "a fragment cannot be on `With<Find>`: no answer has one",
      "a union of what is given and of what is answered",
      &[],
      Some("write the type whose fields the fragment chooses"),
    ),
    (
      "type Box<T> { x: T } union Open<T> = Box<T> | Find fragment F on Open<i32> { id }",
      "a fragment cannot be on `Open<i32>`: no answer has one",
      "a union of what is given and of what is answered",
      &[],
      Some("write the type whose fields the fragment chooses"),
    ),
    // A list, a set or a map of objects can be a member of a union, and is not asked for yet: by the
    // name that is written, and not as if it held nothing.
    (
      "fragment F on Products { id }",
      "a fragment cannot be on `Products`, which is `[Product!]`: a member of a union that is no \
       object cannot be asked for yet",
      "a list of objects",
      &[],
      Some("leave it out, or let the union hold an object with a field for the list"),
    ),
    (
      "type Many<T> = HashMap<string, [T!]!> \
       query Q { find(by: \"\") { ... on Many<Product> { id } } }",
      "a fragment cannot be on `Many<Product>`, which is \
       `HashMap<string, [Product!]!>`: a member of a union that is no object cannot be asked for yet",
      "a map of objects",
      &[],
      Some("leave it out, or let the union hold an object with a field for the map"),
    ),
    (
      "fragment F on HashMap<string, Hit> { __typename }",
      "a fragment cannot be on `HashMap<string, Hit>`: a member of a union that is no object cannot \
       be asked for yet",
      "a map of objects",
      &[],
      Some("leave it out, or let the union hold an object with a field for the map"),
    ),
    (
      "type Finds = [Find!] fragment F on Finds { name }",
      "a fragment cannot be on `[Find!]`: nothing can be chosen from its values",
      "no object, no interface and no union",
      &[],
      Some("write the type whose fields the fragment chooses"),
    ),
    // A help sends nobody to a member that cannot be asked for.
    (
      "union Found = Products | u8 extend type Query { found: Found } query Q { found { id } }",
      "`Found` has no field `id`",
      "no such field",
      &[],
      Some(
        "a union has no field of its own, and no member of this one is an object: none can be \
         asked for yet",
      ),
    ),
    (
      "union Found = Inner | u8 union Inner = Products | Product \
       extend type Query { found: Found } query Q { found { nothing_like_it } }",
      "`Found` has no field `nothing_like_it`",
      "no such field",
      &[],
      Some(
        "a union has no field of its own: choose from its members that are objects, each in an \
         inline fragment",
      ),
    ),
    (
      "query Q { __schema { types { name } } }",
      "`__schema` asks for the schema, which a program has already",
      "no field of a document",
      &[],
      Some("a tool that explores a server asks this by itself: leave it out here"),
    ),
  ];
  for (document, message, label, labels, help) in rows {
    let found = said(document);
    assert_eq!(found.0, *message, "{document}");
    assert_eq!(found.1, *label, "{document}");
    let expected: Vec<(String, String)> = labels
      .iter()
      .map(|&(at, text)| (String::from(at), String::from(text)))
      .collect();
    assert_eq!(found.2, expected, "{document}");
    assert_eq!(found.3.as_deref(), *help, "{document}");
  }
}

/// An operation asks the schema's root of its kind, written or presumed: one that the schema has
/// not is said at the operation, and one that a rule refuses is that rule's alone.
#[test]
fn an_operation_asks_the_schemas_root() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    ("query Q { product(id: 1) { id } }", &[]),
    (
      "mutation M { a } subscription S { a }",
      &[(ROOT, "M"), (ROOT, "S")],
    ),
    // Presumed by its name.
    (
      "mutation M { a b } type Mutation { a: i32 }",
      &[(FIELD, "b")],
    ),
    // Written in the schema, under a name of its own.
    (
      "extend schema { mutation: Change } mutation M { a b } type Change { a: i32 }",
      &[(FIELD, "b")],
    ),
    (
      "extend schema { mutation: Node } mutation M { a }",
      &[(ROOT_KIND, "Node")],
    ),
    (
      "extend schema { mutation: Nope } mutation M { a }",
      &[(schema::UNDEFINED_ROOT_OPERATION_TYPE.as_str(), "Nope")],
    ),
  ];
  for (document, expected) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
  }
  // That a schema has no query root is one mistake, whatever is asked of it.
  let analysis = alone("scalar S query Q { a } query R { b }", &Limits::new());
  let codes: Vec<&str> = analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| report.code().as_str())
    .collect();
  assert_eq!(codes, [schema::MISSING_QUERY_ROOT_OPERATION_TYPE.as_str()]);
  // One in a library is refused for that, and asks nothing.
  let library = "type Thing { a: i32 } query Q { nope } mutation M { nope } \
                 fragment F on Thing { a b }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_dependencies(["lib"])
    .with_files([SourceFile::new("shop.graphqlx", SHOP)]);
  let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
  assert_eq!(
    reported(&analysis, library),
    [(OUTSIDE, "Q"), (OUTSIDE, "M"), (FIELD, "b")]
  );
}

/// Of two fields of one name, which is refused where they are written, the first is chosen from.
#[test]
fn the_first_of_two_fields_of_one_name_is_chosen() {
  let document = "type Query { a: i32  a: Product } type Product { b: i32 } query Q { a }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("app.graphqlx", document)]);
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
  assert_eq!(
    reported(&analysis, document),
    [(schema::DUPLICATE_FIELD_NAME.as_str(), "a")]
  );
}

/// A definition whose selections the limit has no place for has none of them, and one behind it
/// that fits has its own. Holding them against the types stops where its steps run out.
#[test]
fn the_limits_on_selections() {
  let document = "query Q { products { total next } } fragment F on Product { id } \
                  fragment G on Product { id name }";
  let selected = |analysis: &Analysis| -> Vec<u32> {
    let model = analysis.model();
    [
      (Namespace::Operation, "query ^::app::Q"),
      (Namespace::Type, "^::app::F"),
      (Namespace::Type, "^::app::G"),
    ]
    .iter()
    .map(|&(namespace, name)| named(model, namespace, name).selected().len())
    .collect()
  };
  for (max, refused, held) in [
    (6, &[][..], [3, 1, 2]),
    (5, &["G"][..], [3, 1, 0]),
    (2, &["Q", "G"][..], [0, 1, 0]),
    (0, &["Q", "F", "G"][..], [0, 0, 0]),
  ] {
    let analysis = within(document, &Limits::new().with_max_selections(max));
    let expected: Vec<(&str, &str)> = refused.iter().map(|&name| (LIMIT, name)).collect();
    assert_eq!(reported(&analysis, document), expected, "{max}");
    assert_eq!(selected(&analysis), held, "{max}");
  }
  let analysis = within("query Q { nope }", &Limits::new().with_max_selections(0));
  assert_eq!(
    analysis
      .diagnostics()
      .iter()
      .next()
      .map(|report| report.to_string()),
    Some(String::from(
      "the selections of `Q` would pass the limit of 0 that the documents may write, so an \
       operation with none of them is in the model"
    ))
  );

  let document = "query Q { products { items { nope } } } fragment F on Product { nope }";
  let steps = |max: u32| {
    let analysis = within(document, &Limits::new().with_max_selection_steps(max));
    reported(&analysis, document)
  };
  let fields = |max: u32| steps(max).iter().filter(|(code, _)| *code == FIELD).count();
  let whole = (0..64)
    .find(|&max: &u32| fields(max) == 2)
    .expect("the steps are few");
  assert_eq!(steps(whole - 1), [(FIELD, "nope"), (LIMIT, "F")]);
  assert_eq!(steps(0), [(LIMIT, "Q")]);
  let analysis = within(document, &Limits::new().with_max_selection_steps(0));
  let report = analysis.diagnostics().iter().next().expect("a report");
  assert_eq!(
    report.to_string(),
    "what `Q` selects cannot be held against the types within the limit of 0: the rest of it is not \
     judged"
  );
  assert_eq!(
    report.help(),
    Some("raise `Limits::max_selection_steps`, or select less")
  );
}

/// `text`, with a fragment that spreads itself.
fn looped(text: &str) -> String {
  format!("{text} fragment Loop on Nope {{ ...Loop }}")
}

/// The steps that the selections of `text` need to be held against types: the fewest within which a
/// fragment that spreads itself is told, which is asked for once they all are, and takes none. What
/// is asked behind that takes steps of its own.
fn steps(text: &str) -> u32 {
  let text = &looped(text);
  let runs_out = |max: u32| {
    !alone(text, &Limits::new().with_max_selection_steps(max))
      .diagnostics()
      .iter()
      .any(|report: &Diagnostic| report.code().as_str() == CIRCLE)
  };
  let (mut short, mut enough) = (0, 4096);
  assert!(runs_out(short) && !runs_out(enough), "{text}");
  while enough - short > 1 {
    let max = u32::midpoint(short, enough);
    if runs_out(max) {
      short = max;
    } else {
      enough = max;
    }
  }
  enough
}

/// A step is paid for each thing that is looked at, whatever is found in it: so nothing that a
/// document writes makes work that no step pays for.
#[test]
fn a_step_is_paid_for_each_thing_that_is_looked_at() {
  // Each with its selections, then what is read once: the definitions, the extensions and the
  // fields of the types that something is selected from; and what each field's type holds.
  let rows: &[(&str, u32)] = &[
    ("type Query { a: i32 } query Q { a }", 1 + 2 + 1),
    ("type Query { a: i32 } query Q { a b: a c: a }", 3 + 2 + 1),
    (
      "type Query { a: i32 } extend type Query { b: i32 } query Q { a }",
      1 + 4 + 1,
    ),
    // Four lists, and what is in them.
    (
      "type Query { xs: [[[[i32]]]] } query Q { a: xs b: xs c: xs }",
      3 + 2 + 5,
    ),
    // A map, the set that it holds, `NonZero` in that, and what is in it.
    (
      "type Query { xs: HashMap<i32, HashSet<NonZero<i32>!>> } query Q { xs }",
      1 + 2 + 4,
    ),
    // Four arguments that nothing takes.
    (
      "type Query { f: i32 } query Q { f(a: 1 b: 2) __typename(a: 1 b: 2) }",
      2 + 2 + 1 + 4,
    ),
    // One that is given and three that are taken, twice.
    (
      "type Query { f(a: i32 b: i32 c: i32): i32 } query Q { f(a: 1) g: f(a: 1) }",
      2 + 2 + 1 + 2 * (1 + 3),
    ),
    // The list and its `T`, read under `i32`; then the list and what is in it.
    (
      "type Query { p: P<i32> } type P<T> { xs: [T] } query Q { p { xs } }",
      (1 + 2 + 1) + (1 + 2 + 2 + 2),
    ),
    // The union's two members are flattened, and then each is looked at, once: no object is among
    // them, whatever name the union has not. The help looks at the two again for each name.
    (
      "scalar A scalar B union U = A | B type Query { u: U } query Q { u { x y z } }",
      (1 + 2 + 1) + (2 + 2) + 3 * (1 + 2),
    ),
    // Both are objects: each has two things to read, once, and is looked at for each name.
    (
      "type A { a: i32 } type B { b: i32 } union U = A | B type Query { u: U } \
       query Q { u { x y z } }",
      (1 + 2 + 1) + (2 + 2) + (2 + 2) + 3 * (1 + 2 + 2),
    ),
  ];
  for &(text, expected) in rows {
    assert_eq!(steps(text), expected, "{text}");
  }
  // A type has the arguments that its parameters' defaults fill too, though nobody writes them:
  // `v` is of a union with ten, which its non-null form is made of, which is judged by them, and
  // which its nullable form, that is chosen from, is made of; and of each other such type the same.
  let filled = |of: &str| {
    let defaults: String = (0..9).map(|at| format!(", P{at} = i32")).collect();
    format!(
      "union U<T{defaults}> = T type Box<T> {{ v: T! }} type A {{ x: i32 }} type B {{ x: i32 }} \
       type Query {{ x: i32 }} {of}"
    )
  };
  let one = steps(&filled("fragment F on Box<U<A>> { v { __typename } }"));
  assert_eq!(one, (1 + 2 + 1 + 10) + (1 + 10) + 10 + 1);
  let two = steps(&filled(
    "fragment F on Box<U<A>> { v { __typename } } fragment G on Box<U<B>> { v { __typename } }",
  ));
  assert_eq!(two - one, (1 + 1 + 10) + (1 + 10) + 10 + 1);
  // One that is written with its `!` is its own non-null form.
  let whole = steps(&filled("fragment F on Box<U<A>!> { v { __typename } }"));
  assert_eq!(whole, (1 + 2 + 1) + (1 + 10) + 10 + 1);
  // The first help on an interface looks at every definition for the objects that write it, and at
  // what each object is made of and writes; each help after it at those objects alone.
  let types = "interface I { a: i32 } type A implements I { a: i32 b: i32 } type Query { i: I } ";
  let once = format!("{types}query Q {{ i {{ b }} }}");
  let analysis = alone(&looped(&once), &Limits::new());
  let model = analysis.model();
  let everything: usize = model
    .defs()
    .into_iter()
    .map(|def| {
      let def = model.def(def);
      let object = def.kind() == DefKind::Object && def.type_params().len() == 0;
      let within: usize = def
        .contributions()
        .map(|part| 1 + part.implements().len())
        .sum();
      1 + if object { within } else { 0 }
    })
    .sum();
  let everything = u32::try_from(everything).expect("the definitions are few");
  // `i`; `b`, the two of `I`, and the help: `A`, the three of it, and what the module calls it: its
  // name, and that of the package.
  let expected = (1 + 2 + 1) + (1 + 2 + everything + 1 + 3 + 2);
  assert_eq!(steps(&once), expected);
  let twice = format!("{types}query Q {{ i {{ b b }} }}");
  assert_eq!(steps(&twice), expected + 1 + 1);
  // It is found for each module once, and a long name takes the more, there alone. Each operation
  // more is a definition more to look at.
  let long = "A".repeat(640);
  let types = types.replace("type A ", &format!("type {long} "));
  let once = format!("{types}query Q {{ i {{ b }} }}");
  assert_eq!(steps(&once), expected + 10);
  let again = format!("{types}query Q {{ i {{ b b }} }} query R {{ i {{ b }} }}");
  assert_eq!(steps(&again), expected + 10 + 1 + 2 + (1 + 1 + 1));
  // Another module has a name for it of its own; and each glob there may be what brings it.
  let other = "mod m { use ~::n::*  use ~::o::*  query Q { i { b } } } mod n {} mod o {}";
  let text = format!("{once} {other}");
  assert_eq!(steps(&text), expected + 10 + 1 + (1 + 1 + 1) + (2 + 11 + 1));
}

/// An operation has a root of a type that is written: one that the schema has by its name alone,
/// and that has type parameters, is refused at its name, once, whatever is chosen from it.
#[test]
fn a_root_by_its_name_has_no_type_parameters() {
  for (name, operation) in [
    ("Query", "query"),
    ("Mutation", "mutation"),
    ("Subscription", "subscription"),
  ] {
    let others = if name == "Query" {
      ""
    } else {
      "type Query { a: i32 } "
    };
    let document = format!(
      "{others}type {name}<T> {{ value: T }} {operation} A {{ value }} {operation} B {{ nope }}"
    );
    let analysis = alone(&document, &Limits::new());
    assert_eq!(
      reported(&analysis, &document),
      [(ARITY, name)],
      "{document}"
    );
    let a = named(
      analysis.model(),
      Namespace::Operation,
      &format!("{operation} ^::app::A"),
    );
    let nothing = a.selections().next().map(|value| match value.kind() {
      SelectionKind::Field(field) => (field.field(), ty(analysis.model(), field.ty())),
      _ => panic!("a field"),
    });
    assert_eq!(nothing, Some((None, String::from("?"))));
    // Also where its selections are left out.
    let analysis = alone(&document, &Limits::new().with_max_selections(0));
    assert_eq!(
      reported(&analysis, &document),
      [(ARITY, name), (LIMIT, "A"), (LIMIT, "B")],
      "{document}"
    );
    // An instantiation that the schema writes is a root as any other.
    let document = if name == "Query" {
      String::from("schema { query: Query<i32!> } type Query<T> { value: T } query A { value }")
    } else {
      format!(
        "schema {{ query: Query {operation}: {name}<i32!> }} type Query {{ a: i32 }} \
         type {name}<T> {{ value: T }} {operation} A {{ value }}"
      )
    };
    let analysis = alone(&document, &Limits::new());
    assert!(
      analysis.is_ok(),
      "{document}: {:#?}",
      analysis.diagnostics()
    );
    let a = named(
      analysis.model(),
      Namespace::Operation,
      &format!("{operation} ^::app::A"),
    );
    assert_eq!(
      written(analysis.model(), a.selections()),
      format!("value={name}.value(): i32!")
    );
  }
}

/// An extension that the orphan rule refuses gives a type no field: neither the documents of the
/// package that defines it nor those of the one that extends it choose one from it.
#[test]
fn a_refused_extension_gives_a_type_no_field() {
  let library = "type P { ok: i32 } fragment F on P { ok extra }";
  let text = "type Query { p: ^::lib::P } extend type ^::lib::P { extra(a: i32!): i32 } \
              query Q { p { ok more: extra } }";
  let analysis = beside(text, Tier::Std, &[("lib", library, &[])]);
  let found = told(&analysis, &[library, text]);
  let (refused, others): (Vec<_>, Vec<_>) =
    found.into_iter().partition(|(code, _)| *code == ORPHAN);
  assert_eq!(refused.len(), 1, "{refused:#?}");
  assert_eq!(others, [(FIELD, "extra"), (FIELD, "extra")]);
  let model = analysis.model();
  let fields: Vec<Option<&str>> = named(model, Namespace::Type, "^::lib::F")
    .selections()
    .map(|selection| match selection.kind() {
      SelectionKind::Field(field) => field.field().map(|field| model.member(field).name()),
      _ => panic!("a field"),
    })
    .collect();
  assert_eq!(fields, [Some("ok"), None]);
  // One that the package itself writes gives it what it says.
  let document = "type Query { a: i32 } extend type Query { b: i32 } query Q { a b }";
  let analysis = alone(document, &Limits::new());
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
}

/// A help names what would be right in the document that it is said of: an object that is one of the
/// type at hand, under its type arguments, and by a path that means it there.
#[test]
fn a_help_names_what_the_document_can_write() {
  let one = |path: &str| {
    Some(format!(
      "`{path}` has one: choose it in `... on {path} {{ .. }}`"
    ))
  };
  // `A` is of another instantiation of the interface, and `B` of the one at hand.
  let types = "interface I<T> { some: T } type A implements I<i32> { some: i32 other: i32 } \
               type Query { item: I<string> } query Q { item { other } } ";
  assert_eq!(helped(&alone(types, &Limits::new())), None);
  let text = format!("{types}type B implements I<string> {{ some: string other: i32 }}");
  assert_eq!(
    helped(&alone(&text, &Limits::new())).map(String::from),
    one("B")
  );
  // A generic one is not named: nothing says of which type arguments it would be.
  let text = format!(
    "{types}type B<T> implements I<string> {{ some: string other: T }} \
     extend type Query {{ written: B<i32> }}"
  );
  assert_eq!(helped(&alone(&text, &Limits::new())), None);
  // More than two are not counted.
  let text = format!(
    "{types}type B implements I<string> {{ some: string other: i32 }} \
     type C implements I<string> {{ some: string other: i32 }} \
     type D implements I<string> {{ some: string other: i32 }}"
  );
  assert_eq!(
    helped(&alone(&text, &Limits::new())),
    Some("`B`, `C` and others have one: choose it in `... on B { .. }`")
  );

  // One of another module goes by its path, and so does one whose name means something else where
  // the document stands.
  let text = "interface I { some: i32 } type Query { item: I } query Q { item { other } } \
              mod below { mod more { type A implements ~::I { some: i32 other: i32 } } }";
  assert_eq!(
    helped(&alone(text, &Limits::new())).map(String::from),
    one("~::below::more::A")
  );
  let text = "interface I { some: i32 } type Query { item: I } \
              type A implements I { some: i32 other: i32 } \
              mod below { type A { nothing: i32 } query Q { item { other } } }";
  assert_eq!(
    helped(&alone(text, &Limits::new())).map(String::from),
    one("~::A")
  );
  let text = "interface I { some: i32 } type Query { item: I } \
              type A implements I { some: i32 other: i32 } \
              mod below { query Q { item { other } } }";
  assert_eq!(
    helped(&alone(text, &Limits::new())).map(String::from),
    one("~::A")
  );

  // A path that is too long to be read is left out, and what has a shorter one is proposed.
  let far = "n".repeat(70);
  let deep =
    format!("mod {far} {{ mod {far} {{ type Far implements ~::I {{ some: i32 other: i32 }} }} }}");
  let text = format!(
    "interface I {{ some: i32 }} type Query {{ item: I }} query Q {{ item {{ other }} }} {deep}"
  );
  assert_eq!(
    helped(&alone(&text, &Limits::new())),
    Some("`Far` has one: choose it in an inline fragment on that type")
  );
  let text = format!("{text} type Near implements I {{ some: i32 other: i32 }}");
  assert_eq!(
    helped(&alone(&text, &Limits::new())),
    Some("`Near` and `Far` have one: choose it in `... on Near { .. }`")
  );
  // The longest that is written has 128 bytes, `~::` and `::O` among them.
  for (bytes, written) in [(122, true), (123, false)] {
    let module = "n".repeat(bytes);
    let text = format!(
      "interface I {{ some: i32 }} type Query {{ item: I }} query Q {{ item {{ other }} }} \
       mod {module} {{ type O implements ~::I {{ some: i32 other: i32 }} }}"
    );
    let analysis = alone(&text, &Limits::new());
    let path = format!("~::{module}::O");
    assert_eq!(path.len() <= 128, written);
    let help = helped(&analysis).expect("a help");
    assert_eq!(help.contains(&path), written, "{help}");
  }
  let name = "N".repeat(200);
  let text = format!(
    "interface I {{ some: i32 }} type Query {{ item: I }} query Q {{ item {{ other }} }} \
     type {name} implements I {{ some: i32 other: i32 }}"
  );
  let analysis = alone(&text, &Limits::new());
  let help = helped(&analysis).expect("a help");
  assert!(
    help.len() < 250 && help.ends_with("has one: choose it in an inline fragment on that type"),
    "{help}"
  );
  // And of a type with many long names a message says the first.
  let names: Vec<String> = ('A'..='H')
    .map(|letter| String::from(letter).repeat(100))
    .collect();
  let given: String = names
    .iter()
    .map(|name| format!("type {name} {{ x: i32 }} "))
    .collect();
  let text = format!(
    "type Wide<A, B, C, D, E, F, G, H> {{ x: i32 }} type Query {{ x: i32 }} {given} \
     fragment F on Wide<{}> {{ nope }}",
    names.join(", ")
  );
  let analysis = alone(&text, &Limits::new());
  let report = analysis.diagnostics().iter().next().expect("a report");
  let message = report.to_string();
  assert!(
    message.len() < 400 && message.ends_with("has no field `nope`"),
    "{message}"
  );

  // One of a dependency goes by the package, and one of a package that the document's does not
  // depend on is not named.
  let base = "interface I { some: i32 } type Far implements I { some: i32 other: i32 }";
  let library = "type Holder { item: ^::base::I } \
                 type Near implements ^::base::I { some: i32 other: i32 }";
  let text = "type Query { holder: ^::lib::Holder } query Q { holder { item { other } } }";
  let analysis = beside(
    text,
    Tier::Std,
    &[("base", base, &[]), ("lib", library, &["base"])],
  );
  assert_eq!(helped(&analysis).map(String::from), one("^::lib::Near"));
  let library = "type Holder { item: ^::base::I }";
  let analysis = beside(
    text,
    Tier::Std,
    &[("base", base, &[]), ("lib", library, &["base"])],
  );
  assert_eq!(helped(&analysis), None);
  // Where the object that has the field has the name of the type that has it not, each goes by what
  // means it there.
  let library = "interface Item { some: i32 }";
  let text = "type Item implements ^::lib::Item { some: i32 other: i32 } \
              type Query { item: ^::lib::Item } query Q { item { other } }";
  let analysis = beside(text, Tier::Std, &[("lib", library, &[])]);
  assert_eq!(helped(&analysis).map(String::from), one("Item"));
  let report = analysis.diagnostics().iter().next().expect("a report");
  assert_eq!(report.to_string(), "`^::lib::Item` has no field `other`");
  // The members of a union, the same.
  let library = "type A { other: i32 } type B { some: i32 } union U = A | B";
  let text = "type Query { item: ^::lib::U } query Q { item { other } }";
  let analysis = beside(text, Tier::Std, &[("lib", library, &[])]);
  assert_eq!(helped(&analysis).map(String::from), one("^::lib::A"));

  // An argument that is given already is not proposed for another name.
  let types = "type Query { f(count: i32 other: i32): i32 } ";
  let text = format!("{types}query Q {{ f(cont: 1) }}");
  assert_eq!(
    helped(&alone(&text, &Limits::new())),
    Some("did you mean `count`?")
  );
  let text = format!("{types}query Q {{ f(cont: 1 count: 2) }}");
  assert_eq!(helped(&alone(&text, &Limits::new())), None);

  // `__typename` is no event, which a subscription answers.
  let types = "type Query { a: i32 } type Subscription { a: i32 } ";
  let text = format!("{types}query Q {{ __typenam }}");
  assert_eq!(
    helped(&alone(&text, &Limits::new())),
    Some("did you mean `__typename`?")
  );
  for selected in ["__typenam", "... { __typenam }"] {
    let text = format!("{types}subscription S {{ {selected} }}");
    assert_eq!(helped(&alone(&text, &Limits::new())), None, "{selected}");
  }

  // A root is added to a schema that there is, written or presumed. Where there is none, a
  // definition is proposed, with a query root unless an extension names one.
  for (types, written) in [
    ("scalar S", "schema { query: .. mutation: .. }"),
    (
      "type Root { x: i32 } extend schema { query: Root }",
      "schema { mutation: .. }",
    ),
    (
      "type Root { x: i32 } schema { query: Root }",
      "extend schema { mutation: .. }",
    ),
    ("type Query { x: i32 }", "extend schema { mutation: .. }"),
  ] {
    // Each operation without a root is told the same of the schema.
    let analysis = alone(
      &format!("{types} mutation M {{ a }} mutation N {{ a }}"),
      &Limits::new(),
    );
    let helps: Vec<Option<&str>> = analysis
      .diagnostics()
      .iter()
      .filter(|report: &&Diagnostic| report.code().as_str() == ROOT)
      .map(Diagnose::help)
      .collect();
    let expected = format!("name the object that is its root, `{written}`");
    assert_eq!(helps, [Some(&*expected), Some(&*expected)], "{types}");
  }
}

/// An operation has the tier of the root that it asks, written or presumed: what it chooses has
/// none that is above.
#[test]
fn an_operation_has_the_tier_of_its_root() {
  for (schema, query, mutation) in [
    (
      "type Query { a: i32 } type Mutation { a: [i32!] }",
      Tier::Core,
      Tier::Alloc,
    ),
    (
      "schema { query: Q mutation: M } type Q { a: string } type M { a: i32 }",
      Tier::Alloc,
      Tier::Core,
    ),
  ] {
    let document = format!("{schema} query A {{ a }} mutation B {{ a }}");
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("app.graphqlx", document.as_str())]);
    let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
    assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
    let model = analysis.model();
    let a = named(model, Namespace::Operation, "query ^::app::A");
    let b = named(model, Namespace::Operation, "mutation ^::app::B");
    assert_eq!((a.tier(), b.tier()), (query, mutation), "{schema}");
  }
}

/// An operation of a library, which no schema answers, needs nothing of the root's.
#[test]
fn an_operation_that_is_bound_to_no_root_has_no_tier_of_it() {
  let library = "query D { x } mutation M { x }";
  for field in ["string", "i32", "[i32]"] {
    let text = format!("type Query {{ x: i32 other: {field} }} query Q {{ x }}");
    let analysis = beside(&text, Tier::Std, &[("lib", library, &[])]);
    assert_eq!(
      told(&analysis, &[library, &text]),
      [(OUTSIDE, "D"), (OUTSIDE, "M")]
    );
    let model = analysis.model();
    let tier = |name: &str| named(model, Namespace::Operation, name).tier();
    assert_eq!(tier("query ^::lib::D"), Tier::Core, "{field}");
    let root = if field == "i32" {
      Tier::Core
    } else {
      Tier::Alloc
    };
    assert_eq!(tier("query ^::app::Q"), root, "{field}");
  }
}

/// `__typename` is a `string`, which no type declares as it does every other field: it counts for
/// the tier, and is reported in a package that is below that.
#[test]
fn typename_counts_for_the_tier() {
  let text = "type Query { x: i32 i: I } interface I { x: i32 } query A { x } \
              query B { i { ... on I { t: __typename } } } fragment F on I { __typename x } \
              fragment G on I { x }";
  let analysis = alone(text, &Limits::new());
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  for (namespace, name, tier) in [
    (Namespace::Operation, "query ^::app::A", Tier::Core),
    (Namespace::Operation, "query ^::app::B", Tier::Alloc),
    (Namespace::Type, "^::app::F", Tier::Alloc),
    (Namespace::Type, "^::app::G", Tier::Core),
  ] {
    assert_eq!(named(model, namespace, name).tier(), tier, "{name}");
  }
  let analysis = beside(text, Tier::Core, &[]);
  assert_eq!(
    reported(&analysis, text),
    [(TIER, "__typename"), (TIER, "__typename")]
  );
  let report = analysis.diagnostics().iter().next().expect("a report");
  assert_eq!(
    report.to_string(),
    "`__typename` is a `string`, which needs `alloc`, and package `app` is declared at tier `core`"
  );
  assert_eq!(
    report.help(),
    Some("declare package `app` at tier `alloc` or above, or leave `__typename` out")
  );
  assert!(beside(text, Tier::Alloc, &[]).is_ok());
}

/// The type of an inline fragment is a type that the package writes: it counts for the tier.
#[test]
fn an_inline_fragments_type_counts_for_the_tier() {
  let library = "interface Thing { a: i32 } type Small implements Thing { a: i32 } \
                 type Big implements Thing { a: i32  all: [i32!] }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  for (on, expected) in [("Small", &[][..]), ("Big", &[(TIER, "^::lib::Big")])] {
    let document = format!(
      "type Query {{ a: ^::lib::Thing }} query Q {{ a {{ ... on ^::lib::{on} {{ a }} }} }}"
    );
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Core)
      .with_dependencies(["lib"])
      .with_files([SourceFile::new("app.graphqlx", document.as_str())]);
    let analysis = analyze(
      &root,
      core::slice::from_ref(&dependency),
      &Limits::new(),
      &Options::new(),
    );
    assert_eq!(reported(&analysis, &document), expected, "{on}");
  }
  // So the operation needs what the type does, though nothing else in it does.
  let document = "interface Thing { a: i32 } type Small implements Thing { a: i32 } \
                  type Big implements Thing { a: i32  all: [i32!] } type Query { a: Thing } \
                  query A { a { ... on Small { a } } } query B { a { ... on Big { a } } }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("app.graphqlx", document)]);
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let tier = |name: &str| named(analysis.model(), Namespace::Operation, name).tier();
  assert_eq!(tier("query ^::app::A"), Tier::Core);
  assert_eq!(tier("query ^::app::B"), Tier::Alloc);
}

/// What is passed over, since somebody else refuses it, is refused where its own cause is: an error
/// that has nothing to do with it neither keeps that from being said nor says it.
#[test]
fn a_mistake_is_silent_only_where_its_own_cause_is_told() {
  // The marker is refused beside a field that is none, and beside one in another operation.
  let rows: &[(&str, &[(&str, &str)])] = &[
    (
      "type Query { x: i32 } query Q { missing ... on MapKey { __typename } }",
      &[(FIELD, "missing"), (MARKER, "MapKey")],
    ),
    (
      "type Query { x: i32 } query Q { ... on MapKey { __typename } missing } fragment F on MapKey { a }",
      &[(MARKER, "MapKey"), (FIELD, "missing"), (MARKER, "MapKey")],
    ),
    // The cause is told once, where it is written, whatever rests on it: by an alias of it, by a
    // type argument, and by a default.
    (
      "type Query { b: B } input In { x: i32 } type Box<T> { v: T } type B = Box<In> \
       query Q { b { v { x } } }",
      &[(NOT_OUTPUT, "In")],
    ),
    (
      "type Query { b: Box } input In { x: i32 } type Box<T = In> { v: T } \
       query Q { b { v { x } } }",
      &[(NOT_OUTPUT, "Box")],
    ),
    (
      "type Query { b: Box<In> } input In { x: i32 } type Box<T> { v: T w: Box<T> } \
       query Q { b { w { w { v { x } } } } }",
      &[(NOT_OUTPUT, "In")],
    ),
    (
      "type Query { b: [Nope] } query Q { b { x } nope }",
      &[(UNDEFINED, "Nope"), (FIELD, "nope")],
    ),
  ];
  for (text, expected) in rows {
    assert_eq!(
      told(&alone(text, &Limits::new()), &[text]),
      *expected,
      "{text}"
    );
  }
}

/// What a type of the schema cannot be is the schema's mistake, and a field and a root of it say
/// nothing of it, whatever is wrong and whichever way leads to it; a condition says nothing where an
/// error stands in what it names.
#[test]
fn the_schemas_mistake_is_said_once() {
  let limits = Limits::new();
  type Row<'r> = (&'r str, Limits, &'r [(&'r str, &'r str)]);
  let rows: &[Row<'_>] = &[
    (
      "input In { x: i32 } type Root<T> { value: T } schema { query: Root<In> } \
       query Q { value { x } }",
      limits,
      &[(NOT_OUTPUT, "In")],
    ),
    (
      "type Query { ok: i32 } extend type Query<T> { extra: T } query Q { extra }",
      limits,
      &[(ARITY, "<T>")],
    ),
    // What the schema says of two roots of which one is none is the schema's to say.
    (
      "schema { query: i32 mutation: Missing } query A { x } query B { y }",
      limits,
      &[(schema::UNDEFINED_ROOT_OPERATION_TYPE.as_str(), "Missing")],
    ),
    (
      "input In { x: i32 } type Query { bad: In other(x: i32): i32 } query Q { bad }",
      limits.with_max_field_arguments(0),
      &[(LIMIT, "other")],
    ),
    (
      "type Query { x: i32 } input In { x: i32 } union U<A, B> = A | B | Missing \
       fragment F on U<In, Query> { __typename }",
      limits,
      &[(schema::UNDEFINED_UNION_MEMBER.as_str(), "Missing")],
    ),
  ];
  for (text, limits, expected) in rows {
    assert_eq!(told(&alone(text, limits), &[text]), *expected, "{text}");
  }
  // By way of aliases, in a type argument and in a list too; and one that stands beside says
  // nothing.
  let types = "type Query { x: i32 } type Box<T> { v: T } type Near = Far type Far = Nope \
               type Wide = [Near] ";
  for (on, silent) in [
    ("Near", true),
    ("Wide", true),
    ("Box<Near>", true),
    ("HashMap<i32, Near>", true),
    ("HashMap<i32, Query>", false),
    ("HashMap<i32, Box<i32>>", false),
  ] {
    let text = format!("{types}fragment F on {on} {{ a }}");
    let condition = (COMPOSITE, on);
    let mut expected = vec![(UNDEFINED, "Nope")];
    expected.extend((!silent).then_some(condition));
    assert_eq!(told(&alone(&text, &limits), &[&text]), expected, "{text}");
  }
}

/// A name that is no type is, in a document, the validator's: its code for what a fragment is on,
/// and for what a variable is of. In a schema it keeps its own.
#[test]
fn a_name_that_is_no_type_has_the_code_of_its_place() {
  let (on, of) = (CONDITION, validation::VARIABLES_ARE_INPUT_TYPES.as_str());
  let text = "type Page<T> { x: T } type Query { x: Nope } query Q($a: Gone $b: [Page<Lost>!]) \
              { x @include(if: $a) @skip(if: $b) ... on Missing { x } ... on Page<Away> { x } } fragment F on None { x }";
  assert_eq!(
    told(&alone(text, &Limits::new()), &[text]),
    [
      (UNDEFINED, "Nope"),
      (of, "Gone"),
      (of, "Lost"),
      (on, "Missing"),
      (on, "Away"),
      (on, "None"),
    ]
  );
}

/// A `NonZero` of what is no integer is refused where it is written, and the field that is of it is
/// not.
#[test]
fn a_non_zero_of_an_object_is_refused_where_it_is_written() {
  let misuse = DiagnosticKind::NonZeroArgument.code().as_str();
  for selected in ["n", "n { id }", "ns"] {
    let text = format!(
      "type Product {{ id: i32 }} type Query {{ n: NonZero<Product> ns: [NonZero<Product>] }} \
       query Q {{ {selected} }}"
    );
    assert_eq!(
      told(&alone(&text, &Limits::new()), &[&text]),
      [(misuse, "NonZero<Product>"), (misuse, "NonZero<Product>")],
      "{selected}"
    );
  }
}

/// A help proposes nothing that the tier of the package has not.
#[test]
fn a_help_proposes_what_the_tier_has() {
  let text = "type Query { x: i32 } query Q { __typenam }";
  let near = Some("did you mean `__typename`?");
  for (tier, expected) in [(Tier::Core, None), (Tier::Alloc, near), (Tier::Std, near)] {
    assert_eq!(helped(&beside(text, tier, &[])), expected, "{tier:?}");
  }
  // An object of a package above it may need what is not there.
  let below: &[(&str, &str, &[&str])] = &[(
    "lib",
    "type A implements I { identity: i32 price: i32 } interface I { identity: i32 }",
    &[],
  )];
  let text = "type Query { i: ^::lib::I } query Q { i { price } }";
  let proposed = "`^::lib::A` has one: choose it in `... on ^::lib::A { .. }`";
  for (tier, expected) in [(Tier::Core, None), (Tier::Std, Some(proposed))] {
    let analysis = beside(text, tier, below);
    let help = analysis
      .diagnostics()
      .iter()
      .find(|report| report.code().as_str() == FIELD)
      .and_then(|report| report.help());
    assert_eq!(help, expected, "{tier:?}: {:#?}", analysis.diagnostics());
  }
}

/// Where a type stands is paid for when a message first says it, and no more after.
#[test]
fn a_long_path_is_found_once() {
  let text = |fields: &str| {
    let module = "m".repeat(640);
    format!(
      "type T {{ a: i32 }} mod {module} {{ union T = ~::T }} type Query {{ t: {module}::T }} \
       query Q {{ t {{ {fields} }} }}"
    )
  };
  let (one, two, three) = (
    steps(&text("a")),
    steps(&text("a a")),
    steps(&text("a a a")),
  );
  assert_eq!(two - one, three - two);
  // The package, the module of 640 bytes and the union, for each of two searches and the place.
  assert!(one > 2 * (two - one) + 3 + 10, "{one} and {two}");
}
