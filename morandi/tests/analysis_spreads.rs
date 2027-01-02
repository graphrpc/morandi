//! Spreads and inline fragments: which fragment a path names, and what is said where it names none;
//! where a fragment can stand, held against GraphQL's own validator over the schema that GraphQL
//! has of the same package; and the circles of fragments, over every package.
#![cfg(all(any(feature = "std", feature = "alloc"), feature = "analysis"))]

use morandi::{
  analysis::graphqlx::{
    Analysis, Def, Diagnostic, DiagnosticKind, Layout, Limits, Model, Namespace, Options, Package,
    PathRoot, Selection, SelectionKind, SourceFile, SourceId, Tier, analyze, schema, validation,
  },
  diagnostic::{Diagnose, Location},
};

const FIELD: &str = validation::FIELD_SELECTIONS.as_str();
const COMPOSITE: &str = validation::FRAGMENTS_ON_COMPOSITE_TYPES.as_str();
const TARGET: &str = validation::FRAGMENT_SPREAD_TARGET_DEFINED.as_str();
const CIRCLE: &str = validation::FRAGMENT_SPREADS_MUST_NOT_FORM_CYCLES.as_str();
const NEVER: &str = validation::FRAGMENT_SPREAD_IS_POSSIBLE.as_str();
const CONDITION: &str = validation::FRAGMENT_SPREAD_TYPE_EXISTENCE.as_str();
const ENTRY: &str = schema::UNDEFINED_IMPLEMENTS_INTERFACE.as_str();
const NO_INTERFACE: &str = schema::IMPLEMENTS_NON_INTERFACE.as_str();
const MEMBER: &str = schema::UNDEFINED_UNION_MEMBER.as_str();
const GENERIC: &str = DiagnosticKind::GenericExecutable.code().as_str();
const UNRESOLVED: &str = DiagnosticKind::UnresolvedPath.code().as_str();
const UNKNOWN_PACKAGE: &str = DiagnosticKind::UnknownPackage.code().as_str();
const TIER: &str = DiagnosticKind::Tier.code().as_str();
const LIMIT: &str = DiagnosticKind::ResourceLimit.code().as_str();

/// A schema whose interfaces and unions overlap.
const SHOP: &str = "\
type Query {\n\
  product: Product  customer: Customer  stock: Stock\n\
  node: Node  timed: Timed  owned: Owned  lonely: Lonely\n\
  hit: Hit  other: Other  mixed: Mixed\n\
  page: Page<Product>  slot: Slot<Product>\n\
}\n\
interface Node { id: id! }\n\
interface Timed { at: string! }\n\
interface Owned implements Node { id: id!  owner: Node! }\n\
interface Lonely { a: i32 }\n\
type Product implements Node & Timed & Owned { id: id!  at: string!  owner: Customer! }\n\
type Customer implements Node { id: id! }\n\
type Order implements Node & Timed { id: id!  at: string! }\n\
type Stock { count: i32! }\n\
type Page<T> { items: [T!]! }\n\
type Slot<T> implements Timed { at: string!  held: T }\n\
union Hit = Product | Stock\n\
union Other = Customer | Order\n\
union Mixed = Hit | Owned | i32\n";

fn analyze_files(layout: Layout, files: &[(&str, &str)], limits: &Limits) -> Analysis {
  let root: Package<&str> = Package::new("app", layout, Tier::Std).with_files(
    files
      .iter()
      .map(|&(path, text)| SourceFile::new(path, text)),
  );
  analyze(&root, &[], limits, &Options::new())
}

/// The analysis of `document` beside [`SHOP`], in one module.
fn shop(document: &str) -> Analysis {
  analyze_files(
    Layout::Flat,
    &[("shop.graphqlx", SHOP), ("z.graphqlx", document)],
    &Limits::new(),
  )
}

/// `at`, in `text`.
fn slice(text: &str, at: Location) -> &str {
  let span = at.span().expect("a place in the file");
  &text[span.start()..span.end()]
}

/// Each diagnostic's code, with what it points at in that one of `texts` which it stands in: the
/// texts of the analysis's supplied files, each of a length of its own.
fn reported<'t>(analysis: &Analysis, texts: &[&'t str]) -> Vec<(&'static str, &'t str)> {
  analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| {
      (
        report.code().as_str(),
        written(analysis, texts, report.primary()),
      )
    })
    .collect()
}

/// What stands at `at`, in the one of `texts` that has the length of its source.
fn written<'t>(analysis: &Analysis, texts: &[&'t str], at: Location) -> &'t str {
  let len = analysis.sources().source(SourceId::new(at.source())).len();
  let text = texts
    .iter()
    .find(|text| text.len() == len)
    .expect("a supplied file");
  slice(text, at)
}

/// The one report of `analysis`: its message, its label, each other label with what it points at in
/// `texts`, and its help.
fn said(analysis: &Analysis, texts: &[&str]) -> [String; 4] {
  let mut reports = analysis.diagnostics().iter();
  let (Some(report), None) = (reports.next(), reports.next()) else {
    panic!("one report: {:#?}", analysis.diagnostics());
  };
  let labels: Vec<String> = (0..report.labels())
    .filter_map(|index| report.label(index))
    .map(|label| {
      format!(
        "{}: {}",
        written(analysis, texts, label.location()),
        label.text()
      )
    })
    .collect();
  [
    report.to_string(),
    String::from(report.primary_label().unwrap_or_default()),
    labels.join("; "),
    String::from(report.help().unwrap_or_default()),
  ]
}

fn named<'a>(model: &'a Model, namespace: Namespace, name: &str) -> Def<'a> {
  let def = model
    .lookup(namespace, name)
    .unwrap_or_else(|| panic!("no `{name}`"));
  model.def(def)
}

/// The canonical name of each fragment that `def` spreads in its outermost braces.
fn spreads(model: &Model, def: Def<'_>) -> Vec<String> {
  def
    .selections()
    .filter_map(|selection: Selection<'_>| match selection.kind() {
      SelectionKind::Spread(fragment) => Some(fragment.map_or(String::from("?"), |fragment| {
        model.canonical_name(fragment).to_string()
      })),
      _ => None,
    })
    .collect()
}

/// A spread's path is resolved as a type's is, in the module that it is written in: a name of it,
/// one that a `use` brings, or a path; and the model has the fragment.
#[test]
fn a_spread_names_a_fragment() {
  let library = "type Thing { a: i32 } fragment Part on Thing { a } mod deep { \
                 fragment Low on ..::Thing { a } }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  let app = "use ^::lib::{Part} use ~::cards::{Card as Small} type Query { a: ^::lib::Thing } \
             fragment Own on ^::lib::Thing { a } \
             query Q { a { ...Own ...Part ...Small ...^::lib::deep::Low ...~::cards::Card } } \
             fragment All on ^::lib::Thing { ...Own ...Part ...Small ...^::lib::deep::Low \
             ...~::cards::Card } \
             mod cards { fragment Card on ^::lib::Thing { a ...~::Own } }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_dependencies(["lib"])
    .with_files([SourceFile::new("app.graphqlx", app)]);
  let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  assert_eq!(
    spreads(model, named(model, Namespace::Type, "^::app::All")),
    [
      "^::app::Own",
      "^::lib::Part",
      "^::app::cards::Card",
      "^::lib::deep::Low",
      "^::app::cards::Card"
    ]
  );
  assert_eq!(
    spreads(model, named(model, Namespace::Type, "^::app::cards::Card")),
    ["^::app::Own"]
  );
}

/// What names no fragment is refused at the path, and nothing more is said of the spread.
#[test]
fn what_names_no_fragment_is_refused() {
  for (document, expected) in [
    ("query Q { product { ...Nope } }", &[(TARGET, "Nope")][..]),
    ("query Q { product { ...Product } }", &[(TARGET, "Product")]),
    ("query Q { product { ...id } }", &[(TARGET, "id")]),
    (
      "query Q { product { ...~::Nope } }",
      &[(UNRESOLVED, "Nope")],
    ),
    (
      "query Q { product { ...^::nope::Card } }",
      &[(UNKNOWN_PACKAGE, "nope")],
    ),
    (
      "query Q { product { ...Card<Stock> } } fragment Card on Product { id }",
      &[(GENERIC, "<Stock>")],
    ),
    // The fragment's own mistake is said at the fragment.
    (
      "query Q { product { ...Card ...Leaf } } fragment Card on Nope { a } fragment Leaf on id { a }",
      &[(CONDITION, "Nope"), (COMPOSITE, "id")],
    ),
    (
      "query Q { product { ...Card } } fragment Card on Customer { nope }",
      &[(NEVER, "Card"), (FIELD, "nope")],
    ),
  ] {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, &[document]), expected, "{document}");
  }
}

/// Something can be chosen from what a fragment is on, whether anything spreads it or not; and
/// where nothing can, that is said once, at the type, however often the fragment is spread.
#[test]
fn a_fragment_is_on_a_type_with_fields_or_members() {
  let more = " enum Colour { RED } input Find { a: i32 } scalar Money type Products = [Product!]";
  for on in [
    "i32",
    "string",
    "id",
    "Colour",
    "Find",
    "Money",
    "Products",
    "HashMap<string, Product!>",
    "HashSet<i32!>",
  ] {
    let fragment = format!("fragment F on {on} {{ __typename }}{more}");
    for around in [
      "",
      " fragment G on Product { ...F }",
      " query Q { product { ...F } customer { ...F ... { ...F } } }",
    ] {
      let document = format!("{fragment}{around}");
      let analysis = shop(&document);
      assert_eq!(
        reported(&analysis, &[document.as_str()]),
        [(COMPOSITE, on)],
        "{document}"
      );
    }
  }
  for on in ["Product", "Node", "Hit", "Page<Product>"] {
    let document = format!("fragment F on {on} {{ __typename }}");
    let analysis = shop(&document);
    assert!(
      analysis.is_ok(),
      "{document}: {:#?}",
      analysis.diagnostics()
    );
  }
}

/// A name that stands elsewhere is answered with its path, and one that is nearly there with the
/// nearest of its kind: a fragment for a spread, and a type behind `on`.
#[test]
fn the_help_says_where_a_name_is() {
  let cards = "fragment ProductCard on ~::Product { id }";
  for (document, message, help) in [
    (
      "query Q { product { ...ProductCard } }",
      "no fragment named `ProductCard` is in scope here",
      "`~::cards::ProductCard` is one: write that, or `use ~::cards::{ProductCard}` in this module",
    ),
    (
      "fragment F on Product { id }",
      "no type named `Product` is in scope here",
      "`~::Product` is one: write that, or `use ~::{Product}` in this module",
    ),
    // A module in a file has a scope of its own.
    (
      "use ~::{Product} mod inner { fragment F on Product { id } }",
      "no type named `Product` is in scope here",
      "`~::Product` is one: write that, or `use ~::{Product}` in this module",
    ),
    // A type of the name is no fragment.
    (
      "query Q { product { ...Product } }",
      "no fragment named `Product` is in scope here",
      "declare it, or bring it into scope with a `use` item",
    ),
    // The nearest of its kind, though a type is nearer.
    (
      "query Q { product { ...Produkt } } fragment Produce on ~::Product { id } type Product { a: i32 }",
      "no fragment named `Produkt` is in scope here",
      "did you mean `Produce`? declare it, or bring it into scope with a `use` item",
    ),
  ] {
    let analysis = analyze_files(
      Layout::Directory,
      &[
        ("shop.graphqlx", SHOP),
        ("cards/card.graphqlx", cards),
        ("queries/q.graphqlx", document),
      ],
      &Limits::new(),
    );
    let [found, _, _, found_help] = said(&analysis, &[SHOP, cards, document]);
    assert_eq!(found, message, "{document}");
    assert_eq!(found_help, help, "{document}");
  }
  // A name that means something else there, or two things, is no help: the path is.
  let types = "type Query { x: i32 } mod cards { fragment Card on ~::Query { x } } \
               mod others { fragment Card on ~::Query { x } } ";
  for (more, help) in [
    ("use ~::cards::*", "`Card`"),
    ("type Card { x: i32 } use ~::cards::*", "`~::cards::Card`"),
    ("use ~::cards::* use ~::others::*", "`~::cards::Card`"),
    (
      "type Card { x: i32 } fragment Cart on Query { x } use ~::cards::*",
      "`~::cards::Card`",
    ),
  ] {
    let text = format!("{types}{more} query Q {{ ...Cadr }}");
    let analysis = analyze_files(Layout::Flat, &[("a.graphqlx", &text)], &Limits::new());
    let [_, _, _, found] = said(&analysis, &[&text]);
    let expected =
      format!("did you mean {help}? declare it, or bring it into scope with a `use` item");
    assert_eq!(found, expected, "{text}");
  }
  // A path that is too long to be read is not written.
  let far = format!("{}/card.graphqlx", "n".repeat(130));
  let document = "query Q { product { ...ProductCard } }";
  let analysis = analyze_files(
    Layout::Directory,
    &[
      ("shop.graphqlx", SHOP),
      (&far, cards),
      ("queries/q.graphqlx", document),
    ],
    &Limits::new(),
  );
  let [_, _, _, help] = said(&analysis, &[SHOP, cards, document]);
  assert_eq!(
    help,
    "another module declares it: bring it into scope with a `use` item"
  );
  // In a package beside, by the path that the package writes, and none that it may not reach.
  let library = "type Thing { a: i32 } mod parts { fragment Part on ..::Thing { a } }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  let app = "type Query { a: ^::lib::Thing } query Q { a { ...Part } }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_dependencies(["lib"])
    .with_files([SourceFile::new("app.graphqlx", app)]);
  let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
  let [_, label, _, help] = said(&analysis, &[app, library]);
  assert_eq!(label, "undefined fragment");
  assert_eq!(
    help,
    "`^::lib::parts::Part` is one: write that, or `use ^::lib::parts::{Part}` in this module"
  );
}

/// A help names what may stand there alone: no type for a module, no type of what is given for a
/// condition, wherever it is declared.
#[test]
fn a_help_names_nothing_of_another_kind() {
  let none = "declare it, or bring it into scope with a `use` item";
  for (text, help) in [
    ("type Query { x: i32 } query Q { ...Queri::Card }", none),
    (
      "type Query { x: i32 } mod cards { fragment Card on ~::Query { x } } \
       query Q { ...card::Card }",
      "did you mean `cards`? declare it, or bring it into scope with a `use` item",
    ),
    (
      "type Query { x: i32 } mod given { input Card { x: i32 } } query Q { ... on Card { x } }",
      none,
    ),
    (
      "type Query { x: i32 } mod answered { type Card { x: i32 } } query Q { ... on Card { x } }",
      "`~::answered::Card` is one: write that, or `use ~::answered::{Card}` in this module",
    ),
  ] {
    let analysis = analyze_files(Layout::Flat, &[("a.graphqlx", text)], &Limits::new());
    let [_, _, _, found] = said(&analysis, &[text]);
    assert_eq!(found, help, "{text}");
  }
}

/// A directive is suggested by its name, whatever the type parameters beside it are called.
#[test]
fn a_directives_suggestion_asks_no_type_parameter() {
  let text = "directive @warm on FIELD_DEFINITION type Query { x: i32 } \
              type Wide<warm> { value: warm @warn }";
  let analysis = analyze_files(Layout::Flat, &[("a.graphqlx", text)], &Limits::new());
  let [_, _, _, found] = said(&analysis, &[text]);
  assert!(found.starts_with("did you mean `@warm`?"), "{found}");
}

/// The fields of the query root of [`SHOP`], each with the type of its value.
#[cfg(feature = "validator")]
const PLACES: &[(&str, &str)] = &[
  ("product", "Product"),
  ("customer", "Customer"),
  ("stock", "Stock"),
  ("node", "Node"),
  ("timed", "Timed"),
  ("owned", "Owned"),
  ("lonely", "Lonely"),
  ("hit", "Hit"),
  ("other", "Other"),
  ("mixed", "Mixed"),
];

/// Where a fragment can stand is what GraphQL's validator says of it: for every pair of a place and
/// a type, as an inline fragment and as a spread.
#[cfg(feature = "validator")]
#[test]
fn a_fragment_stands_where_graphql_lets_it() {
  use morandi::{
    analysis::graphqlx::Lowering,
    parser::graphql::syntactic::{self, executable_document},
    validator::{Budget, Collect, Scratch, validate_executable},
  };

  // `i32` and the union that holds it are no types of GraphQL's: the pairs that name it are told
  // below.
  let sdl = SHOP.replace("  mixed: Mixed", "").replace(" | i32\n", "\n");
  let plain = analyze_files(
    Layout::Flat,
    &[("shop.graphqlx", sdl.as_str())],
    &Limits::new(),
  );
  assert!(plain.is_ok(), "{:#?}", plain.diagnostics());
  let lowered = Lowering::new().lower(&plain).expect("it is GraphQL");
  let schema = lowered.schema().expect("GraphQL accepts it");
  let mut taken = 0;
  let places = PLACES.iter().filter(|(_, ty)| *ty != "Mixed");
  for (field, place) in places.clone() {
    for (_, on) in places.clone().chain(&[("", "Order")]) {
      for document in [
        format!("query Q {{ {field} {{ __typename ... on {on} {{ __typename }} }} }}"),
        format!("query Q {{ {field} {{ __typename ...F }} }} fragment F on {on} {{ __typename }}"),
      ] {
        let parsed = syntactic::parse(executable_document, document.as_str()).expect("it parses");
        let mut found = Vec::new();
        let answer = validate_executable(
          &schema,
          &parsed,
          &mut Scratch::new(),
          &Budget::default(),
          &mut Collect::new(&mut found),
        );
        let theirs: Vec<&str> = found.iter().map(|one| one.rule().code().as_str()).collect();
        let analysis = shop(&document);
        let ours: Vec<&str> = analysis
          .diagnostics()
          .iter()
          .map(|report: &Diagnostic| report.code().as_str())
          .collect();
        assert_eq!(ours, theirs, "{on} in {place}: {document}");
        taken += usize::from(answer.is_ok());
      }
    }
  }
  // Both answers are many.
  assert_eq!(taken, 2 * 42);
}

/// A union's objects are its flattened members' and those of the interfaces among them; a generic
/// object is of an interface once for each instantiation that the program writes; and a type that
/// no object is of still is itself.
#[test]
fn which_objects_a_type_is_of() {
  for (document, expected) in [
    (
      "query Q { mixed { ... on Stock { count } ... on Product { id } } }",
      &[][..],
    ),
    (
      "query Q { mixed { ... on Owned { id } ... on Hit { __typename } } }",
      &[],
    ),
    (
      "query Q { mixed { ... on Node { id } ... on Timed { at } } }",
      &[],
    ),
    // What stands in the braces is not judged.
    (
      "query Q { mixed { ... on Customer { nope } } }",
      &[(NEVER, "Customer")],
    ),
    // `Product` is of the union by one of its interfaces alone, and is `Timed` too.
    (
      "union Some = Owned | Stock extend type Query { some: Some } \
       query Q { some { ... on Product { id } ... on Timed { at } } }",
      &[],
    ),
    ("query Q { lonely { ... on Lonely { a } } }", &[]),
    (
      "query Q { lonely { ... on Node { id } } }",
      &[(NEVER, "Node")],
    ),
    // `Slot<Product>` is written, and is `Timed`.
    (
      "query Q { timed { ... on Slot<Product> { held { id } } } }",
      &[],
    ),
    (
      "query Q { slot { ... on Timed { at } ... on Slot<Product> { at } } }",
      &[],
    ),
    (
      "query Q { slot { ... on Slot<Stock> { at } } }",
      &[(NEVER, "Slot<Stock>")],
    ),
    (
      "query Q { node { ... on Slot<Product> { at } } }",
      &[(NEVER, "Slot<Product>")],
    ),
    (
      "query Q { page { ... on Page<Product> { items { id } } } }",
      &[],
    ),
    (
      "fragment F on Page<Stock> { items { count } } query Q { page { ...F } }",
      &[(NEVER, "F")],
    ),
  ] {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, &[document]), expected, "{document}");
  }
}

/// `Page` reads its parameter as `T!` alone, so GraphQL has one type for both of its spellings, and a
/// fragment on either stands where the other does. `Slot` reads its own as it is, and has two.
#[test]
fn two_spellings_of_one_type_are_one() {
  let sub = "interface Sub<T> { items: [T!]! } type Of<T> implements Sub<T> { items: [T!]! } ";
  let by = "interface Sub<T> { items: [T!]! } interface By<T> { by: T } \
            type Of<T> implements Sub<T> & By<T> { items: [T!]! by: T } ";
  let writes = |argument: &str| {
    let held = argument.trim_end_matches('!');
    format!(
      "interface Sub<T> {{ items: [T!]! }} interface By<T> {{ by: T }} \
       type Of<T> implements Sub<{argument}> & By<T> {{ items: [{held}!]! by: T }} "
    )
  };
  let bound = |asked: &str| {
    format!(
      "{sub} interface Held<T> {{ held: T }} interface Some {{ n: i32 }} \
       type Both<T> implements Held<T> & Some where T: {asked} {{ held: T n: i32 }} "
    )
  };
  for (schema, place, there, meet) in [
    (String::new(), "Page<Product>", "Page<Product!>", true),
    (String::new(), "Slot<Product>", "Slot<Product!>", false),
    (
      String::new(),
      "Slot<Page<Product>>",
      "Slot<Page<Product!>>",
      true,
    ),
    (
      String::new(),
      "Page<Page<Product>>",
      "Page<Page<Product!>!>",
      true,
    ),
    (
      String::new(),
      "Page<Slot<Product>>",
      "Page<Slot<Product!>!>",
      false,
    ),
    (String::new(), "Page<[Product!]>", "Page<[Product!]!>", true),
    (String::new(), "Page<[Product!]>", "Page<[Product]>", false),
    (String::new(), "Page<Product>", "Page<Stock!>", false),
    // By an interface.
    (String::from(sub), "Sub<Product>", "Sub<Product!>", true),
    (String::from(sub), "Sub<Product>", "Of<Product!>", true),
    // One that the program does not have, by the arguments that would make it.
    (String::from(by), "Sub<Product>", "By<Product!>", true),
    (
      String::from(by),
      "Sub<Page<Product>>",
      "By<Page<Product!>>",
      true,
    ),
    (String::from(by), "Sub<Product>", "By<Stock!>", false),
    // What a generic definition writes has a `!` that says nothing too.
    (
      writes("Page<T!>"),
      "Sub<Page<Product>>",
      "By<Product>",
      true,
    ),
    (
      writes("Slot<T!>"),
      "Sub<Slot<Product>>",
      "By<Product>",
      false,
    ),
    (writes("[T]!"), "Sub<[Product]>", "By<Product>", true),
    (
      writes("Slot<[T]!>"),
      "Sub<Slot<[Product]>>",
      "By<Product>",
      false,
    ),
    // And by what its bounds say of them.
    (bound("Sub<Product>"), "Held<Of<Product>>", "Some", true),
    (bound("Sub<Product!>"), "Held<Of<Product>>", "Some", true),
    (bound("Sub<Product>"), "Held<Of<Product!>!>", "Some", true),
    (bound("Sub<Stock!>"), "Held<Of<Product>>", "Some", false),
    (bound("Held<Product!>"), "Held<Of<Product>>", "Some", false),
    // By a union.
    (
      String::from("union Any = Page<Product!> | Stock "),
      "Any",
      "Page<Product>",
      true,
    ),
    (
      String::from("union Any = Slot<Product!> | Stock "),
      "Any",
      "Slot<Product>",
      false,
    ),
    (
      format!("{sub} union Any = Sub<Product!> | Stock "),
      "Any",
      "Of<Product>",
      true,
    ),
    (
      format!("{by} union Any = Sub<Page<Product!>> | Stock "),
      "Any",
      "By<Page<Product>>",
      true,
    ),
    // By a member that the program has in a document alone.
    (
      format!("{sub} union Any<T> = Of<T> | Stock "),
      "Sub<Product!>",
      "Any<Product>",
      true,
    ),
  ] {
    for (place, there) in [(place, there), (there, place)] {
      let document = format!(
        "{schema} extend type Query {{ at: {place} }} \
         query Q {{ at {{ ... on {there} {{ __typename }} }} }}"
      );
      let analysis = shop(&document);
      let expected = if meet { vec![] } else { vec![(NEVER, there)] };
      assert_eq!(
        reported(&analysis, &[document.as_str()]),
        expected,
        "{document}"
      );
    }
  }
}

/// The objects that have a field are asked of the one type too, whichever way a place spells it.
#[test]
fn a_help_names_the_objects_of_either_spelling() {
  for place in ["Sub<Product>", "Sub<Product!>"] {
    let document = format!(
      "interface Sub<T> {{ items: [T!]! }} \
       type Fixed implements Sub<Product!> {{ items: [Product!]! more: i32 }} \
       extend type Query {{ at: {place} }} query Q {{ at {{ more }} }}"
    );
    let analysis = shop(&document);
    let helps: Vec<String> = analysis
      .diagnostics()
      .iter()
      .map(|report: &Diagnostic| report.help().unwrap_or_default().to_string())
      .collect();
    assert_eq!(
      helps,
      ["`Fixed` has one: choose it in `... on Fixed { .. }`"],
      "{document}"
    );
  }
}

/// An object is never another one, and never of an interface that an extension gives it which the
/// orphan rule refuses; and what such an extension adds to a union says nothing of it.
#[test]
fn what_is_never_of_a_type() {
  let document = "type A { a: i32 } type B { b: i32 } type Query { item: A } \
                  query Q { item { ... on B { b } } }";
  let analysis = analyze_files(Layout::Flat, &[("a.graphqlx", document)], &Limits::new());
  assert_eq!(reported(&analysis, &[document]), [(NEVER, "B")]);

  let library = "interface I { a: i32 } type P { a: i32 } type R implements I { a: i32 } \
                 union U = R fragment F on P { ... on I { a } } fragment G on U { ... on P { a } }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  for extension in [
    "",
    "extend type ^::lib::P implements ^::lib::I",
    "extend union ^::lib::U = ^::lib::P",
    "extend union ^::lib::U = Nothing",
  ] {
    let text = format!("type Query {{ a: i32 }} {extension}");
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_dependencies(["lib"])
      .with_files([SourceFile::new("app.graphqlx", text.as_str())]);
    let analysis = analyze(
      &root,
      core::slice::from_ref(&dependency),
      &Limits::new(),
      &Options::new(),
    );
    let mut found = reported(&analysis, &[library, &text]);
    found.retain(|&(code, _)| code == NEVER);
    assert_eq!(found, [(NEVER, "I"), (NEVER, "P")], "{extension}");
  }
}

/// An instantiation that the program does not write is reached through the arguments of another:
/// what it is of is known where it stands, and nothing is refused where it could stand.
#[test]
fn an_instantiation_that_nobody_writes_is_an_object_too() {
  let schema = "type Query { holder: Holder<Thing>  a: A  b: B  c: C } \
                type Thing { x: i32 } \
                type Holder<T> { slot: Slot<T>! } \
                interface A { x: i32 } interface B { y: i32 } interface C { z: i32 } \
                type Slot<T> implements A & B { x: i32  y: i32  held: T }";
  for (document, expected) in [
    (
      "query Q { holder { slot { ... on A { x } held { x } } } }",
      &[][..],
    ),
    (
      "query Q { holder { slot { ... on C { z } } } }",
      &[(NEVER, "C")],
    ),
    // Some `Slot` is of both, though none is written.
    ("query Q { a { ... on B { y } } }", &[]),
    ("query Q { a { ... on C { z } } }", &[(NEVER, "C")]),
  ] {
    let analysis = analyze_files(
      Layout::Flat,
      &[("schema.graphqlx", schema), ("z.graphqlx", document)],
      &Limits::new(),
    );
    assert_eq!(reported(&analysis, &[document]), expected, "{document}");
  }
}

/// What the bounds of an object's type parameters rule out is no type argument of it, and so makes it
/// of no interface: no fragment stands for an object that nobody can write.
#[test]
fn a_bound_says_which_objects_there_could_be() {
  for (here, there, object, meet) in [
    (
      "I<[i32]>",
      "J",
      "Both<T> implements I<T> & J where T: MapKey",
      false,
    ),
    (
      "I<string>",
      "J",
      "Both<T> implements I<T> & J where T: MapKey",
      true,
    ),
    (
      "I<Tea>",
      "J",
      "Both<T> implements I<T> & J where T: MapKey",
      false,
    ),
    (
      "I<Tea>",
      "J",
      "Both<T> implements I<T> & J where T: Named",
      true,
    ),
    (
      "I<Mug>",
      "J",
      "Both<T> implements I<T> & J where T: Named",
      false,
    ),
    ("I<Mug>", "J", "Both<T> implements I<T> & J", true),
    // Each of several, of each parameter.
    (
      "I<Tea>",
      "J",
      "Both<T> implements I<T> & J where T: Named & MapKey",
      false,
    ),
    // What the other interface says of the argument is asked too.
    (
      "J",
      "I<Mug>",
      "Both<T> implements J & I<T> where T: Named",
      false,
    ),
    // A bound that names the parameter reads under the argument.
    (
      "I<Tea>",
      "J",
      "Both<T> implements I<T> & J where T: Like<T>",
      true,
    ),
    (
      "I<Mug>",
      "J",
      "Both<T> implements I<T> & J where T: Like<T>",
      false,
    ),
    (
      "I<Like<Tea>>",
      "J",
      "Both<T> implements I<T> & J where T: Like<Tea>",
      true,
    ),
    // One that the interfaces leave open is what the bound of another says, and has bounds too.
    (
      "I<Tea>",
      "J",
      "Both<T, U> implements I<T> & J where T: Like<U>, U: MapKey",
      false,
    ),
    (
      "I<Tea>",
      "J",
      "Both<T, U> implements I<T> & J where T: Like<U>, U: Named",
      true,
    ),
    (
      "I<Mug>",
      "J",
      "Both<T, U> implements I<T> & J where T: Like<U>",
      false,
    ),
    (
      "I<Mug>",
      "J",
      "Both<T, U> implements I<T> & J where U: MapKey",
      true,
    ),
  ] {
    let fields = if object.contains("U>") {
      "held: T! id: i32 other: U"
    } else {
      "held: T! id: i32"
    };
    let schema = format!(
      "type Query {{ at: {here} }} interface I<T> {{ held: T }} interface J {{ id: i32 }} \
       interface Named {{ name: string }} interface Like<T> {{ like: T }} \
       type Tea implements Named & Like<Tea> {{ name: string like: Tea }} type Mug {{ y: i32 }} \
       type {object} {{ {fields} }}"
    );
    let document = format!("query Q {{ at {{ ... on {there} {{ __typename }} }} }}");
    let files = [
      ("schema.graphqlx", schema.as_str()),
      ("z.graphqlx", document.as_str()),
    ];
    let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
    let expected = if meet { vec![] } else { vec![(NEVER, there)] };
    assert_eq!(
      reported(&analysis, &[document.as_str()]),
      expected,
      "{here}, {object}"
    );
  }
}

/// All bounds of an object are held against one set of type arguments, in whichever order they stand:
/// what one says of a parameter holds for the others, and where it can be more than one argument
/// each is tried.
#[test]
fn the_bounds_of_an_object_hold_together() {
  for (here, there, bounds, meet) in [
    ("Left<A>", "Right<A>", &["X: Tag<Z>", "Y: Tag<Z>"][..], true),
    ("Left<A>", "Right<B>", &["X: Tag<Z>", "Y: Tag<Z>"], false),
    // `C` is tagged twice, and one of the two is what `B` is tagged with.
    ("Left<C>", "Right<B>", &["X: Tag<Z>", "Y: Tag<Z>"], true),
    ("Left<C>", "Right<D>", &["X: Tag<Z>", "Y: Tag<Z>"], false),
    // What a bound says of a parameter is asked of that one's own bounds.
    ("Left<E>", "Right<A>", &["X: Tag<Z>", "Z: Named"], true),
    ("Left<A>", "Right<A>", &["X: Tag<Z>", "Z: Named"], false),
    (
      "Left<E>",
      "Right<A>",
      &["X: Tag<Z>", "Z: Tag<W>", "Y: Tag<W>"],
      true,
    ),
    (
      "Left<E>",
      "Right<B>",
      &["X: Tag<Z>", "Z: Tag<W>", "Y: Tag<W>"],
      false,
    ),
    // One that nothing says anything of may be whatever fits.
    ("Left<A>", "Right<B>", &["Z: Tag<W>"], true),
  ] {
    let orders = match *bounds {
      [one, other] => vec![vec![one, other], vec![other, one]],
      [one, two, three] => vec![
        vec![one, two, three],
        vec![one, three, two],
        vec![two, one, three],
        vec![two, three, one],
        vec![three, one, two],
        vec![three, two, one],
      ],
      _ => vec![bounds.to_vec()],
    };
    for bounds in orders {
      let schema = format!(
        "interface Tag<T> {{ tag: T }} interface Left<T> {{ left: T }} \
         interface Right<T> {{ right: T }} interface Named {{ name: string }} \
         type A implements Tag<i32> {{ tag: i32 }} type B implements Tag<bool> {{ tag: bool }} \
         type C implements Tag<i32> & Tag<bool> {{ tag: i32 }} \
         type D implements Tag<string> {{ tag: string }} type E implements Tag<N> {{ tag: N }} \
         type N implements Named & Tag<i32> {{ name: string tag: i32 }} \
         type Both<X, Y, Z, W> implements Left<X> & Right<Y> where {} \
         {{ left: X right: Y extra: Z more: W }} type Query {{ item: {here} }}",
        bounds.join(", ")
      );
      let document = format!("query Q {{ item {{ ... on {there} {{ __typename }} }} }}");
      let files = [
        ("schema.graphqlx", schema.as_str()),
        ("z.graphqlx", document.as_str()),
      ];
      let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
      let reports = analysis.diagnostics().iter();
      let never = reports
        .filter(|report: &&Diagnostic| report.code().as_str() == NEVER)
        .count();
      assert_eq!(never, usize::from(!meet), "{here}, {there}, {bounds:?}");
    }
  }
}

/// Two interfaces under type arguments share an object when one set of arguments gives it both: one
/// written `T` is of the argument as it is, its `!` with it, and one written `T!` of either.
#[test]
fn the_null_of_an_argument_tells_two_types_apart() {
  for (implements, there, meet) in [
    ("Held<T> & Kept<T>", "Kept<Tea!>", true),
    ("Held<T> & Kept<T>", "Kept<Tea>", false),
    // `T!` is `Tea!` under either argument.
    ("Held<T!> & Kept<T>", "Kept<Tea!>", true),
    ("Held<T!> & Kept<T>", "Kept<Tea>", true),
    ("Held<T!> & Kept<T!>", "Kept<Tea!>", true),
    ("Held<T!> & Kept<T!>", "Kept<Tea>", false),
  ] {
    let here = "Held<Tea!>";
    for (here, there) in [(here, there), (there, here)] {
      let schema = format!(
        "type Query {{ at: {here} }} type Tea {{ x: i32 }} \
         interface Held<T> {{ held: T }} interface Kept<T> {{ kept: T }} \
         type Both<T> implements {implements} {{ held: T!  kept: T! }}"
      );
      let document = format!("query Q {{ at {{ ... on {there} {{ __typename }} }} }}");
      let analysis = analyze_files(
        Layout::Flat,
        &[
          ("schema.graphqlx", schema.as_str()),
          ("z.graphqlx", document.as_str()),
        ],
        &Limits::new(),
      );
      let expected = if meet { vec![] } else { vec![(NEVER, there)] };
      assert_eq!(
        reported(&analysis, &[document.as_str()]),
        expected,
        "{implements}: {document}"
      );
    }
  }
}

/// Where a type is not whole, since an entry or a member of it names nothing, no fragment is said
/// to be impossible: the one mistake is said where it stands.
#[test]
fn what_is_not_known_of_a_type_is_not_judged() {
  let schema = "type Query { node: Node  hit: Hit  both: Both  any: Any } \
                interface Node { id: i32 } interface Named { name: string } \
                type Tea { x: i32 } type Mug implements Node { id: i32 } \
                union Hit = Tea | Mug union Both = Hit union Any = Mug | Named";
  let found = |document: &str, (from, to): (&str, &str)| -> Vec<&'static str> {
    let changed = schema.replacen(from, to, 1);
    let files = [
      ("schema.graphqlx", changed.as_str()),
      ("z.graphqlx", document),
    ];
    let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
    let mut codes: Vec<&'static str> = analysis
      .diagnostics()
      .iter()
      .map(|report: &Diagnostic| report.code().as_str())
      .collect();
    codes.sort_unstable();
    codes
  };
  let entry = ("type Tea", "type Tea implements Nod");
  let member = ("Tea | Mug", "Tea | Mug | Nop");
  for (document, change, code) in [
    // An object that may be of any interface, alone, and among those of two.
    ("query Q { node { ... on Tea { x } } }", entry, ENTRY),
    ("query Q { any { ... on Tea { x } } }", entry, ENTRY),
    (
      "query Q { node { ... on Tea { x } } }",
      ("type Tea", "type Tea implements Mug"),
      NO_INTERFACE,
    ),
    // An object that is of one of two interfaces already, and may be of the other.
    (
      "query Q { node { ... on Named { name } } }",
      ("implements Node", "implements Node & Nam"),
      ENTRY,
    ),
    (
      "query Q { node { ... on Named { name } } }",
      (
        "type Tea",
        "type Pot<T> implements Nam & Node { id: i32 x: T } type Tea",
      ),
      ENTRY,
    ),
    (
      "query Q { hit { ... on Named { name } } }",
      ("implements Node", "implements Node & Nam"),
      ENTRY,
    ),
    // A union, and one that has it for a member.
    ("query Q { hit { ... on Named { name } } }", member, MEMBER),
    ("query Q { both { ... on Named { name } } }", member, MEMBER),
  ] {
    assert_eq!(found(document, ("", "")), [NEVER], "{document}");
    assert_eq!(found(document, change), [code], "{document}: {change:?}");
  }
  // By way of an alias too.
  let text = "type Broken = Missing interface I { x: i32 } type Query implements Broken { x: i32 } \
              query Q { ... on I { x } }";
  let analysis = analyze_files(Layout::Flat, &[("a.graphqlx", text)], &Limits::new());
  assert_eq!(
    reported(&analysis, &[text]),
    [(schema::UNDEFINED_TYPE.as_str(), "Missing")]
  );
  // A union on a circle has no member that anybody knows.
  let circle = found(
    "query Q { hit { ... on Named { name } } }",
    ("Tea | Mug", "Both"),
  );
  assert!(!circle.is_empty() && !circle.contains(&NEVER), "{circle:?}");
  // Where nothing turns on what an object implements, that it is not known changes nothing: neither
  // where no interface is asked for, nor where the object is of neither of the two.
  let pots = "union Two = Pot type Pot implements Nod { z: i32 } type Tea";
  let open = "type Pot<T> implements Nod { z: T } type Tea";
  for (document, change) in [
    ("query Q { hit { ... on Pot { z } } }", pots),
    ("query Q { hit { ... on Two { __typename } } }", pots),
    ("query Q { hit { ... on Named { name } } }", pots),
    ("query Q { node { ... on Named { name } } }", pots),
    ("query Q { node { ... on Named { name } } }", open),
  ] {
    let mut expected = [ENTRY, NEVER];
    expected.sort_unstable();
    assert_eq!(
      found(document, ("type Tea", change)),
      expected,
      "{document}: {change}"
    );
  }
}

/// An object is of the interfaces that it writes as they read under its own type arguments, and of
/// no other instantiation of them.
#[test]
fn an_object_is_of_its_interfaces_under_its_arguments() {
  let schema = "type Query { tea: Listing<Tea>  mug: Page<Mug>  cup: Listing<Cup>  any: Any } \
                type Tea { x: i32 } type Mug { y: i32 } type Cup { z: i32 } \
                interface Listing<T> { first: T } interface Paged { next: string } \
                interface Keyed<K, V> { key: K  value: V } \
                type Page<T> implements Listing<T> & Paged { \
                  first: T  next: string  of: Page<Tea>  by: Pair<Tea> \
                } \
                type Pair<T> implements Keyed<T, [T]> { key: T  value: [T] } \
                type Teas implements Listing<Tea> { first: Tea } \
                union Any = Keyed<Tea, [Tea]> | Keyed<Tea, [Mug]>";
  for (document, expected) in [
    (
      "query Q { tea { ... on Page<Tea> { next } ... on Teas { first { x } } } }",
      &[][..],
    ),
    (
      "query Q { tea { ... on Page<Mug> { next } } }",
      &[(NEVER, "Page<Mug>")],
    ),
    (
      "query Q { mug { ... on Listing<Mug> { first { y } } } }",
      &[],
    ),
    (
      "query Q { mug { ... on Listing<Tea> { first { x } } } }",
      &[(NEVER, "Listing<Tea>")],
    ),
    (
      "query Q { mug { ... on Teas { first { x } } } }",
      &[(NEVER, "Teas")],
    ),
    // `Page<Cup>` is not written, and nothing keeps one from being there: it is `Paged`, and no
    // `Listing<Mug>`.
    ("query Q { cup { ... on Paged { next } } }", &[]),
    (
      "query Q { cup { ... on Listing<Mug> { first { y } } } }",
      &[(NEVER, "Listing<Mug>")],
    ),
    // Both arguments are of the one parameter.
    (
      "query Q { any { ... on Keyed<Tea, [Tea]> { key { x } } } }",
      &[],
    ),
    (
      "query Q { any { ... on Keyed<Mug, [Mug]> { key { y } } } }",
      &[(NEVER, "Keyed<Mug, [Mug]>")],
    ),
  ] {
    let analysis = analyze_files(
      Layout::Flat,
      &[("schema.graphqlx", schema), ("z.graphqlx", document)],
      &Limits::new(),
    );
    assert_eq!(reported(&analysis, &[document]), expected, "{document}");
  }
}

/// What is said where a fragment never applies.
#[test]
fn what_is_said_of_a_fragment_that_never_applies() {
  for (document, expected) in [
    (
      "query Q { product { ... on Customer { id } } }",
      [
        "a `Product` is never a `Customer`, so this chooses nothing",
        "no value here is of this type",
        "",
        "choose from `Product` here, or stand it where a `Customer` can be",
      ],
    ),
    (
      "query Q { owned { ... on Other { __typename } } }",
      [
        "no type is both a `Owned` and a `Other`, so this chooses nothing",
        "no value here is of this type",
        "",
        "choose from `Owned` here, or stand it where a `Other` can be",
      ],
    ),
    (
      "query Q { page { ...Card } } fragment Card on Product { id }",
      [
        "`Card` is on `Product`, and a `Page<Product>` is never a `Product`",
        "no value here is of this type",
        "Product: the fragment is on this type",
        "choose from `Page<Product>` here, or stand it where a `Product` can be",
      ],
    ),
  ] {
    let analysis = shop(document);
    assert_eq!(said(&analysis, &[document]), expected, "{document}");
  }
}

/// Where the `!` of a type argument alone keeps a fragment from standing that is said, and the help
/// says how to write the one that stands.
#[test]
fn what_is_said_of_two_spellings_of_a_type() {
  let schema = "type Query { page: Page<Tea!>  listing: Listing<Tea!>  kept: Kept<Tea>  any: Any } \
                type Tea { x: i32 } type Mug { y: i32 } \
                interface Listing<T> { items: [T] } interface Kept<T> { items: [T] } \
                type Page<T> implements Listing<T> & Kept<T> { items: [T] } \
                union Any = Page<Tea!> | Mug union Other = Page<Tea> | Tea";
  let apart = "the `!` of a type argument alone tells them apart";
  let label = "another `!` in a type argument";
  for (document, message, labels, help) in [
    (
      "query Q { page { ... on Page<Tea> { items { x } } } }",
      "a `Page<Tea!>` is never a `Page<Tea>`",
      "",
      "write `Page<Tea!>`",
    ),
    (
      "fragment F on Page<Tea> { items { x } } query Q { page { ...F } }",
      "`F` is on `Page<Tea>`, and a `Page<Tea!>` is never a `Page<Tea>`",
      "Page<Tea>: the fragment is on this type",
      "write `Page<Tea!>` as the type of `F`",
    ),
    // By an interface of the object, and by an object of the interface.
    (
      "query Q { page { ... on Listing<Tea> { items { x } } } }",
      "a `Page<Tea!>` is never a `Listing<Tea>`",
      "",
      "write `Listing<Tea!>`",
    ),
    (
      "query Q { listing { ... on Page<Tea> { items { x } } } }",
      "no type is both a `Listing<Tea!>` and a `Page<Tea>`",
      "",
      "write `Page<Tea!>`",
    ),
    (
      "query Q { listing { ... on Listing<Tea> { items { x } } } }",
      "no type is both a `Listing<Tea!>` and a `Listing<Tea>`",
      "",
      "write `Listing<Tea!>`",
    ),
    (
      "query Q { listing { ... on Kept<Tea> { items { x } } } }",
      "no type is both a `Listing<Tea!>` and a `Kept<Tea>`",
      "",
      "write `Kept<Tea!>`",
    ),
    // By a member of a union; what a union is declared with is not written here.
    (
      "query Q { any { ... on Page<Tea> { items { x } } } }",
      "no type is both a `Any` and a `Page<Tea>`",
      "",
      "write `Page<Tea!>`",
    ),
    (
      "query Q { any { ... on Other { __typename } } }",
      "no type is both a `Any` and a `Other`",
      "",
      "write the type argument with its `!` in both types, or in neither",
    ),
  ] {
    let files = [("schema.graphqlx", schema), ("z.graphqlx", document)];
    let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
    assert_eq!(
      said(&analysis, &[document]),
      [
        format!("{message}: {apart}"),
        String::from(label),
        String::from(labels),
        String::from(help),
      ],
      "{document}"
    );
    // What the help says stands.
    if let Some(written) = help
      .strip_prefix("write `")
      .and_then(|help| help.split('`').next())
    {
      let (start, end) = document.split_once("on ").expect("a condition");
      let (_, rest) = end.split_once(" {").expect("braces");
      let mended = format!("{start}on {written} {{{rest}");
      let files = [("schema.graphqlx", schema), ("z.graphqlx", &mended)];
      let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
      if !help.starts_with("write the") {
        assert!(analysis.is_ok(), "{mended}: {:#?}", analysis.diagnostics());
      }
    }
  }
  // A type that is too long to be shown whole is not proposed.
  let text = "type Nine<A, B, C, D, E, F, G, H, I> { value: I } type Query { \
              n: Nine<bool, bool, bool, bool, bool, bool, bool, bool, bool> } query Q { n { \
              ... on Nine<bool, bool, bool, bool, bool, bool, bool, bool, bool!> { value } } }";
  let analysis = analyze_files(Layout::Flat, &[("a.graphqlx", text)], &Limits::new());
  let [_, _, _, help] = said(&analysis, &[text]);
  assert_eq!(
    help,
    "write the type argument with its `!` in both types, or in neither"
  );
  // Another type argument, and an element's `!`, are no matter of spelling.
  for on in ["Page<Mug>", "Page<[Tea!]>", "Mug"] {
    let document = format!(
      "extend type Query {{ lists: Page<[Tea]> }} query Q {{ lists {{ ... on {on} {{ __typename }} }} }}"
    );
    let files = [("schema.graphqlx", schema), ("z.graphqlx", &document)];
    let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
    let [message, ..] = said(&analysis, &[&document]);
    assert_eq!(
      message,
      format!("a `Page<[Tea]>` is never a `{on}`, so this chooses nothing")
    );
  }
}

/// The type that a fragment had better be on is written as the module of the fragment writes it, and
/// not as that of the spread does; where no path there means it, no type is proposed.
#[test]
fn the_type_of_a_fragment_is_written_where_the_fragment_stands() {
  let app = |on: &str| {
    format!(
      "type P {{ id: i32 }} type Page<T> {{ item: T }} type Query {{ p: Page<P> }} \
       mod m {{ fragment F on {on} {{ item {{ id }} }} }} query Q {{ p {{ ...m::F }} }}"
    )
  };
  let text = app("~::Page<~::P!>");
  let files = [("a.graphqlx", text.as_str())];
  let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
  let [.., help] = said(&analysis, &[&text]);
  assert_eq!(help, "write `~::Page<~::P>` as the type of `F`");
  let mended = app("~::Page<~::P>");
  let files = [("a.graphqlx", mended.as_str())];
  let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  // The package of the fragment does not reach that of the type.
  let library = "type Page<T> { item: T } interface Item { id: i32 } \
                 type Box<T> implements Held<T> { held: T } interface Held<T> { held: T } \
                 fragment F on Held<i32!> { held }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  let text = "type Query { o: Own } type Own implements ^::lib::Held<i32> { held: i32 } \
              query Q { o { ...^::lib::F } }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_dependencies(["lib"])
    .with_files([SourceFile::new("app.graphqlx", text)]);
  let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
  let [.., help] = said(&analysis, &[library, text]);
  assert_eq!(help, "write `Held<i32>` as the type of `F`");
}

/// The model has the path of a spread as it is written, whatever it is called there.
#[test]
fn a_spread_keeps_its_path() {
  let text = "type Query { x: i32 } fragment F on Query { x } use ~::F as G \
              mod m { fragment H on ~::Query { x } } \
              query Q { ...F ...G ...~::F ...m::H ...Gone x }";
  let analysis = analyze_files(Layout::Flat, &[("a.graphqlx", text)], &Limits::new());
  let model = analysis.model();
  let query = named(model, Namespace::Operation, "query ^::app::Q");
  let found: Vec<(bool, PathRoot, String, &str)> = query
    .selections()
    .filter_map(|selection: Selection<'_>| {
      let path = selection.path()?;
      let segments: Vec<&str> = path
        .segments()
        .iter()
        .map(|&name| model.name(name))
        .collect();
      assert_eq!(selection.path_location(), Some(selection.location()));
      Some((
        matches!(selection.kind(), SelectionKind::Spread(Some(_))),
        path.root(),
        segments.join("::"),
        slice(text, selection.location()),
      ))
    })
    .collect();
  let (own, package) = (PathRoot::Relative, PathRoot::Package);
  assert_eq!(
    found,
    [
      (true, own, String::from("F"), "F"),
      (true, own, String::from("G"), "G"),
      (true, package, String::from("F"), "~::F"),
      (true, own, String::from("m::H"), "m::H"),
      (false, own, String::from("Gone"), "Gone"),
    ]
  );
}

/// The nearest name that a help proposes for a fragment is a fragment's: no module's, whatever a
/// `use` calls it.
#[test]
fn a_module_is_no_near_fragment() {
  for (bring, near) in [
    ("use ~::m as Card", None),
    (
      "use ~::m::{F as Card}",
      Some("did you mean `Card`? declare it, or bring it into scope with a `use` item"),
    ),
  ] {
    let text = format!(
      "mod m {{ fragment F on ~::Query {{ x }} }} {bring} type Query {{ x: i32 }} \
       query Q {{ ...Crd }}"
    );
    let files = [("a.graphqlx", text.as_str())];
    let analysis = analyze_files(Layout::Flat, &files, &Limits::new());
    let report = analysis.diagnostics().iter().next().expect("one report");
    let help = report.help().filter(|help| help.contains("Card"));
    assert_eq!(help, near, "{bring}");
  }
}

/// Two types of one name go by the paths that mean them where the fragment stands.
#[test]
fn two_types_of_one_name_go_by_their_paths() {
  let library = "type Tea { a: i32 } type Box<T> { held: T }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  let schema = "type Query { tea: ^::lib::Tea  box: ^::lib::Box<^::lib::Tea> } type Tea { b: i32 }";
  for (query, here, there) in [
    ("query Q { tea { ... on Tea { b } } }", "^::lib::Tea", "Tea"),
    (
      "query Q { box { ... on ^::lib::Box<Tea> { held { b } } } }",
      "^::lib::Box<^::lib::Tea>",
      "^::lib::Box<Tea>",
    ),
  ] {
    let text = format!("{schema} {query}");
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_dependencies(["lib"])
      .with_files([SourceFile::new("app.graphqlx", text.as_str())]);
    let analysis = analyze(
      &root,
      core::slice::from_ref(&dependency),
      &Limits::new(),
      &Options::new(),
    );
    assert_eq!(
      said(&analysis, &[library, &text]),
      [
        format!("a `{here}` is never a `{there}`, so this chooses nothing"),
        String::from("no value here is of this type"),
        String::new(),
        format!("choose from `{here}` here, or stand it where a `{there}` can be"),
      ]
    );
  }
}

/// A circle of fragments is refused once, wherever the spreads stand in it; two ways to one
/// fragment are no circle.
#[test]
fn no_fragment_spreads_itself() {
  for (document, expected) in [
    ("fragment A on Product { id ...A }", &["A"][..]),
    (
      "fragment A on Product { owner { ...B } } fragment B on Customer { ... on Node { ...C } } \
      fragment C on Node { ... { ...B } }",
      &["C"],
    ),
    (
      "fragment A on Node { ...B } fragment B on Node { ...A } query Q { node { ...A } }",
      &["B"],
    ),
    // Two circles, one with a fragment beside it that leads in and one that leads out.
    (
      "fragment A on Node { ...B } fragment B on Node { ...C ...E } fragment C on Node { ...B } \
      fragment D on Node { ...D ...E } fragment E on Node { id }",
      &["C", "D"],
    ),
    (
      "fragment A on Node { ...B ...C } fragment B on Node { ...D } fragment C on Node { ...D } \
      fragment D on Node { id }",
      &[],
    ),
  ] {
    let analysis = shop(document);
    let expected: Vec<(&str, &str)> = expected.iter().map(|&at| (CIRCLE, at)).collect();
    assert_eq!(reported(&analysis, &[document]), expected, "{document}");
  }
  // One that can bring nothing where it stands is told that, and leads round all the same.
  for (document, never) in [
    ("fragment A on Product { owner { ...A } }", "A"),
    (
      "fragment A on Product { ...B } fragment B on Customer { ... on Node { ...A } }",
      "B",
    ),
  ] {
    assert_eq!(
      reported(&shop(document), &[document]),
      [(NEVER, never), (CIRCLE, never)],
      "{document}"
    );
  }
}

/// A circle that leads through two packages is one, and is said with the way round.
#[test]
fn a_circle_leads_through_packages() {
  let library = "interface Thing { a: i32 } fragment Part on Thing { ...^::app::Whole }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_dependencies(["app"])
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  let app = "type Query { a: i32 } fragment Whole on ^::lib::Thing { a ...^::lib::Part }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_dependencies(["lib"])
    .with_files([SourceFile::new("app.graphqlx", app)]);
  let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
  assert_eq!(
    said(&analysis, &[app, library]),
    [
      "the fragment `Whole` spreads itself, by way of `Part`",
      "this comes back to the fragment",
      "^::app::Whole: by this spread",
      "an answer has an end: write the fields out as deep as they are wanted",
    ]
  );
}

/// The shortest way round is told, and a long one is cut.
#[test]
fn the_way_round_is_told() {
  let ring = |count: usize| -> String {
    (0..count)
      .map(|index| {
        format!(
          "fragment F{index} on Node {{ ...F{} }} ",
          (index + 1) % count
        )
      })
      .collect()
  };
  for (document, message) in [
    (ring(1), "the fragment `F0` spreads itself"),
    (ring(2), "the fragment `F0` spreads itself, by way of `F1`"),
    (
      ring(5),
      "the fragment `F0` spreads itself, by way of `F1`, `F2`, `F3`, `F4`",
    ),
    (
      ring(9),
      "the fragment `F0` spreads itself, by way of `F1`, `F2`, `F3`, `F4` and 4 more",
    ),
    // `F1` leads straight back, and by way of `F2`.
    (
      String::from(
        "fragment F0 on Node { ...F1 } fragment F1 on Node { ...F2 ...F0 } \
         fragment F2 on Node { ...F0 }",
      ),
      "the fragment `F0` spreads itself, by way of `F1`",
    ),
    // `F0` leads to `F1` and `F3`, and `F3` leads straight back.
    (
      format!(
        "{} fragment G on Node {{ ...F0 }}",
        ring(4).replace("F0 on Node { ...F1", "F0 on Node { ...F1 ...F3")
      ),
      "the fragment `F0` spreads itself, by way of `F3`",
    ),
  ] {
    let analysis = shop(&document);
    let [found, ..] = said(&analysis, &[document.as_str()]);
    assert_eq!(found, message, "{document}");
  }
}

/// A spread needs the tier of its fragment, as an occurrence needs its type's: past the package's
/// own it is refused where it is written, once, and what the fragment's package owes itself is said
/// there.
#[test]
fn a_spread_needs_the_tier_of_its_fragment() {
  let library = "interface Thing { a: i32 } type Small implements Thing { a: i32 } \
                 type Big implements Thing { a: i32  all: [i32!] } \
                 type Map implements Thing { a: i32  all: HashMap<i32, i32> } \
                 fragment OnThing on Thing { a ... on Small { a } } \
                 fragment OnBig on Thing { ... on Big { a } } \
                 fragment Through on Thing { ...OnBig } \
                 fragment OnMap on Thing { ... on Map { a } }";
  for (home, document, expected, tiers) in [
    (
      Tier::Std,
      "fragment Mine on ^::lib::Thing { ...^::lib::OnThing } query Q { a { ...Mine } }",
      &[][..],
      [Tier::Core; 2],
    ),
    (
      Tier::Std,
      "fragment Mine on ^::lib::Thing { ... { ...^::lib::OnBig } } query Q { a { ...Mine } }",
      &[(TIER, "^::lib::OnBig")],
      [Tier::Alloc; 2],
    ),
    (
      Tier::Std,
      "fragment Mine on ^::lib::Thing { a } query Q { a { ...Mine ...^::lib::Through } }",
      &[(TIER, "^::lib::Through")],
      [Tier::Core, Tier::Alloc],
    ),
    // What the library needs past its own tier is the library's, and here `core` holds the rest.
    (
      Tier::Core,
      "fragment Mine on ^::lib::Thing { a } query Q { a { ...Mine ...^::lib::OnMap } }",
      &[],
      [Tier::Core, Tier::Std],
    ),
  ] {
    let dependency: Package<&str> =
      Package::new("lib", Layout::Flat, home).with_files([SourceFile::new("l.graphqlx", library)]);
    let app = format!("type Query {{ a: ^::lib::Thing }} {document}");
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Core)
      .with_dependencies(["lib"])
      .with_files([SourceFile::new("app.graphqlx", app.as_str())]);
    let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
    let here: Vec<(&str, &str)> = reported(&analysis, &[app.as_str(), library])
      .into_iter()
      .filter(|(_, at)| at.starts_with('^'))
      .collect();
    assert_eq!(here, expected, "{document}");
    let model = analysis.model();
    let mine = named(model, Namespace::Type, "^::app::Mine");
    let query = named(model, Namespace::Operation, "query ^::app::Q");
    assert_eq!([mine.tier(), query.tier()], tiers, "{document}");
  }
  let app = "type Query { a: ^::lib::Thing } query Q { a { ...^::lib::OnBig } }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("l.graphqlx", library)]);
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Core)
    .with_dependencies(["lib"])
    .with_files([SourceFile::new("app.graphqlx", app)]);
  let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
  let [message, _, _, help] = said(&analysis, &[app, library]);
  assert_eq!(
    message,
    "`OnBig` needs `alloc`, and package `app` is declared at tier `core`"
  );
  assert_eq!(
    help,
    "declare package `app` at tier `alloc` or above, or use what tier `core` holds"
  );
}

/// Looking whether two types share an object is within the limit of the steps.
#[test]
fn the_steps_of_looking_for_an_object() {
  let document = "query Q { node { ... on Timed { at } } }";
  let steps = |max: u32| {
    let analysis = analyze_files(
      Layout::Flat,
      &[("shop.graphqlx", SHOP), ("z.graphqlx", document)],
      &Limits::new().with_max_selection_steps(max),
    );
    reported(&analysis, &[document])
  };
  let whole = (0..1024)
    .find(|&max: &u32| steps(max).is_empty())
    .expect("the steps are few");
  // More than the three selections: each object that is looked at is a step.
  assert!(whole > 3, "{whole}");
  assert_eq!(steps(whole - 1), [(LIMIT, "Q")]);
  // Two unions that share nothing take the steps of their members, and not of each pair of those.
  let names =
    |letter: char| -> Vec<String> { (0..100).map(|at| format!("{letter}{at}")).collect() };
  let (ones, others) = (names('A'), names('B'));
  let mut schema = format!(
    "type Query {{ one: One }} union One = {} union Other = {}",
    ones.join(" | "),
    others.join(" | ")
  );
  for name in ones.iter().chain(&others) {
    schema.push_str(&format!(" type {name} {{ a: i32 }}"));
  }
  let document = "query Q { one { ... on Other { __typename } } }";
  let analysis = analyze_files(
    Layout::Flat,
    &[("shop.graphqlx", schema.as_str()), ("z.graphqlx", document)],
    &Limits::new().with_max_selection_steps(2_000),
  );
  assert_eq!(reported(&analysis, &[document]), [(NEVER, "Other")]);
}

/// Each object, interface and member that says whether two types share a value is paid for, also
/// where they share none: what one more fragment costs is itself and what is looked at for it. That
/// is looked at once: one on a type that was asked for costs itself.
#[test]
fn a_fragment_pays_for_what_is_looked_at() {
  // A fragment that spreads itself is told once all are held against types, and takes no step: what
  // is asked behind that takes steps of its own.
  let steps = |text: &str| {
    let text = &format!("{text} fragment Loop on Nope {{ ...Loop }}");
    let runs_out = |max: u32| {
      let limits = Limits::new().with_max_selection_steps(max);
      !analyze_files(Layout::Flat, &[("a.graphqlx", text)], &limits)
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
  };
  // A fragment is a selection, and what it chooses is one where it stands.
  let (stands, apart) = (2, 1);
  let rows = [
    // The three objects of the one interface are looked for among those of the other, and the last is
    // one of them.
    (
      "type Query { place: I } interface I { a: i32 } interface J { a: i32 } interface K { a: i32 } \
       interface L { a: i32 } type A implements I { a: i32 } type B implements I { a: i32 } \
       type C implements I & J & K & L { a: i32 } type D implements J & K & L { a: i32 } \
       type E implements J & K & L { a: i32 } type F implements J & K & L { a: i32 }",
      ["J", "K", "L"],
      stands + 3,
      stands,
    ),
    // The three members of a union are read to flatten it, and read again, behind its one
    // declaration, for one that names nothing. Then the object is asked of each interface in it, and
    // the last is its own.
    (
      "type Query { place: A } type A implements K { a: i32 } interface I { a: i32 } \
       interface J { a: i32 } interface K { a: i32 } union U = I | J | K union V = I | J | K \
       union W = I | J | K",
      ["U", "V", "W"],
      stands + 3 + (1 + 3) + 3,
      stands,
    ),
    // `J<bool>` and `bool` are two more types that are written, each of which is looked at for the
    // objects that it leads to; and its one spelling is asked, for which its argument is looked at.
    // Then one pair of interfaces, and the one generic object that both have. It is one definition
    // with two entries. The first is `I<T>`, a type and its argument. Of the two that may be `J<T>`
    // one is, and it is a type and its argument, beside what is known of the one of `T`. No object
    // is of both, so it is asked whether a `!` keeps them apart: the type and its argument are
    // looked at for that, and the type again once the argument is known.
    (
      "type Query { place: I<i32> } interface I<T> { a: T } interface J<T> { a: T } \
       type G<T> implements I<T> & J<T> { a: T }",
      ["J<string>", "J<bool>", "J<id>"],
      apart + 2 + 1 + (1 + 1 + (1 + 2) + 2 + 2 + 1 + 2) + (2 + 1 + 2),
      apart + 2,
    ),
  ];
  let mut found = Vec::new();
  for (types, on, _, _) in rows {
    let document = |fragments: &[&str]| {
      let all = fragments
        .iter()
        .map(|on: &&str| format!("... on {on} {{ __typename }} "));
      format!(
        "{types} query Q {{ place {{ {} }} }}",
        all.collect::<String>()
      )
    };
    let [first, second, _] = on;
    let two = steps(&document(&[first, second]));
    found.push([
      two - steps(&document(&[first])),
      steps(&document(&on)) - two,
      steps(&document(&[first, second, first])) - two,
      steps(&document(&[first, second, second])) - two,
    ]);
  }
  assert_eq!(
    found,
    rows.map(|(_, _, new, known)| [new, new, known, known])
  );
}

/// Whether two types share an object is looked for once, so a document with many fragments between
/// two large interfaces pays for their objects once: here one is of both, and it is the last.
#[test]
fn many_fragments_between_two_interfaces() {
  let steps = |objects: usize, fragments: usize| {
    let mut text = String::from(
      "type Query { a: A } interface A { a: i32 } interface B { b: i32 } \
       fragment F on B { b } ",
    );
    for at in 0..objects {
      text.push_str(&format!(
        "type A{at} implements A {{ a: i32 }} type B{at} implements B {{ b: i32 }} "
      ));
    }
    text.push_str("type Z implements A & B { a: i32 b: i32 } ");
    text.push_str(&format!(
      "query Q {{ a {{ ... on B {{ b }} {} }} }}",
      "...F ".repeat(fragments)
    ));
    let runs_out = |max: u32| {
      let limits = Limits::new().with_max_selection_steps(max);
      !analyze_files(Layout::Flat, &[("a.graphqlx", &text)], &limits).is_ok()
    };
    let (mut short, mut enough) = (0, 4096);
    assert!(!runs_out(enough), "{text}");
    while enough - short > 1 {
      let max = u32::midpoint(short, enough);
      if runs_out(max) {
        short = max;
      } else {
        enough = max;
      }
    }
    enough
  };
  let more = |objects: usize| steps(objects, 2) - steps(objects, 1);
  assert_eq!(more(1), more(50));
}

/// An object that writes an interface that is not there is looked at where an interface is asked
/// for, and paid for then; between types that are none it is not looked at.
#[test]
fn what_names_no_interface_is_looked_at_where_one_is_asked_for() {
  let steps = |bad: usize, spreads: usize, on: &str| {
    let mut text = String::from(
      "interface I { x: i32 } interface J { x: i32 } type Seed implements I & J { x: i32 } \
       type A { x: i32 } type B { x: i32 } union U = A type Query { seed: I items: U } ",
    );
    // Each on a type of its own.
    let mut chosen = String::new();
    for at in 0..spreads {
      text.push_str(&format!(
        "union V{at} = B interface K{at} {{ x: i32 }} fragment F{at} on V{at} {{ __typename }} \
         fragment G{at} on K{at} {{ __typename }} "
      ));
      chosen.push_str(&format!("...{on}{at} "));
    }
    for at in 0..bad {
      text.push_str(&format!("type Bad{at} implements Missing {{ x: i32 }} "));
    }
    text.push_str(&format!(
      "query Q {{ seed {{ ... on J {{ x }} }} items {{ {chosen} }} }}"
    ));
    let runs_out = |max: u32| {
      let limits = Limits::new().with_max_selection_steps(max);
      analyze_files(Layout::Flat, &[("a.graphqlx", &text)], &limits)
        .diagnostics()
        .iter()
        .any(|report: &Diagnostic| report.code().as_str() == LIMIT)
    };
    let (mut short, mut enough) = (0, 4096);
    assert!(!runs_out(enough), "{text}");
    while enough - short > 1 {
      let max = u32::midpoint(short, enough);
      if runs_out(max) {
        short = max;
      } else {
        enough = max;
      }
    }
    enough
  };
  let more = |bad: usize, on: &str| steps(bad, 3, on) - steps(bad, 2, on);
  assert_eq!(more(4, "F"), more(40, "F"));
  // Each of them may have meant `K`.
  assert_eq!(more(40, "G") - more(4, "G"), 36);
}

/// How many interfaces an object is of changes nothing of what it costs to say that a union differs
/// from it by a `!`, where the union has the object itself: none of them is looked at.
#[test]
fn what_an_object_implements_is_looked_at_where_it_matters() {
  let text = |interfaces: usize, unions: usize| {
    let all: Vec<String> = (0..interfaces).map(|at| format!("I{at}")).collect();
    let mut text = format!(
      "type Query {{ box: Box<i32> }} type Box<T> implements {} {{ id: i32 value: T }}",
      all.join(" & ")
    );
    for name in &all {
      text.push_str(&format!(" interface {name} {{ id: i32 }}"));
    }
    let mut chosen = String::new();
    for at in 0..unions {
      text.push_str(&format!(" union U{at} = Box<i32!>"));
      chosen.push_str(&format!("... on U{at} {{ __typename }} "));
    }
    text.push_str(&format!(" query Q {{ box {{ {chosen} }} }}"));
    text
  };
  let steps = |interfaces: usize, unions: usize| {
    let text = text(interfaces, unions);
    (0..4096)
      .find(|&max: &u32| {
        let limits = Limits::new().with_max_selection_steps(max);
        let analysis = analyze_files(Layout::Flat, &[("a.graphqlx", &text)], &limits);
        !analysis
          .diagnostics()
          .iter()
          .any(|report: &Diagnostic| report.code().as_str() == LIMIT)
      })
      .expect("the steps are few")
  };
  let more = |interfaces: usize| steps(interfaces, 2) - steps(interfaces, 1);
  assert_eq!(more(2), more(40));
}
