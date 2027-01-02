//! The plan of small documents, each for one rule: which cases a place has, by whose fields each is
//! read, when a site is there, and which place reads as the fragment that is all it chooses; and
//! what is refused before a document is planned.
#![cfg(all(any(feature = "std", feature = "alloc"), feature = "analysis"))]

use std::collections::BTreeSet;

use morandi::{
  analysis::graphqlx::{
    Analysis, Def, Diagnostic, DiagnosticKind, IntegerProvider, Layout, Limits, Lowering, Model,
    Namespace, Options, Package, PlaceId, Side, SourceFile, SourceId, Tier, TyId, TyKind,
    ValueKind, analyze,
    plan::{Below, Bound, Place, Site, When},
    schema, test_support, validation,
  },
  diagnostic::{Code, Diagnose, DiagnoseExt, Location},
};

const MERGING: &str = validation::FIELD_SELECTION_MERGING.as_str();
const SINGLE: &str = validation::SINGLE_ROOT_FIELD.as_str();
const DECLARED: &str = validation::ALL_VARIABLE_USES_DEFINED.as_str();
const ALLOWED: &str = validation::ALL_VARIABLE_USAGES_ARE_ALLOWED.as_str();
const FIELD: &str = validation::FIELD_SELECTIONS.as_str();
const VALUE: &str = validation::VALUES_OF_CORRECT_TYPE.as_str();
const COMPOSITE: &str = validation::FRAGMENTS_ON_COMPOSITE_TYPES.as_str();
const POSSIBLE: &str = validation::FRAGMENT_SPREAD_IS_POSSIBLE.as_str();
const CIRCLE: &str = validation::FRAGMENT_SPREADS_MUST_NOT_FORM_CYCLES.as_str();
const REQUIRED: &str = validation::REQUIRED_ARGUMENTS.as_str();
const ARGUMENT: &str = validation::ARGUMENT_NAMES.as_str();
const TWICE: &str = validation::ARGUMENT_UNIQUENESS.as_str();
const UNDEFINED: &str = schema::UNDEFINED_TYPE.as_str();
const EXISTENCE: &str = validation::FRAGMENT_SPREAD_TYPE_EXISTENCE.as_str();
const UNUSED: &str = validation::ALL_VARIABLES_USED.as_str();
const INPUT: &str = validation::VARIABLES_ARE_INPUT_TYPES.as_str();
const REPEATED: &str = validation::DIRECTIVES_ARE_UNIQUE_PER_LOCATION.as_str();
const UNKNOWN: &str = validation::FRAGMENT_SPREAD_TARGET_DEFINED.as_str();
const DIRECTIVE: &str = validation::DIRECTIVES_ARE_DEFINED.as_str();
const NO_OUTPUT: &str = schema::FIELD_TYPE_NOT_OUTPUT_TYPE.as_str();
const ENTRY: &str = schema::INVALID_INTERFACE_FIELD_TYPE.as_str();
const LACKING: &str = schema::MISSING_INTERFACE_FIELD_ARGUMENT.as_str();
const NO_INPUT: &str = schema::ARGUMENT_TYPE_NOT_INPUT_TYPE.as_str();
const ENTRIES: &str = schema::UNDEFINED_IMPLEMENTS_INTERFACE.as_str();
const MEMBER: &str = schema::UNDEFINED_UNION_MEMBER.as_str();
const LIMIT: &str = DiagnosticKind::ResourceLimit.code().as_str();
const MIXED: &str = DiagnosticKind::MixedUnion.code().as_str();
const CONSTANT: &str = DiagnosticKind::InvalidConstantValue.code().as_str();
const OUTSIDE: &str = DiagnosticKind::OperationOutsideRoot.code().as_str();

/// The schema the documents of these tests are of.
const SHOP: &str = "\
interface Node { id: id! }\n\
interface Owned { owner: Node }\n\
type Customer implements Node { id: id!  name: string! }\n\
type Shop implements Node & Owned { id: id!  owner: Customer!  name: string! }\n\
type Review implements Node & Owned { id: id!  owner: Node  text: string }\n\
type Product implements Node {\n\
  id: id!  name: string!  image(size: i32! = 10, format: string): string\n\
  stock: HashMap<string, Stock!>!\n\
}\n\
type Stock { count: i32!  shelf: string }\n\
union Hit = Product | Review | i32\n\
type Query {\n\
  node: Node  products: [Product!]!  shop: Shop!  owned: [Owned!]!  reviews: [Review!]!  hit: Hit\n\
  any(of: Json, all: [i32!], at: f64): i32  one(of: One): i32\n\
}\n\
scalar Json\n\
input One @oneOf { a: i32  b: string }\n\
type Subscription { rated: Review!  sold: Product! }\n";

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

/// `at`, in `text`.
fn slice(text: &str, at: Location) -> &str {
  let span = at.span().expect("a place in the file");
  &text[span.start()..span.end()]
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

fn when(model: &Model, when: When<'_>) -> String {
  if when.is_always() {
    return String::new();
  }
  let ways: Vec<String> = when
    .ways()
    .map(|way| {
      let asks: Vec<String> = way
        .iter()
        .map(|asks| {
          let not = if asks.value() { "" } else { "not " };
          let free = if asks.declared().is_some() { "" } else { "?" };
          format!("{not}{}{free}", model.name(asks.name()))
        })
        .collect();
      asks.join(" and ")
    })
    .collect();
  format!(" if {}", ways.join(" or "))
}

fn given(model: &Model, bound: Bound<'_>) -> String {
  match bound.value().kind() {
    ValueKind::Int(value) => String::from(value.text()),
    ValueKind::String(value) => format!("{value:?}"),
    ValueKind::Variable(used) => {
      let free = if bound.variable(used).is_some() {
        ""
      } else {
        "?"
      };
      assert!(!bound.is_constant());
      format!("${}{free}", model.name(used.name()))
    }
    other => format!("{other:?}"),
  }
}

/// What stands at `place`, a line for each case and each site, indented by `depth`.
fn show(model: &Model, place: Place<'_>, depth: usize, out: &mut String) {
  let pad = "  ".repeat(depth);
  let item = place.item().map_or(String::new(), |spread| {
    format!(" = {}", model.def(model.spread(spread).fragment()).name())
  });
  for (at, case) in place.cases().into_iter().enumerate() {
    let case = model.case(case);
    assert_eq!(case.place(), place.id());
    let types: Vec<String> = case.types().iter().map(|&one| ty(model, one)).collect();
    let name = if place.cases().len() == 1 {
      ty(model, place.ty())
    } else if at == 0 {
      format!("{} (rest: {})", ty(model, place.ty()), types.join(" | "))
    } else {
      let on: Vec<String> = case
        .conditions()
        .iter()
        .map(|&on| ty(model, model.type_expr(on).ty()))
        .collect();
      let read = case.object().map_or(String::new(), |object| {
        format!(", as {}", ty(model, object))
      });
      format!("on {} ({}{read})", on.join(" and "), types.join(" | "))
    };
    let spreads: Vec<String> = case
      .spreads()
      .into_iter()
      .map(|spread| {
        let spread = model.spread(spread);
        let through = spread.through().map_or(String::new(), |by| {
          format!(" by {}", model.def(model.spread(by).fragment()).name())
        });
        format!(
          "{}{through}{}",
          model.def(spread.fragment()).name(),
          when(model, spread.when())
        )
      })
      .collect();
    let holds = if spreads.is_empty() {
      String::new()
    } else {
      format!(" holds {}", spreads.join(", "))
    };
    let item = if at == 0 { item.as_str() } else { "" };
    out.push_str(&format!("{pad}[{name}]{item}{holds}\n"));
    for site in case.sites() {
      let site: Site<'_> = model.site(site);
      assert_eq!(site.case(), case.id());
      assert!(!site.written().is_empty());
      let asked = site.field().map_or(String::from("__typename"), |field| {
        let arguments: Vec<String> = site
          .arguments()
          .map(|(argument, bound)| {
            assert_eq!(model.member(argument).parent(), Some(field));
            format!("{}: {}", model.member(argument).name(), given(model, bound))
          })
          .collect();
        let name = model.member(field).name();
        let arguments = if arguments.is_empty() {
          String::new()
        } else {
          format!("({})", arguments.join(", "))
        };
        format!("{name}{arguments}")
      });
      let key = if asked.split('(').next() == Some(site.key()) {
        String::new()
      } else {
        format!("{}: ", site.key())
      };
      let narrowed: Vec<String> = site
        .narrowed()
        .iter()
        .map(|one| format!("{}: {}", ty(model, one.of()), ty(model, one.ty())))
        .collect();
      let narrowed = if narrowed.is_empty() {
        String::new()
      } else {
        format!(" <{}>", narrowed.join(", "))
      };
      out.push_str(&format!(
        "{pad}  {key}{asked} -> {}{}{narrowed}\n",
        ty(model, site.ty()),
        when(model, site.when())
      ));
      if let Below::Place(below) = site.below() {
        let below = model.place(below);
        assert_eq!((below.under(), below.of()), (Some(site.id()), place.of()));
        show(model, below, depth + 2, out);
      }
    }
  }
}

/// The plan of the query `Q` of `analysis`.
fn plan(analysis: &Analysis) -> String {
  let model = analysis.model();
  let q = named(model, Namespace::Operation, "query ^::app::Q");
  let mut out = String::new();
  let place = q.place().expect("it is planned");
  show(model, model.place(place), 0, &mut out);
  out
}

/// Each rule of the plan, on the smallest document that shows it.
#[test]
fn the_plan_of_small_documents() {
  let rows: &[(&str, &str, &str)] = &[
    (
      "one spread and no more is the fragment's own item",
      "fragment Card on Product { id name } query Q { products { ...Card } }",
      "\
[Query]
  products -> [Product!]!
    [Product] = Card holds Card
      id -> id!
      name -> string!
",
    ),
    (
      "under a variable the spread's fields may be absent, and the item is another",
      "fragment Card on Product { id name } \
       query Q($full: bool!) { products { ...Card @include(if: $full) } }",
      "\
[Query]
  products -> [Product!]!
    [Product] holds Card if full
      id -> id! if full
      name -> string! if full
",
    ),
    (
      "an object that has the fields as the interface does reads its fragment",
      "fragment Id on Node { id } query Q { products { ...Id } }",
      "\
[Query]
  products -> [Product!]!
    [Product] = Id holds Id
      id -> id!
",
    ),
    (
      "one that has a field narrower does not",
      "fragment Owner on Owned { owner { id ... on Customer { name } } } query Q { shop { ...Owner } }",
      "\
[Query]
  shop -> Shop!
    [Shop] holds Owner
      owner -> Customer!
        [Customer]
          id -> id!
          name -> string!
",
    ),
    (
      "an object can have a scalar where its interface has a union, and nothing is chosen from it",
      "interface Found { hit: Hit } type Count implements Found { hit: i32! } \
       type Near implements Found { hit: Product } extend type Query { found: Found count: Count } \
       fragment Name on Found { hit { ... on Product { name } } } \
       query Q { found { ...Name } count { ...Name } }",
      "\
[Query]
  found -> Found
    [Found] = Name holds Name
      hit -> Hit <Count: i32!, Near: Product>
        [Hit (rest: Review)]
        [on Product (Product, as Product)]
          name -> string!
  count -> Count
    [Count] holds Name
      hit -> i32!
",
    ),
    (
      "a fragment that chooses by type is no object's",
      "fragment Any on Node { id ... on Product { name } } query Q { products { ...Any } }",
      "\
[Query]
  products -> [Product!]!
    [Product] holds Any
      id -> id!
      name -> string!
",
    ),
    (
      "the name of a type is known where the type is",
      "fragment Id on Node { __typename id } query Q { products { ...Id } node { ...Id } }",
      "\
[Query]
  products -> [Product!]!
    [Product] holds Id
      __typename -> string!
      id -> id!
  node -> Node
    [Node] = Id holds Id
      __typename -> string!
      id -> id!
",
    ),
    (
      "an interface's case says which types have a field narrower",
      "query Q { owned { owner { id } } }",
      "\
[Query]
  owned -> [Owned!]!
    [Owned]
      owner -> Node <Shop: Customer!>
        [Node]
          id -> id!
",
    ),
    (
      "an object's own condition is read by its fields, an interface's by the interface's",
      "query Q { node { id ... on Owned { owner { id } } ... on Product { name } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Customer)]
      id -> id!
    [on Owned (Review | Shop)]
      id -> id!
      owner -> Node <Shop: Customer!>
        [Node]
          id -> id!
    [on Product (Product, as Product)]
      id -> id!
      name -> string!
",
    ),
    (
      "a condition that holds by what is known makes no case, and one that is met twice makes one",
      "query Q { node { ... on Node { id } ... on Product { name ... on Node { __typename } } \
       ... on Product { called: name } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Review | Customer | Shop)]
      id -> id!
    [on Product (Product, as Product)]
      id -> id!
      name -> string!
      __typename -> string!
      called: name -> string!
",
    ),
    (
      "a member of a union that is no object is of the rest",
      "query Q { hit { ... on Review { text } } }",
      "\
[Query]
  hit -> Hit
    [Hit (rest: Product)]
    [on Review (Review, as Review)]
      text -> string
",
    ),
    (
      "the braces of a map choose from its values",
      "query Q { products { stock { count } } }",
      "\
[Query]
  products -> [Product!]!
    [Product]
      stock -> HashMap<string!, Stock!>!
        [Stock]
          count -> i32!
",
    ),
    (
      "fields of one key are one, with all that they choose, each way to it a way",
      "query Q($a: bool!, $b: bool!) { shop { owner @include(if: $a) { id } } \
       shop { owner @skip(if: $b) { id name } name @include(if: $a) @skip(if: $b) } }",
      "\
[Query]
  shop -> Shop!
    [Shop]
      owner -> Customer! if a or not b
        [Customer]
          id -> id!
          name -> string! if not b
      name -> string! if a and not b
",
    ),
    (
      "what holds on every way to a field is not said again below it",
      "query Q($a: bool!, $b: bool!) { shop @include(if: $a) { name @include(if: $a) \
       owner @include(if: $b) { id @include(if: $a) } } }",
      "\
[Query]
  shop -> Shop! if a
    [Shop]
      name -> string!
      owner -> Customer! if b
        [Customer]
          id -> id!
",
    ),
    (
      "nor at any depth, and what the ways to a value ask of two variables is told apart below it",
      "query Q($a: bool!, $b: bool!) { x: shop @include(if: $a) { owner { id @include(if: $a) } } \
       shop @include(if: $a) { owner { id } } \
       shop @include(if: $b) { owner { id name @include(if: $a) } name @skip(if: $b) } }",
      "\
[Query]
  x: shop -> Shop! if a
    [Shop]
      owner -> Customer!
        [Customer]
          id -> id!
  shop -> Shop! if a or b
    [Shop]
      owner -> Customer!
        [Customer]
          id -> id!
          name -> string! if a and b
",
    ),
    (
      "an interface's fragment is all of an object's place but where a field of the object is narrower",
      "fragment Own on Owned { owner { id } } query Q { shop { ...Own } reviews { ...Own } }",
      "\
[Query]
  shop -> Shop!
    [Shop] holds Own
      owner -> Customer!
        [Customer]
          id -> id!
  reviews -> [Review!]!
    [Review] = Own holds Own
      owner -> Node
        [Node]
          id -> id!
",
    ),
    (
      "a case is read as its condition is, though one object alone is known to be of it",
      "union Some = Shop | Product extend type Query { some: Some } \
       query Q { some { ... on Owned { owner { id } } } }",
      "\
[Query]
  some -> Some
    [Some (rest: Product)]
    [on Owned (Shop)]
      owner -> Node <Shop: Customer!>
        [Node]
          id -> id!
",
    ),
    (
      "what stands at a place is of every type that its braces are written on",
      "interface A { by: Node } interface B { by: Named } interface Named { name: string! } \
       type X implements A & B { by: Maker } \
       type Maker implements Node & Named { id: id!  name: string! } \
       extend type Query { a: A } \
       query Q { a { ... on B { by { name } } by { id ... on Maker { name } } } }",
      "\
[Query]
  a -> A
    [A (rest: )]
      by -> Node
        [Node (rest: Product | Review | Customer | Shop)]
          id -> id!
        [on Maker (Maker, as Maker)]
          id -> id!
          name -> string!
    [on B (X)]
      by -> Named <X: Maker>
        [Named (rest: )]
          name -> string!
          id -> id!
        [on Maker (Maker, as Maker)]
          name -> string!
          id -> id!
",
    ),
    (
      "a fragment under a condition is not all that a place chooses, whatever else is asked in it",
      "fragment A on Product { id @include(if: $a) } \
       query Q($a: bool!, $b: bool!) { products { ...A @include(if: $b) } }",
      "\
[Query]
  products -> [Product!]!
    [Product] holds A if b
      id -> id! if a and b
",
    ),
    (
      "what is there with a variable and without it is there always",
      "fragment A on Product { id name } fragment B on Product { id } \
       query Q($a: bool!, $b: bool!) { products { ...A @include(if: $a) ...B @skip(if: $a) \
       image @skip(if: $a) @include(if: $b) } products { image @include(if: $a) } }",
      "\
[Query]
  products -> [Product!]!
    [Product] holds A if a, B if not a
      id -> id!
      name -> string! if a
      image -> string if a or b
",
    ),
    (
      "a fragment under a condition that holds there already is all that a place chooses",
      "fragment A on Product { id } query Q($a: bool!) { \
       products @include(if: $a) { ...A @include(if: $a) } x: products { ...A @include(if: $a) } }",
      "\
[Query]
  products -> [Product!]! if a
    [Product] = A holds A
      id -> id!
  x: products -> [Product!]!
    [Product] holds A if a
      id -> id! if a
",
    ),
    (
      "what is known never to hold is not there",
      "query Q($a: bool!) { shop { name @include(if: false) id @skip(if: false) \
       owner @include(if: $a) @skip(if: $a) { id } } \
       x: shop @include(if: $a) { id owner { id name @skip(if: $a) } } }",
      "\
[Query]
  shop -> Shop!
    [Shop]
      id -> id!
  x: shop -> Shop! if a
    [Shop]
      id -> id!
      owner -> Customer!
        [Customer]
          id -> id!
",
    ),
    (
      "a condition is asked by its `if`, whatever else the program lets the directive take",
      "directive @include(extra: bool, if: bool!) on FIELD | FRAGMENT_SPREAD | INLINE_FRAGMENT \
       directive @skip(extra: bool! = false, if: bool!) on FIELD \
       query Q($a: bool!) { shop { name @include(if: false, extra: true) id @skip(if: true) \
       owner @include(extra: false, if: $a) { id } } }",
      "\
[Query]
  shop -> Shop!
    [Shop]
      owner -> Customer! if a
        [Customer]
          id -> id!
",
    ),
    (
      "a fragment that another brings, and one that comes twice",
      "fragment A on Product { id ...B } fragment B on Product { name } \
       query Q($a: bool!) { products { ...A ...B @include(if: $a) } }",
      "\
[Query]
  products -> [Product!]!
    [Product] holds A, B by A
      id -> id!
      name -> string!
",
    ),
    (
      "a fragment's variable is the operation's",
      "fragment A on Product { image(size: $size, format: \"png\") id @include(if: $a) } \
       query Q($size: i32!, $a: bool!) { products { ...A } }",
      "\
[Query]
  products -> [Product!]!
    [Product] = A holds A
      image(size: $size, format: \"png\") -> string
      id -> id! if a
",
    ),
  ];
  for (rule, document, expected) in rows {
    let analysis = shop(document);
    assert!(analysis.is_ok(), "{rule}: {:#?}", analysis.diagnostics());
    assert_eq!(plan(&analysis), *expected, "{rule}");
  }
}

/// An object type that no text writes is known at the place of an interface all the same, where what
/// is written leads to it: else the fragment that it meets would be lost there.
#[test]
fn the_object_types_that_a_program_leads_to() {
  let rows = [
    (
      "a field",
      "type Shelf<T> { page: Page<T> } extend type Query { shelf: Shelf<i32> }",
    ),
    (
      "a field of a field's type",
      "type Shelf<T> { page: Page<T> } type Room<T> { shelf: Shelf<T> } \
       extend type Query { room: Room<i32> }",
    ),
    (
      "what a field's type holds",
      "type Shelf<T> { pages: HashMap<string, [Page<T>!]>! } \
       extend type Query { shelf: Shelf<i32> }",
    ),
    (
      "a field of an extension",
      "type Shelf<T> { first: T } extend type Shelf<T> { page: Page<T> } \
       extend type Query { shelf: Shelf<i32> }",
    ),
    (
      "a member of a union",
      "union Any<T> = Page<T> | Stock extend type Query { either: Any<i32> }",
    ),
    (
      "a field of an interface that an object has in a narrower type",
      "union Any<T> = Page<T> | Stock interface Shelved<T> { any: Any<T> } \
       type Shelf<T> implements Shelved<T> { any: Stock } \
       extend type Query { shelf: Shelf<i32> }",
    ),
    (
      "an alias for a list",
      "type Pages<T> = [Page<T>] extend type Query { pages: Pages<i32> }",
    ),
    (
      "a default",
      "type Shelf<T, P = Page<T>> { first: T } extend type Query { shelf: Shelf<i32> }",
    ),
    (
      "a default value",
      "type Shelf<T = string> { best: Listing<T> = Page<T> { id: \"1\" first: null } } \
       extend type Query { shelf: Shelf<i32> }",
    ),
    (
      "what a field takes",
      "scalar Ref<T> type Shelf<T> { at(page: Ref<Page<T>>): i32 } \
       extend type Query { shelf: Shelf<i32> }",
    ),
    (
      "a bare name",
      "type Pages<T = i32> = Page<T> extend type Query { best: Node = Pages }",
    ),
    (
      "a bare name where a union stands",
      "type Pages<T = i32> = Page<T> union Best = Stock | Node \
       extend type Query { best: Best = Pages }",
    ),
    (
      "a bare name in a value",
      "type Pages<T = i32> = Page<T> type Shelf { best: Node } \
       extend type Query { shelf: Shelf = Shelf { best: Pages } }",
    ),
    (
      "a bare name in the default of a type that nobody writes out",
      "type Pages<T = i32> = Page<T> type Shelf<T> { best: Listing<T> = Pages } \
       type Room<T> { shelf: Shelf<T> } extend type Query { room: Room<i32> }",
    ),
    (
      "a field of what a bare name makes",
      "type Shelf<T = i32> implements Node { id: id! = \"1\" page: Page<T> } \
       extend type Query { best: Node = Shelf }",
    ),
    (
      "a bare name of a type that has no end",
      "type Nest<T = string, U = i32> implements Node { \
         id: id! = \"1\" page: Page<T> deeper: Nest<U, [T]> \
       } extend type Query { best: Node = Nest }",
    ),
    (
      "a type that has no end",
      "type Nest<T> { page: Page<T> deeper: Nest<[T]> } extend type Query { nest: Nest<i32> }",
    ),
    (
      "a type that has no end, behind another",
      "type Nest<T> { page: Page<T> deeper: Nest<[T]> } type Shelf<T> { nest: Nest<T> } \
       extend type Query { shelf: Shelf<i32> }",
    ),
  ];
  let document = |types: &str| {
    format!(
      "interface Listing<T> {{ first: T }} \
       type Page<T> implements Listing<T> & Node {{ id: id! = \"1\" first: T }} \
       extend type Query {{ listing: Listing<i32> }} \
       query Q {{ listing {{ first ... on Node {{ id }} }} }} {types}"
    )
  };
  for (way, types) in rows {
    let analysis = shop(&document(types));
    assert!(analysis.is_ok(), "{way}: {:#?}", analysis.diagnostics());
    assert_eq!(
      plan(&analysis),
      "\
[Query]
  listing -> Listing<i32>
    [Listing<i32> (rest: )]
      first -> i32
    [on Node (Page<i32>)]
      first -> i32
      id -> id!
",
      "{way}"
    );
  }
}

/// A bare name in a default is the object that its definition's own defaults make of it: an
/// instantiation that the program has, though nobody writes it out but a document.
#[test]
fn an_object_that_a_bare_name_makes() {
  let analysis = shop(
    "interface Titled { title: string } \
     type Card<T = i32> implements Titled { title: string value: T } \
     extend type Query { titled: Titled = Card } \
     query Q { titled { title ... on Card<i32> { value } } }",
  );
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  assert_eq!(
    plan(&analysis),
    "\
[Query]
  titled -> Titled
    [Titled (rest: )]
      title -> string
    [on Card<i32> (Card<i32>, as Card<i32>)]
      title -> string
      value -> i32
"
  );
}

/// Each bare name that makes an instantiation is paid for before it is looked at.
#[test]
fn each_bare_name_is_paid_for() {
  let needed = |default: &str| -> u32 {
    let many: String = (0..1_000)
      .map(|at| format!(" f{at}: Node{default}"))
      .collect();
    let document = format!(
      "type Card<T = i32> implements Node {{ id: id! = \"1\" value: T }} \
       type Shelf {{ best: Node = Card{many} }} query Q {{ node {{ id }} }}"
    );
    let analysis = shop(&document);
    assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
    steps(|limits: &Limits| within(&document, limits))
  };
  assert_eq!(needed(" = Card") - needed(""), 1_000);
}

/// A fragment may stand where this program has no object that it is for, since another program with
/// the same document may have one. It chooses nothing here, and the plan has nothing of it: no case,
/// none of its fields, and not the fragment among those that a case holds. What is left without a
/// field is a place as every type has one that no fragment is for.
#[test]
fn a_fragment_that_no_object_of_the_program_is_for() {
  let rows = [
    (
      "an interface among the members of a union",
      "query Q { either { ... on Stock { count } ... on Listing<i32> { first } } }",
      "\
[Query]
  either -> Either
    [Either (rest: )]
    [on Stock (Stock, as Stock)]
      count -> i32!
",
    ),
    (
      "nothing else is chosen",
      "query Q { either { ... on Listing<i32> { first } } }",
      "[Query]\n  either -> Either\n    [Either]\n",
    ),
    (
      "by a spread",
      "fragment F on Listing<i32> { first } query Q { either { ...F } }",
      "[Query]\n  either -> Either\n    [Either]\n",
    ),
    (
      "within a fragment that an object is for",
      "query Q { node { id ... on Node { ... on Listing<i32> { first } } } }",
      "[Query]\n  node -> Node\n    [Node]\n      id -> id!\n",
    ),
    (
      "an object type that the document alone writes",
      "query Q { listing { first ... on Page<i32> { id } ... on Node { id } } }",
      "[Query]\n  listing -> Listing<i32>\n    [Listing<i32>]\n      first -> i32\n",
    ),
    (
      "one that another fragment of the document is on",
      "fragment F on Page<i32> { id } query Q { listing { first ... on Node { id } } }",
      "[Query]\n  listing -> Listing<i32>\n    [Listing<i32>]\n      first -> i32\n",
    ),
    (
      "one that the document alone writes, where the program has another of its definition",
      "extend type Query { page: Page<Stock> } query Q { node { id ... on Page<i32> { first } } }",
      "[Query]\n  node -> Node\n    [Node]\n      id -> id!\n",
    ),
  ];
  for (what, query, expected) in rows {
    let analysis = shop(&format!(
      "interface Listing<T> {{ first: T }} \
       type Page<T> implements Listing<T> & Node {{ id: id! first: T }} \
       union Either = Listing<i32> | Stock \
       extend type Query {{ either: Either listing: Listing<i32> }} {query}"
    ));
    assert!(analysis.is_ok(), "{what}: {:#?}", analysis.diagnostics());
    assert_eq!(plan(&analysis), expected, "{what}");
    // No case of any place has the type that the schema does not.
    let model = analysis.model();
    let root = named(model, Namespace::Operation, "query ^::app::Q").place();
    for case in model.place(root.expect("a plan")).cases() {
      for site in model.case(case).sites() {
        let Below::Place(below) = model.site(site).below() else {
          continue;
        };
        for case in model.place(below).cases() {
          let case = model.case(case);
          assert!(case.spreads().is_empty(), "{what}");
          let types: Vec<String> = case.types().iter().map(|&one| ty(model, one)).collect();
          assert!(
            !types.iter().any(|one| one.contains("Page<i32>")),
            "{what}: {types:?}"
          );
        }
      }
    }
  }
}

/// A page reads its parameter as `T!` alone, so `Page<Stock>` and `Page<Stock!>` are one type in
/// GraphQL, with one name for the values of both. A plan has them once, whichever of them the schema
/// writes and whichever the document: two cases for one name would leave the fields of the second
/// unread, and a fragment that is on the other one is not lost. A slot reads its parameter as it is,
/// and has two types.
#[test]
fn two_spellings_of_one_type() {
  let rows = [
    (
      "each has a fragment",
      "extend type Query { first: Page<Stock> second: Page<Stock!> } \
       query Q { node { ... on Page<Stock> { id } ... on Page<Stock!> { items { count } } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Page<Stock> (Page<Stock>, as Page<Stock>)]
      id -> id!
      items -> [Stock!]!
        [Stock]
          count -> i32!
",
    ),
    (
      "both are members of one union",
      "union Any = Page<Stock> | Stock | Page<Stock!> extend type Query { found: Any } \
       query Q { found { ... on Page<Stock!> { id } ... on Page<Stock> { items { count } } } }",
      "\
[Query]
  found -> Any
    [Any (rest: Stock)]
    [on Page<Stock!> (Page<Stock>, as Page<Stock>)]
      id -> id!
      items -> [Stock!]!
        [Stock]
          count -> i32!
",
    ),
    (
      "the schema writes the one, and the document the other",
      "extend type Query { first: Page<Stock!> } query Q { node { ... on Page<Stock> { id } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Page<Stock> (Page<Stock>, as Page<Stock>)]
      id -> id!
",
    ),
    (
      "and the other way round",
      "extend type Query { first: Page<Stock> } query Q { node { ... on Page<Stock!> { id } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Page<Stock!> (Page<Stock>, as Page<Stock>)]
      id -> id!
",
    ),
    (
      "an interface that an object implements in the other",
      "extend type Query { first: Page<Stock!> listing: Listing<Stock> } \
       query Q { listing { ... on Node { id } } node { ... on Listing<Stock> { items { count } } } }",
      "\
[Query]
  listing -> Listing<Stock>
    [Listing<Stock> (rest: )]
    [on Node (Page<Stock>)]
      id -> id!
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Listing<Stock> (Page<Stock>)]
      items -> [Stock!]!
        [Stock]
          count -> i32!
",
    ),
    (
      "an object that writes its interface in the other",
      "type Shelf implements Listing<Stock!> & Node { id: id! items: [Stock!]! } \
       query Q { node { ... on Listing<Stock> { items { count } } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Listing<Stock> (Shelf)]
      items -> [Stock!]!
        [Stock]
          count -> i32!
",
    ),
    (
      "a fragment that is spread",
      "extend type Query { first: Page<Stock> } fragment F on Page<Stock!> { id } \
       query Q { node { ...F } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Page<Stock!> (Page<Stock>, as Page<Stock>)] holds F
      id -> id!
",
    ),
    (
      "an interface among the members of a union",
      "union Any = Listing<Stock!> | Stock extend type Query { first: Page<Stock!> found: Any } \
       query Q { node { ... on Any { ... on Node { id } } } \
       found { ... on Listing<Stock!> { items { count } } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Any (Page<Stock>)]
      id -> id!
  found -> Any
    [Any (rest: Stock)]
    [on Listing<Stock!> (Page<Stock>)]
      items -> [Stock!]!
        [Stock]
          count -> i32!
",
    ),
    (
      "a member of a union, where an interface stands",
      "union Any = Page<Stock!> | Stock extend type Query { found: Any } \
       query Q { node { ... on Any { ... on Page<Stock!> { id } } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Any and Page<Stock!> (Page<Stock>, as Page<Stock>)]
      id -> id!
",
    ),
    (
      "an argument of a type that reads it as it is",
      "extend type Query { first: Slot<Page<Stock>> second: Slot<Page<Stock!>> } query Q { node { \
       ... on Slot<Page<Stock>> { id } ... on Slot<Page<Stock!>> { value { id } } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Page<Stock> | Customer | Shop)]
    [on Slot<Page<Stock>> (Slot<Page<Stock>>, as Slot<Page<Stock>>)]
      id -> id!
      value -> Page<Stock>
        [Page<Stock>]
          id -> id!
",
    ),
    (
      "a type that reads it as it is",
      "extend type Query { first: Slot<Stock> second: Slot<Stock!> } \
       query Q { node { ... on Slot<Stock> { a: id } ... on Slot<Stock!> { b: id } } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)]
    [on Slot<Stock> (Slot<Stock>, as Slot<Stock>)]
      a: id -> id!
    [on Slot<Stock!> (Slot<Stock!>, as Slot<Stock!>)]
      b: id -> id!
",
    ),
    (
      "the types of a field and of an object's own",
      "interface Turns { next: Page<Stock!> } type Bill implements Turns { next: Page<Stock!> } \
       type Roll implements Turns { next: Page<Stock!>! } extend type Query { turns: Turns } \
       query Q { turns { next { id } } }",
      "\
[Query]
  turns -> Turns
    [Turns]
      next -> Page<Stock> <Roll: Page<Stock>!>
        [Page<Stock>]
          id -> id!
",
    ),
    (
      "a place that reads as its fragment does",
      "extend type Query { first: Page<Stock!> } fragment F on Node { ... on Page<Stock> { id } } \
       fragment G on Node { ... on Page<Stock!> { id } } query Q { node { ...F } n: node { ...G } }",
      "\
[Query]
  node -> Node
    [Node (rest: Product | Review | Customer | Shop)] = F holds F
    [on Page<Stock> (Page<Stock>, as Page<Stock>)] holds F
      id -> id!
  n: node -> Node
    [Node (rest: Product | Review | Customer | Shop)] = G holds G
    [on Page<Stock!> (Page<Stock>, as Page<Stock>)] holds G
      id -> id!
",
    ),
  ];
  for (what, text, expected) in rows {
    let analysis = shop(&format!(
      "interface Listing<T> {{ items: [T!]! }} \
       type Page<T> implements Listing<T> & Node {{ id: id! items: [T!]! }} \
       type Slot<T> implements Node {{ id: id! value: T }} {text}"
    ));
    assert!(analysis.is_ok(), "{what}: {:#?}", analysis.diagnostics());
    assert_eq!(plan(&analysis), expected, "{what}");
    told_apart(&analysis);
  }
  // What reads a fragment as its own type does is told once too.
  let analysis = shop(
    "interface Sub<T> implements Node { id: id! items: [T!]! } type Page<T> implements Node \
     { id: id! items: [T!]! } extend type Query { a: Sub<Stock!> b: Sub<Stock> c: Page<Stock!> \
     d: Page<Stock> } fragment F on Node { id }",
  );
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let readers = named(model, Namespace::Type, "^::app::F").read_by();
  let mut readers: Vec<String> = readers.iter().map(|&one| ty(model, one)).collect();
  readers.sort();
  assert_eq!(
    readers,
    [
      "Customer",
      "Node",
      "Page<Stock>",
      "Product",
      "Review",
      "Shop",
      "Sub<Stock>"
    ]
  );
}

/// Checks that each object type at a place of `analysis` is of one case there, by the name that
/// GraphQL has for it, which is all that an answer says of it.
fn told_apart(analysis: &Analysis) {
  let model = analysis.model();
  let mut places: Vec<PlaceId> = model
    .defs()
    .into_iter()
    .filter_map(|def| model.def(def).place())
    .collect();
  let mut cases = Vec::new();
  while let Some(place) = places.pop() {
    let place = model.place(place);
    cases.push(place.cases());
    for case in place.cases() {
      for site in model.case(case).sites() {
        places.extend(model.site(site).below().try_unwrap_place().ok());
      }
    }
  }
  let types = cases.iter().flat_map(|cases| *cases);
  let lowering = types
    .flat_map(|case| model.case(case).types())
    .fold(Lowering::new(), |lowering, &ty| lowering.with_type(ty));
  let lowered = lowering.lower(analysis).expect("a schema");
  for cases in cases {
    let mut names = BTreeSet::new();
    for case in cases {
      for &ty in model.case(case).types() {
        let closed = lowered.closed(ty).expect("a type of the schema");
        let name = lowered.name_of(closed, Side::Output).expect("a name");
        assert!(names.insert(String::from(name)), "`{name}` is of two cases");
      }
    }
  }
}

/// The types that others lead to multiply, here to 2^24 of them: each is paid for before it is made.
#[test]
fn the_steps_to_the_types_of_a_program_are_bounded() {
  let mut document = String::from(
    "interface Listing<T> { first: T } type Page<T> implements Listing<T> & Node \
     { id: id! first: T } extend type Query { listing: Listing<i32> all: L0<i32> } \
     type L24<T> { first: T }\n",
  );
  for at in 0..24 {
    let next = at + 1;
    document.push_str(&format!(
      "type L{at}<T> {{ a: L{next}<[T]> b: L{next}<HashMap<string, T>> }}\n"
    ));
  }
  document.push_str("query Q { listing { first ... on Node { id } } }");
  let analysis = within(&document, &Limits::new().with_max_selection_steps(20_000));
  assert_eq!(reported(&analysis, &document), [(LIMIT, "Q")]);
}

/// A fragment has a plan of its own, in which nobody has its variables; and it says which types
/// read it as its own type does.
#[test]
fn the_plan_of_a_fragment() {
  let document = "fragment A on Node { id @include(if: $a) } fragment B on Node { __typename id } \
                  fragment C on Owned { owner { id } } fragment D on Hit { ... on Product { id } } \
                  fragment E on Product { id }";
  let analysis = shop(document);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let a = named(model, Namespace::Type, "^::app::A");
  let mut out = String::new();
  show(model, model.place(a.place().expect("a plan")), 0, &mut out);
  assert_eq!(out, "[Node]\n  id -> id! if a?\n");
  for (name, expected) in [
    ("A", &["Node", "Product", "Review", "Customer", "Shop"][..]),
    // An object says its name itself.
    ("B", &["Node"]),
    // A shop's owner is a customer.
    ("C", &["Owned", "Review"]),
    ("D", &["Hit"]),
    ("E", &["Product"]),
  ] {
    let of = named(model, Namespace::Type, &format!("^::app::{name}"));
    let readers: Vec<String> = of.read_by().iter().map(|&one| ty(model, one)).collect();
    assert_eq!(readers, expected, "{name}");
  }
  let shop_type = named(model, Namespace::Type, "^::app::Shop");
  assert!(shop_type.read_by().is_empty() && shop_type.place().is_none());
}

/// What is the same in every request has no variable in it: in a literal, which is kept as its text,
/// one stands where its sign is no part of a string or a comment.
#[test]
fn an_argument_that_is_the_same_in_every_request() {
  let document = "query Q($a: i32!, $j: Json) { a: any(of: [1, { x: \"$a\" }], all: [1, 2]) \
                  b: any(of: [1, { x: $a }]) c: any(of: $j) d: any(all: [1, $a]) \
                  e: any(of: [1 # $a\n 2]) }";
  let analysis = shop(document);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let q = named(model, Namespace::Operation, "query ^::app::Q");
  let root = model.place(q.place().expect("a plan"));
  let whole = model.case(root.cases().into_iter().next().expect("a case"));
  let constant: Vec<(&str, bool)> = whole
    .sites()
    .into_iter()
    .map(|site| model.site(site))
    .map(|site| {
      let mut arguments = site.arguments();
      (site.key(), arguments.all(|(_, bound)| bound.is_constant()))
    })
    .collect();
  assert_eq!(
    constant,
    [
      ("a", true),
      ("b", false),
      ("c", false),
      ("d", false),
      ("e", true)
    ]
  );
}

/// One field that is asked twice with other arguments is told, for a protocol that cannot say it:
/// not one that is given the same, whatever stands between its parts.
#[test]
fn a_field_that_is_asked_twice() {
  let document = "query Q { products { small: image(size: 1) image(size: 2) again: image(size: 1) \
                  also: image(format: \"a\", size: 1) same: image(size: 1, format: \"a\") } \
                  x: any(of: { a: [1, 2] }) y: any(of: {a:[1 2]}) z: any(of: { a: [2, 1] }) }";
  let analysis = shop(document);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let q = named(model, Namespace::Operation, "query ^::app::Q");
  let root = model.place(q.place().expect("a plan"));
  let whole = model.case(root.cases().into_iter().next().expect("a case"));
  let products = model.site(whole.sites().into_iter().next().expect("a site"));
  let below = model.place(*products.below().unwrap_place_ref());
  let case = model.case(below.cases().into_iter().next().expect("a case"));
  for (case, expected) in [
    (whole, &[("x", "z")][..]),
    (
      case,
      &[("small", "image"), ("small", "also"), ("small", "same")],
    ),
  ] {
    let twice: Vec<(&str, &str)> = case
      .twice()
      .map(|(one, other)| (model.site(one).key(), model.site(other).key()))
      .collect();
    assert_eq!(twice, expected);
  }
}

/// A document, and for each case of `t`, the rest first, the keys of each two sites that ask one
/// field twice.
type Twice<'a> = (&'a str, &'a [&'a [(&'a str, &'a str)]]);

/// It is one field whichever interfaces it is chosen from, and also beside the object: each value of
/// a case is one object, and that has one field of a name.
#[test]
fn a_field_of_two_interfaces_is_one_field() {
  let schema = "interface I { f(n: i32): i32 g(n: i32): i32 } interface J { f(n: i32): i32 } \
                type T implements I & J { f(n: i32): i32 g(n: i32): i32 } \
                type S implements I { f(n: i32): i32 g(n: i32): i32 } type Query { t: I } ";
  let rows: &[Twice<'_>] = &[
    (
      "query Q { t { a: f(n: 1) ... on J { b: f(n: 2) } } }",
      &[&[], &[("a", "b")]],
    ),
    (
      "query Q { t { a: f(n: 1) ... on J { b: f(n: 1) c: f } g(n: 2) } }",
      &[&[], &[("a", "c")]],
    ),
    (
      "query Q { t { ... on J { b: f(n: 2) } ... on T { c: f(n: 2) a: f(n: 1) } } }",
      &[&[], &[("b", "a")]],
    ),
  ];
  for (document, expected) in rows {
    let text = format!("{schema}{document}");
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("app.graphqlx", text.as_str())]);
    let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
    assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
    let model = analysis.model();
    let q = named(model, Namespace::Operation, "query ^::app::Q");
    let root = model.place(q.place().expect("a plan"));
    let whole = model.case(root.cases().into_iter().next().expect("a case"));
    let t = model.site(whole.sites().into_iter().next().expect("a site"));
    let below = model.place(*t.below().unwrap_place_ref());
    let found: Vec<Vec<(&str, &str)>> = below
      .cases()
      .into_iter()
      .map(|case| {
        let twice = model.case(case).twice();
        twice
          .map(|(one, other)| (model.site(one).key(), model.site(other).key()))
          .collect()
      })
      .collect();
    assert_eq!(found, *expected, "{document}");
  }
}

/// A document; what is said of it, by its code and where; and what in it has a plan all the same.
type Unplanned = (
  &'static str,
  &'static [(&'static str, &'static str)],
  &'static [&'static str],
);

/// What cannot be planned is refused once, where it is wrong, and has no plan; neither has what
/// spreads it.
#[test]
fn what_cannot_be_planned() {
  let rows: &[Unplanned] = &[
    // Two answers under one key: of another field, of another argument, and of another shape.
    (
      "query Q { products { name name: id } }",
      &[(MERGING, "id")],
      &[],
    ),
    (
      "query Q { products { image(size: 1) image(size: 2) } }",
      &[(MERGING, "image")],
      &[],
    ),
    (
      "query Q { node { ... on Product { x: name } ... on Review { x: text } } }",
      &[(MERGING, "text")],
      &[],
    ),
    // The same arguments, however they are written: in another order, a literal with other blanks,
    // and a lone value for a list.
    (
      "query Q { any(all: [1, 2], at: 1) any(at: 1.0, all: [1 2]) \
       x: any(of: { a: [1, \"b c\"] }) x: any(of: {a:[1 \"b c\"]}) y: any(all: 1) y: any(all: [1]) }",
      &[],
      &["Q"],
    ),
    (
      "query Q { any(of: { a: \"b c\" }) any(of: { a: \"b  c\" }) }",
      &[(MERGING, "any")],
      &[],
    ),
    (
      "query Q($a: i32, $b: i32) { any(of: [$a]) any(of: [$b]) }",
      &[(MERGING, "any")],
      &[],
    ),
    // Two objects may answer one key with two fields, when what comes is of one shape.
    (
      "query Q { node { ... on Product { x: name } ... on Shop { x: id } } }",
      &[(MERGING, "id")],
      &[],
    ),
    (
      "query Q { node { ... on Product { x: name } ... on Customer { x: name } } }",
      &[],
      &["Q"],
    ),
    // It is said at the fragment, and not again at what spreads it.
    (
      "fragment A on Product { x: id x: name } query Q { products { ...A } } query R { shop { id } }",
      &[(MERGING, "name")],
      &["R"],
    ),
    // What the two together make wrong is said at the operation.
    (
      "fragment A on Product { x: id } query Q { products { ...A x: name } }",
      &[(MERGING, "name")],
      &["A"],
    ),
    // Nor is it said twice of two fragments that are spread together twice.
    (
      "fragment A on Product { x: id } fragment B on Product { x: name } \
       query Q { products { ...A ...B } } query R { products { ...A ...B } }",
      &[(MERGING, "name")],
      &["A", "B"],
    ),
    // A subscription.
    ("subscription S { rated { id } }", &[], &["S"]),
    (
      "subscription S { rated { id } sold { id } }",
      &[(SINGLE, "sold")],
      &[],
    ),
    (
      "subscription S { __typename }",
      &[(SINGLE, "__typename")],
      &[],
    ),
    // It is no event under another key either, nor beside one, nor out of a fragment.
    (
      "subscription S { kind: __typename }",
      &[(SINGLE, "__typename")],
      &[],
    ),
    (
      "subscription S { ... { kind: __typename } }",
      &[(SINGLE, "__typename")],
      &[],
    ),
    (
      "subscription S { rated { id } kind: __typename }",
      &[(SINGLE, "__typename")],
      &[],
    ),
    (
      "fragment A on Subscription { kind: __typename } subscription S { ...A }",
      &[(SINGLE, "__typename")],
      &["A"],
    ),
    ("subscription S { rated { __typename } }", &[], &["S"]),
    (
      "fragment A on Subscription { sold { id } } subscription S { rated { id } ...A }",
      &[(SINGLE, "sold")],
      &["A"],
    ),
    // It has none, by GraphQL as well, when nothing that the root is of is asked.
    (
      "extend type Subscription implements Node { id: id! } fragment A on Node { \
       ... on Product { name } } subscription S { ...A }",
      &[(SINGLE, "S")],
      &["A"],
    ),
    // Nothing at its root is under a condition, also in a fragment and whatever the condition says.
    (
      "subscription S($a: bool!) { rated @include(if: $a) { id } }",
      &[(SINGLE, "@include(if: $a)")],
      &[],
    ),
    (
      "fragment A on Subscription { rated @skip(if: false) { id } } subscription S { ...A }",
      &[(SINGLE, "@skip(if: false)")],
      &["A"],
    ),
    (
      "subscription S($a: bool!) { ... @skip(if: $a) { rated { id } } }",
      &[(SINGLE, "@skip(if: $a)")],
      &[],
    ),
    (
      "subscription S($a: bool!) { rated { id @include(if: $a) } }",
      &[],
      &["S"],
    ),
    // What stands on a type that the root is not of never comes, but is under no condition either.
    (
      "extend type Subscription implements Node { id: id! } fragment A on Node { id \
       ... on Product { name } ... on Review { kind: __typename } } subscription S { ...A }",
      &[],
      &["A", "S"],
    ),
    (
      "extend type Subscription implements Node { id: id! } fragment A on Node { id \
       ... on Subscription { sold { id } } } subscription S { ...A }",
      &[(SINGLE, "sold")],
      &["A"],
    ),
    (
      "extend type Subscription implements Node { id: id! } fragment A on Node { id \
       ... on Product @skip(if: true) { name } } subscription S { ...A }",
      &[(SINGLE, "@skip(if: true)")],
      &["A"],
    ),
    // Variables: what an operation does not declare, of its own and of a fragment's, once for each.
    (
      "query Q { products { image(size: $a, format: $b) again: image(size: $a) } }",
      &[(DECLARED, "$a"), (DECLARED, "$b")],
      &[],
    ),
    (
      "fragment A on Product { image(size: $a) } query Q { products { ...A } } \
       query R($a: i32!) { products { ...A } } query S { products { ...A } }",
      &[(DECLARED, "$a"), (DECLARED, "$a")],
      &["A", "R"],
    ),
    (
      "fragment A on Product { image(size: $a) id @skip(if: $b) } \
       query Q($a: i32, $b: bool!) { products { ...A } } query R($a: string!, $b: i32!) { products { ...A } }",
      &[(ALLOWED, "$a"), (ALLOWED, "$b")],
      &["A", "Q"],
    ),
    // Those in a literal that is kept as it is written, where no type is wanted, are as any other.
    (
      "fragment A on Query { any(of: { x: [1, $a] }) } query Q($a: i32) { ...A any(of: {x:[1 $a]}) } \
       query R { ...A x: any(of: [$a, $a]) }",
      &[(DECLARED, "$a")],
      &["A", "Q"],
    ),
    // One object, in two spellings, has one answer for a key; two objects have two.
    (
      "type Page<T> implements Node { id: id! items: [T!]! size: i32! count: i32! } \
       extend type Query { first: Page<Stock> second: Page<Stock!> } query Q { node { \
       ... on Page<Stock> { x: size } ... on Page<Stock!> { x: count } } }",
      &[(MERGING, "count")],
      &[],
    ),
    (
      "type Slot<T> implements Node { id: id! value: T size: i32! count: i32! } \
       extend type Query { first: Slot<Stock> second: Slot<Stock!> } query Q { node { \
       ... on Slot<Stock> { x: size } ... on Slot<Stock!> { x: count } } }",
      &[],
      &["Q"],
    ),
    // And one type that comes whole has one shape.
    (
      "type Page<T> { items: [T!]! } scalar Ref<T> type A implements Node { id: id! x: Ref<Page<Stock>> } \
       type B implements Node { id: id! x: Ref<Page<Stock!>> } \
       query Q { node { ... on A { x } ... on B { x } } }",
      &[],
      &["Q"],
    ),
    (
      "scalar Ref<T> type A implements Node { id: id! x: Ref<Stock> } \
       type B implements Node { id: id! x: Ref<Stock!> } \
       query Q { node { ... on A { x } ... on B { x } } }",
      &[(MERGING, "x")],
      &[],
    ),
    // Two sets of one kind, and two maps of one kind with one type of keys, are of one shape where
    // what they hold is.
    (
      "scalar Bag<T> @set type A implements Node { id: id! x: Bag<Product> } \
       type B implements Node { id: id! x: Bag<Review> } \
       query Q { node { ... on A { x { id } } ... on B { x { id } } } }",
      &[],
      &["Q"],
    ),
    (
      "scalar Bag<T> @set type A implements Node { id: id! x: Bag<Product> } \
       type B implements Node { id: id! x: Bag<Review> } \
       query Q { node { ... on A { x { y: name } } ... on B { x { y: text } } } }",
      &[(MERGING, "text")],
      &[],
    ),
    (
      "scalar Bag<T> @set scalar Pack<T> @set \
       type A implements Node { id: id! x: Pack<Product> y: Bag<i32> } \
       type B implements Node { id: id! x: Bag<Product> y: Bag<string> } \
       query Q { node { ... on A { x { id } y } ... on B { x { id } y } } }",
      &[(MERGING, "x"), (MERGING, "y")],
      &[],
    ),
    (
      "type A implements Node { id: id! x: HashMap<string, Product> } \
       type B implements Node { id: id! x: HashMap<string, Review> } \
       query Q { node { ... on A { x { id } } ... on B { x { id } } } }",
      &[],
      &["Q"],
    ),
    (
      "type A implements Node { id: id! x: HashMap<string, Product> } \
       type B implements Node { id: id! x: HashMap<i32, Product> } \
       query Q { node { ... on A { x { id } } ... on B { x { id } } } }",
      &[(MERGING, "x")],
      &[],
    ),
    // What another phase refused is not planned, and what spreads it neither.
    (
      "fragment A on Product { nope } query Q { products { ...A } } query R { products { id } }",
      &[(FIELD, "nope")],
      &["R"],
    ),
    (
      "fragment A on Product { image(size: \"a\") } query Q { products { ...A } }",
      &[(VALUE, "\"a\"")],
      &[],
    ),
    // Nor is what is on a union that no answer has a value of.
    (
      "input Given { a: i32 } union Or<T> = Product | T \
       fragment A on Or<Given> { __typename } query Q { products { ... on Or<Given> { id } } } \
       query R { products { id } }",
      &[(COMPOSITE, "Or<Given>"), (COMPOSITE, "Or<Given>")],
      &["R"],
    ),
  ];
  for (document, expected, planned) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
    assert_eq!(self::planned(analysis.model()), *planned, "{document}");
  }
}

/// What is known is held to the rules whatever else is wrong, so that one mistake hides no other;
/// and nothing is concluded from what is not, so that it is not told again as another.
#[test]
fn one_mistake_hides_no_other() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    // Two answers under one key: beside a field that is not there, below one whose argument is
    // wrong or missing, and beside a fragment in which something is wrong.
    (
      "query Q { products { nope x: id x: name } }",
      &[(FIELD, "nope"), (MERGING, "name")],
    ),
    (
      "extend type Query { some(n: i32!): Product } query Q { some(n: \"a\") { x: id x: name } \
       again: some { x: id x: name } }",
      &[
        (VALUE, "\"a\""),
        (MERGING, "name"),
        (REQUIRED, "some"),
        (MERGING, "name"),
      ],
    ),
    (
      "fragment A on Product { nope x: id } query Q { products { ...A x: name } }",
      &[(FIELD, "nope"), (MERGING, "name")],
    ),
    (
      "query Q { products { ... on Product { nope x: id } x: name } }",
      &[(FIELD, "nope"), (MERGING, "name")],
    ),
    (
      "query Q { products { x: image(size: \"a\") x: name } }",
      &[(VALUE, "\"a\""), (MERGING, "name")],
    ),
    // Each key, in each place that has it; and once for each.
    (
      "query Q { products { x: id x: name y: name y: id } shop { x: id x: name } }",
      &[(MERGING, "name"), (MERGING, "id"), (MERGING, "name")],
    ),
    (
      "query Q { products { x: id x: name x: image x: id } }",
      &[(MERGING, "name")],
    ),
    (
      "query Q { products { x: image(size: 1) x: image(size: 2) x: image(size: 3) } }",
      &[(MERGING, "image")],
    ),
    // Below two that are not one each by itself, and below two that are together.
    (
      "query Q { x: shop { a: id a: name } x: node { b: id } x: reviews { a: id a: text } }",
      &[(MERGING, "name"), (MERGING, "node"), (MERGING, "text")],
    ),
    (
      "query Q { x: shop { id } x: products { a: id } x: products { a: name } }",
      &[(MERGING, "products"), (MERGING, "name")],
    ),
    // Of a third that is one with the first as far as it is known, and not with the second, which is
    // one with the first as it is written.
    (
      "const BAD: i32! = \"x\" union U = X | Y extend type Query { u: U } \
       interface A { f(x: f32, y: i32): i32 } type X implements A { f(x: f32, y: i32): i32 } \
       interface B { f(x: f64, y: i32): i32 } type Y implements B { f(x: f64, y: i32): i32 } \
       query Q { u { ... on A { f(x: 16777217, y: 1) } \
       ... on B { f(x: 16777217, y: 1) f(x: 16777216, y: BAD) } } }",
      &[(CONSTANT, "\"x\""), (MERGING, "f")],
    ),
    // In a fragment, and beside it.
    (
      "fragment A on Product { x: id x: name } query Q { products { ...A y: id y: name } }",
      &[(MERGING, "name"), (MERGING, "name")],
    ),
    (
      "fragment A on Product { x: id x: name } query Q { products { ...A x: id } }",
      &[(MERGING, "name")],
    ),
    (
      "fragment A on Product { x: name } \
       query Q { products { x: id ...A } again: products { x: id ...A } }",
      &[(MERGING, "id"), (MERGING, "id")],
    ),
    // What a directive is given says nothing of what it stands on.
    (
      "query Q { products { image(size: 1) @nope image(size: 2) } }",
      &[(DIRECTIVE, "nope"), (MERGING, "image")],
    ),
    (
      "query Q { products { x: id ... @include { x: name } } }",
      &[(REQUIRED, "include"), (MERGING, "name")],
    ),
    // Nor does what is said of the whole keep a rule from what it says of a part.
    (
      "query Q($no: i32) { products { image(size: 1) image(size: 2) } \
       again: products @skip(if: true) @skip(if: true) { id } }",
      &[(UNUSED, "$no"), (MERGING, "image"), (REPEATED, "skip")],
    ),
    (
      "subscription S($no: i32) { rated { id } sold { id } }",
      &[(UNUSED, "$no"), (SINGLE, "sold")],
    ),
    // What is not there is no other field,
    (
      "query Q { products { x: nope x: id } a: products { x: id x: nope } }",
      &[(FIELD, "nope"), (FIELD, "nope")],
    ),
    // what was refused is no other argument,
    (
      "query Q { products { image(size: \"a\") image(size: 1) } }",
      &[(VALUE, "\"a\"")],
    ),
    (
      "query Q { products { image image(nope: 1) } }",
      &[(ARGUMENT, "nope")],
    ),
    (
      "query Q { products { image(size: 1, size: 2) image(size: 2) } }",
      &[(TWICE, "size")],
    ),
    (
      "extend type Query { some(n: i32!): Product } query Q { some { id } some(n: 1) { id } }",
      &[(REQUIRED, "some")],
    ),
    // What was refused of one field hides nothing of two others.
    (
      "query Q { products { image(nope: 1) image(size: 1) image(size: 2) } }",
      &[(ARGUMENT, "nope"), (MERGING, "image")],
    ),
    // Nor does it hide another argument of that field, or that it is given one at all.
    (
      "query Q { products { image(size: 1, nope: 1) image(size: 2) } }",
      &[(ARGUMENT, "nope"), (MERGING, "image")],
    ),
    (
      "query Q { products { image(size: 1, size: 2, format: \"a\") image(size: 1, format: \"b\") } }",
      &[(TWICE, "size"), (MERGING, "image")],
    ),
    (
      "query Q { products { image(size: \"a\") image(format: \"a\") } }",
      &[(VALUE, "\"a\""), (MERGING, "image")],
    ),
    (
      "extend type Query { some(n: i32!, m: i32): i32 } \
       query Q { x: some x: some(n: 1) y: some(m: 1) y: some(n: 1) }",
      &[(REQUIRED, "some"), (REQUIRED, "some"), (MERGING, "some")],
    ),
    // Nor do values that nobody knows.
    (
      "const BAD: i32 = \"x\" extend type Query { some(n: i32, m: i32): i32 } \
       query Q { x: some(n: BAD, m: 1) x: some(n: 1, m: BAD) x: some(n: 2, m: BAD) }",
      &[(CONSTANT, "\"x\""), (MERGING, "some")],
    ),
    // and a type that nobody knows is no other type.
    (
      "extend type Product { odd: Nope } \
       query Q { node { ... on Product { x: odd } ... on Shop { x: name } } }",
      &[(UNDEFINED, "Nope")],
    ),
    (
      "extend type Product { odd: Nope } query Q { products { x: odd x: name } }",
      &[(UNDEFINED, "Nope"), (MERGING, "name")],
    ),
    (
      "extend type Product { odd: Nope } query Q { node { \
       ... on Product { x: odd } ... on Shop { x: name } ... on Review { x: id } } }",
      &[(UNDEFINED, "Nope"), (MERGING, "id")],
    ),
    // Nor is one that is wrong where the field is declared.
    (
      "extend type Product { odd: One } \
       query Q { node { ... on Product { x: odd } ... on Shop { x: name } } }",
      &[(NO_OUTPUT, "One")],
    ),
    (
      "extend type Product { odd: One } query Q { node { \
       ... on Product { x: odd } ... on Shop { x: name } ... on Review { x: id } } }",
      &[(NO_OUTPUT, "One"), (MERGING, "id")],
    ),
    (
      "interface Sized { size: string } type Box implements Sized { size: i32 } \
       extend type Query { box: Sized } query Q { box { size ... on Box { size } } }",
      &[(ENTRY, "size")],
    ),
    // What a fragment chooses stands nowhere where it may not stand itself.
    (
      "fragment A on Shop { x: name } query Q { products { x: id ...A } }",
      &[(POSSIBLE, "A")],
    ),
    (
      "fragment A on Shop { x: name } query Q { products { x: id ... on Shop { x: name ...A } } }",
      &[(POSSIBLE, "Shop")],
    ),
    (
      "fragment A on Nope { x: name } query Q { products { x: id ...A } }",
      &[(EXISTENCE, "Nope")],
    ),
    // What spreads itself is asked as what does not, and comes to an end.
    (
      "fragment A on Product { x: id x: name ...A } query Q { products { ...A y: id y: name } }",
      &[(MERGING, "name"), (CIRCLE, "A"), (MERGING, "name")],
    ),
    (
      "fragment A on Review { x: id x: text owner { ...B } } \
       fragment B on Review { y: id y: text owner { ...A } } query Q { reviews { ...A } }",
      &[(MERGING, "text"), (CIRCLE, "B"), (MERGING, "text")],
    ),
    // So is a second way round, which is told with the first.
    (
      "fragment A on Review { owner { ...A ...B } } \
       fragment B on Review { y: id y: text owner { ...A } } query Q { reviews { ...A } }",
      &[(CIRCLE, "A"), (MERGING, "text")],
    ),
    // A subscription's root: each of the two is there, or one is not.
    (
      "subscription S { nope rated { id } sold { id } }",
      &[(FIELD, "nope"), (SINGLE, "sold")],
    ),
    (
      "subscription S { rated { nope } sold { id } }",
      &[(FIELD, "nope"), (SINGLE, "sold")],
    ),
    ("subscription S { nope rated { id } }", &[(FIELD, "nope")]),
    // None is there, though something is wrong where no event comes,
    (
      "extend type Subscription implements Node { id: id! } \
       fragment A on Node { ... on Product { nope } } subscription S { ...A }",
      &[(FIELD, "nope"), (SINGLE, "S")],
    ),
    // and it is not known where something at the root was refused, which could have brought one.
    ("subscription S { nope }", &[(FIELD, "nope")]),
    ("subscription S { ...A }", &[(UNKNOWN, "A")]),
    (
      "fragment A on Nope { id } subscription S { ...A }",
      &[(EXISTENCE, "Nope")],
    ),
    (
      "subscription S { ... on Nope { id } }",
      &[(EXISTENCE, "Nope")],
    ),
    (
      "type Other = Nope subscription S { ... on Other { id } }",
      &[(UNDEFINED, "Nope")],
    ),
    (
      "type Other = Nope fragment A on Other { id } subscription S { ...A }",
      &[(UNDEFINED, "Nope")],
    ),
    (
      "union Both = Product | One subscription S { ... on Both { ... on Product { id } } }",
      &[(MIXED, "One")],
    ),
    (
      "union Both = Product | One fragment A on Both { ... on Product { id } } \
       subscription S { ...A }",
      &[(MIXED, "One")],
    ),
    (
      "subscription S { ... on Product { id } }",
      &[(POSSIBLE, "Product")],
    ),
    (
      "extend type Subscription implements Nope { id: id! } fragment A on Node { id } \
       subscription S { ...A }",
      &[(ENTRIES, "Nope")],
    ),
    (
      "union Some = Nope | Product fragment A on Some { ... on Product { id } } \
       subscription S { ...A }",
      &[(MEMBER, "Nope")],
    ),
    (
      "subscription S { rated @skip { id } }",
      &[(SINGLE, "@skip"), (REQUIRED, "skip")],
    ),
    // The variables of an operation, and those of a fragment in which something is wrong.
    (
      "query Q { nope(n: $a) products { image(size: $b) } }",
      &[(FIELD, "nope"), (DECLARED, "$a"), (DECLARED, "$b")],
    ),
    (
      "fragment A on Product { nope image(size: $a) } query Q { products { ...A } } \
       query R($a: string!) { products { ...A } }",
      &[(FIELD, "nope"), (ALLOWED, "$a"), (DECLARED, "$a")],
    ),
    // Wherever it is spread,
    (
      "fragment A on Shop { name @skip(if: $a) } query Q { products { ...A } }",
      &[(DECLARED, "$a"), (POSSIBLE, "A")],
    ),
    (
      "fragment A on Product { image(size: $a) ...A } query Q { products { ...A } }",
      &[(DECLARED, "$a"), (CIRCLE, "A")],
    ),
    // and not where its type is not known.
    (
      "fragment A on Product { image(size: $a) } query Q($a: Nope) { products { ...A } }",
      &[(INPUT, "Nope")],
    ),
    (
      "type Other = Nope fragment A on Product { image(size: $a) } \
       query Q($a: Other) { products { ...A } }",
      &[(UNDEFINED, "Nope")],
    ),
  ];
  for (document, expected) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
    let model = analysis.model();
    let defs = model.defs().into_iter().map(|def| model.def(def));
    let planned = defs.filter(|def| def.place().is_some());
    let names: Vec<&str> = planned.map(|def| def.name()).collect();
    assert!(!names.contains(&"Q") && !names.contains(&"S"), "{document}");
  }
}

/// The names of the definitions of `model` that have a plan.
fn planned(model: &Model) -> Vec<&str> {
  let defs = model.defs().into_iter().map(|def| model.def(def));
  defs
    .filter(|def| {
      let has_place = def.place().is_some();
      assert!(has_place || def.read_by().is_empty());
      has_place
    })
    .map(|def| def.name())
    .collect()
}

/// A definition in which something was refused has no plan, whichever phase refused it: at a name, or
/// by a rule that comes later. What is right beside it has one.
#[test]
fn what_is_not_known_has_no_plan() {
  for (text, limits, expected) in [
    (
      "interface M @marker interface N { id: i32 } type Query { n: N } \
       query Q { n { id ... on M { id } } } query R { n { id } }",
      Limits::new(),
      &["R"][..],
    ),
    (
      "type Query { ok: i32 } query Q { ok @nope } query R { ok }",
      Limits::new(),
      &["R"],
    ),
    (
      "type Query { ok: i32 } query Q { ok ... on Nope { ok } } query R { ok }",
      Limits::new(),
      &["R"],
    ),
    (
      "type Query { ok: i32 } fragment F on Nope { ok } query Q { ok ...F } query R { ok }",
      Limits::new(),
      &["R"],
    ),
    // A variable is of no type that can be given, and nothing uses it.
    (
      "type Out { x: i32 } type Query { ok: i32 } query Q($n: [Out]) { ok } query R { ok }",
      Limits::new(),
      &["R"],
    ),
    // The second of two of one name, which nothing names, and one that has the name of a type.
    (
      "type Query { ok: i32 } fragment F on Query { ok } fragment F on Query { a: ok }",
      Limits::new(),
      &["F"],
    ),
    (
      "type Query { ok: i32 } fragment A on Query { ok } fragment Query on Query { ok }",
      Limits::new(),
      &["A"],
    ),
    // One without a name.
    (
      "type Query { ok: i32 } query { ok } query R { ok } subscription { ok }",
      Limits::new(),
      &["R"],
    ),
    // One whose selections are not in the model.
    (
      "type Query { a: i32  b: i32 } query Q { a b } query R { a }",
      Limits::new().with_max_selections(1),
      &["R"],
    ),
  ] {
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("app.graphqlx", text)]);
    let analysis = analyze(&root, &[], &limits, &Options::new());
    assert!(!analysis.is_ok(), "{text}");
    let found = planned(analysis.model());
    assert_eq!(found, expected, "{text}: {:#?}", analysis.diagnostics());
  }
}

/// What is wrong outside of the documents; the text; that of a package that it depends on; the limits;
/// and the codes of what is said.
type Refused = (
  &'static str,
  &'static str,
  &'static str,
  Limits,
  &'static [&'static str],
);

/// Where the schema is refused no document is planned, whoever refuses it and whether or not the
/// document asks for what is wrong: nobody goes on from such a schema.
#[test]
fn a_schema_that_is_refused_has_no_plan() {
  let rows: &[Refused] = &[
    (
      "a type that nobody knows",
      "type Query { ok: i32 } type A { b: Nope }",
      "",
      Limits::new(),
      &[UNDEFINED],
    ),
    (
      "one behind an alias, that a document names too",
      "type Query { ok: i32 take(n: Other): i32 } type Other = Nope \
       query P($n: Other) { take(n: $n) }",
      "",
      Limits::new(),
      &[UNDEFINED],
    ),
    (
      "an object that does not take what its interface does",
      "interface I { f(x: i32): i32 } type Bad implements I { f: i32 } \
       type Query { ok: i32 item: I } fragment G on I { f(x: 1) } query P { item { ...G } }",
      "",
      Limits::new(),
      &[LACKING],
    ),
    (
      "an object that has a field of another object",
      "type A { n: i32 } type B { n: i32 } interface I { child: A } \
       type Bad implements I { child: B } type Query { ok: i32 bad: Bad } \
       query P { bad { ... on I { child { ... on A { n } } } } }",
      "",
      Limits::new(),
      &[ENTRY],
    ),
    (
      "a field that takes what nobody can give, which a rule says",
      "type Out { n: i32 } type Query { ok: i32 f(x: Out): i32 } query P { f(x: { n: 1 }) }",
      "",
      Limits::new(),
      &[NO_INPUT],
    ),
    (
      "a directive",
      "type Query { ok: i32 } directive @at(n: Nope) on FIELD",
      "",
      Limits::new(),
      &[UNDEFINED],
    ),
    (
      "a constant",
      "type Query { ok: i32 } const BAD: i32 = \"x\"",
      "",
      Limits::new(),
      &[CONSTANT],
    ),
    (
      "a type of another package",
      "type Query { ok: i32 }",
      "type Far { b: Nope }",
      Limits::new(),
      &[UNDEFINED],
    ),
    (
      "a text that is none",
      "type Query { ok: i32 }",
      "type {",
      Limits::new(),
      &["morandi::syntax::unexpected-token"],
    ),
    (
      "a document that is none, in a file of another package",
      "type Query { ok: i32 }",
      "type Far { b: i32 } fragment P on Far { b( }",
      Limits::new(),
      &["morandi::syntax::unexpected-token"],
    ),
    (
      "a limit, at a type",
      "type Query { ok: i32 a: [[i32]] }",
      "",
      Limits::new().with_max_type_wrappers(1),
      &[LIMIT],
    ),
  ];
  for (what, text, library, limits, expected) in rows {
    let text = format!("{text} fragment F on Query {{ ok }} query Q {{ ...F }} query R {{ ok }}");
    let library: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("lib.graphqlx", *library)]);
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_dependencies(["lib"])
      .with_files([SourceFile::new("app.graphqlx", text.as_str())]);
    let analysis = analyze(&root, &[library], limits, &Options::new());
    let found: Vec<&str> = analysis
      .diagnostics()
      .iter()
      .map(|report: &Diagnostic| report.code().as_str())
      .collect();
    assert_eq!(found, *expected, "{what}: {:#?}", analysis.diagnostics());
    assert_eq!(planned(analysis.model()), Vec::<&str>::new(), "{what}");
  }
}

/// Past the most definitions nothing more is read, in a schema either: so nothing is planned, also
/// where the first that is not read is a document, or a type that a document is the first to write.
#[test]
fn past_the_most_definitions_nothing_is_planned() {
  let text = "type Page<T> { item: T } type Query { ok: i32 } query Q { ok } \
              fragment F on Page<u8> { item }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("app.graphqlx", text)]);
  let mut past: Vec<&str> = Vec::new();
  for max in 0.. {
    let limits = Limits::new().with_max_definitions(max);
    let analysis = analyze(&root, &[], &limits, &Options::new());
    let mut reports = analysis.diagnostics().iter();
    let Some(report) = reports.find(|report: &&Diagnostic| report.code().as_str() == LIMIT) else {
      assert_eq!(planned(analysis.model()), ["Q", "F"]);
      break;
    };
    past.push(slice(text, report.primary()));
    assert_eq!(planned(analysis.model()), Vec::<&str>::new(), "{max}");
  }
  past.dedup();
  assert_eq!(past, ["Page", "Query", "i32", "Q", "F", "u8"]);
}

/// A library that is analyzed by itself has no schema. That alone refuses none, and its documents have
/// their plans, but not beside another error.
#[test]
fn a_library_by_itself_has_its_plans() {
  for (fields, other, expected) in [
    ("a: i32", None, &["Part", "M"][..]),
    ("a: i32 b: Nope", Some(schema::UNDEFINED_TYPE), &[]),
  ] {
    let text = format!(
      "type Thing {{ {fields} }} extend schema {{ mutation: Change }} type Change {{ c: i32 }} \
       fragment Part on Thing {{ a }} mutation M {{ c }}"
    );
    let root: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("lib.graphqlx", text.as_str())]);
    let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
    let found: BTreeSet<Code> = analysis.diagnostics().iter().map(Diagnose::code).collect();
    let told: BTreeSet<Code> = schema::OF_A_LIBRARY.iter().copied().chain(other).collect();
    assert_eq!(found, told, "{text}");
    assert_eq!(planned(analysis.model()), expected, "{text}");
  }
}

/// What a rule refuses, which is asked when every document is planned, loses its plan, and so does
/// what spreads it, by way of however many others. What is right beside it keeps its own.
#[test]
fn what_a_rule_refuses_loses_its_plan() {
  let rows: &[Unplanned] = &[
    (
      "fragment F on Product { id @skip(if: true) @skip(if: false) } \
       query Q { products { ...F } } query R { products { id } }",
      &[(REPEATED, "skip")],
      &["R"],
    ),
    (
      "query Q($no: i32) { shop { id } } query R { shop { id } }",
      &[(UNUSED, "$no")],
      &["R"],
    ),
    (
      "fragment A on Product { ...B } fragment B on Product { ...C } \
       fragment C on Product { id @skip(if: true) @skip(if: true) } fragment D on Product { id } \
       query Q { products { ...D ...A } } query R { products { ...D } }",
      &[(REPEATED, "skip")],
      &["D", "R"],
    ),
    // A fragment is right, whatever is wrong in what spreads it,
    (
      "fragment F on Product { id } query Q($no: i32) { products { ...F } } \
       query R { products { ...F } }",
      &[(UNUSED, "$no")],
      &["F", "R"],
    ),
    // and also where the mistake of what spreads it is told in it.
    (
      "fragment A on Product { image(size: $a) } query Q { products { ...A } } \
       query R($a: i32!, $no: i32) { products { ...A } } query S($a: i32!) { products { ...A } }",
      &[(DECLARED, "$a"), (UNUSED, "$no")],
      &["A", "S"],
    ),
  ];
  for (document, expected, planned) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), *expected, "{document}");
    assert_eq!(self::planned(analysis.model()), *planned, "{document}");
  }
}

/// Whether a type has a default is asked behind the plan too, and a limit that ends it there is told
/// in a document as well.
#[test]
fn what_a_limit_refuses_behind_the_plan_loses_it() {
  let text = "input Filter<T> { value: T } type Query { find(filter: Filter<i32>): i32 } \
              fragment F on Query { find(filter: $v) } query Q($v: Filter<i32>!) { ...F } \
              query R { find }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("app.graphqlx", text)]);
  let limits = Limits::new().with_max_value_steps(0);
  let analysis = analyze(&root, &[], &limits, &Options::new());
  let found: Vec<(&str, &str)> = analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| (report.code().as_str(), slice(text, report.primary())))
    .collect();
  assert_eq!(found, [(LIMIT, "Filter<i32>!")]);
  let model = analysis.model();
  for (namespace, name, planned) in [
    (Namespace::Type, "^::app::F", true),
    (Namespace::Operation, "query ^::app::Q", false),
    (Namespace::Operation, "query ^::app::R", true),
  ] {
    let place = named(model, namespace, name).place();
    assert_eq!(place.is_some(), planned, "`{name}`");
  }
}

/// Braces in which there is too much are not read, and nothing is said besides: not that a
/// subscription asks nothing.
#[test]
fn nothing_is_said_of_braces_that_are_not_read() {
  for (document, at) in [
    ("subscription S { rated { id } }", "S"),
    (
      "fragment A on Subscription { rated { id } } subscription S { ...A }",
      "A",
    ),
  ] {
    let analysis = within(document, &Limits::new().with_max_selections(1));
    assert_eq!(reported(&analysis, document), [(LIMIT, at)], "{document}");
  }
}

/// What is given and nobody knows, since what it turns on was refused, is held against nothing: two
/// such values are no conflict. The one mistake is said where it is, and in a document it takes the
/// plan of that one alone.
#[test]
fn a_value_that_nobody_knows_is_not_compared() {
  let codes = |text: &str, limits: &Limits| -> (Vec<&'static str>, Vec<String>) {
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("app.graphqlx", text)]);
    let analysis = analyze(&root, &[], limits, &Options::new());
    let reports = analysis.diagnostics().iter();
    let planned = planned(analysis.model());
    (
      reports
        .map(|report: &Diagnostic| report.code().as_str())
        .collect(),
      planned.into_iter().map(String::from).collect(),
    )
  };
  for (text, code, planned) in [
    (
      "const BAD: i32! = \"x\" type Query { a(n: i32): i32 } \
       query Q { a(n: BAD) a(n: BAD) } query R { a }",
      "morandi::graphqlx::invalid-constant-value",
      &[][..],
    ),
    (
      "input I { s: i32 = \"x\" t: i32 } type Query { a(i: I): i32 } \
       query Q { a(i: { t: 1 }) a(i: { t: 1 }) } query R { a }",
      "morandi::schema::invalid-default-value",
      &[],
    ),
    (
      "type P { x: i32 } type Query { a(n: P): i32 } \
       query Q($p: i32) { a(n: $p) a(n: $p) } query R { a }",
      "morandi::schema::argument-type-not-input-type",
      &[],
    ),
    (
      "type Query { a(n: Nope): i32 } query Q { a(n: [1]) a(n: [1]) } query R { a }",
      "morandi::schema::undefined-type",
      &[],
    ),
    (
      "type P { x: i32 } type Query { a(n: [i32]): i32 } \
       query Q($p: P) { a(n: [1, $p]) a(n: [1, $p]) } query R { a }",
      "morandi::validation::variables-are-input-types",
      &["R"],
    ),
    // What a variable falls back to, and what a directive of the operation's own is given.
    (
      "const BAD: i32! = \"x\" type Query { a(n: i32): i32 } \
       query Q($p: i32 = BAD) { a(n: $p) } query R { a }",
      "morandi::graphqlx::invalid-constant-value",
      &[],
    ),
    (
      "const BAD: i32! = \"x\" directive @d(n: i32) on QUERY type Query { a: i32 } \
       query Q @d(n: BAD) { a } query R { a }",
      "morandi::graphqlx::invalid-constant-value",
      &[],
    ),
    // Whether what it stands on is there.
    (
      "type P { x: i32 } type Query { a: i32 } query Q($p: P) { a @skip(if: $p) } query R { a }",
      "morandi::validation::variables-are-input-types",
      &["R"],
    ),
    // The fragment knows nothing of the type.
    (
      "type P { x: i32 } type Query { a(n: i32): i32 } \
       fragment F on Query { a(n: $p) a(n: $p) } query Q($p: P) { ...F } query R { a }",
      "morandi::validation::variables-are-input-types",
      &["F", "R"],
    ),
    (
      "type P { x: i32 } type Query { a(n: P): i32 } \
       fragment F on Query { a(n: $p) } query Q($p: i32) { ...F } query R { a }",
      "morandi::schema::argument-type-not-input-type",
      &[],
    ),
    // What it falls back to is some value, whatever that is.
    (
      "const BAD: i32! = \"x\" type Query { a(n: i32!): i32 } \
       fragment F on Query { a(n: $p) } query Q($p: i32 = BAD) { ...F } query R { a(n: 1) }",
      "morandi::graphqlx::invalid-constant-value",
      &[],
    ),
  ] {
    let (found, have) = codes(text, &Limits::new());
    assert_eq!(found, [code], "{text}");
    assert_eq!(have, planned, "{text}");
  }
  // Nor is one that a limit kept from being read, which is said at the first.
  let text = "type Query { a(n: [i32]): i32 } query P { a(n: [1]) } query Q { a(n: [2]) a(n: [2]) } \
              query R { a(n: [3]) a(n: [3]) }";
  let all = ["P", "Q", "R"].map(String::from);
  let whole = (0..)
    .find(|&max: &u32| {
      let (found, have) = codes(text, &Limits::new().with_max_values(max));
      assert!(
        found.iter().all(|&code: &&str| code == LIMIT),
        "{max}: {found:?}"
      );
      assert!(all.starts_with(&have), "{max}: {have:?}");
      assert_eq!(found.is_empty(), have.len() == 3, "{max}: {have:?}");
      found.is_empty()
    })
    .expect("the values are few");
  assert!(whole > 4, "{whole}");
}

/// Two fields that are given the same as it is written are one, as in GraphQL, though each takes it
/// as another value: so it can be on two types that no value is both of. What is written otherwise
/// is another, if it is not the same value; and a constant is its value, whatever it is called.
#[test]
fn what_is_written_alike_is_one() {
  let schema = "interface N { f(a: In, n: [i32]): string } interface M { f(a: Of, n: f64): string } \
                type A implements N { f(a: In, n: [i32]): string } \
                type B implements M { f(a: Of, n: f64): string } \
                type C { f(a: Json, n: i32): string } union Some = A | B | C \
                input In { x: i32 y: Hue } input Of { y: Paint x: f64 } scalar Json \
                enum Hue { RED BLUE } enum Paint { RED BLUE } \
                type Query { s: Some  any(of: Json): i32  at(n: i32): i32 } \
                const TWO: i32 = 2 \
                mod other { const TWO: i32 = 3 fragment F on ~::Query { at(n: TWO) } \
                fragment G on ~::Query { at(n: 2) } } ";
  for (document, said) in [
    (
      "query Q { s { ... on N { f(n: 1) } ... on M { f(n: 1) } } }",
      "",
    ),
    (
      "query Q { s { ... on M { f(n: 1) } ... on C { f(n: 1) } } }",
      "",
    ),
    (
      "query Q { s { ... on N { f(a: { x: 1 y: RED } n: 2) } ... on M { f(n: 2, a: { y: RED, x: 1 }) } } }",
      "",
    ),
    (
      "query Q { s { ... on M { f(a: { x: 1 y: RED }) } ... on C { f(a: { y: RED, x: 1 }) } } }",
      "",
    ),
    (
      "query Q { any(of: { a: 1, b: [2, { c: A d: \"d\" }] }) any(of: { b: [2 { d: \"d\" c: A }] a: 1 }) }",
      "",
    ),
    (
      "query Q { s { ... on N { f(n: 1) } ... on M { f(n: 1.0) } } }",
      "f",
    ),
    (
      "query Q { s { ... on M { f(a: { x: 1 y: RED }) } ... on C { f(a: { x: 1 y: BLUE }) } } }",
      "f",
    ),
    (
      "query Q { s { ... on M { f(a: { x: 1 y: RED }) } ... on C { f(a: { x: 1 }) } } }",
      "f",
    ),
    (
      "query Q { s { ... on M { f(a: { x: 1 }) } ... on C { f(a: { x: 1 y: RED }) } } }",
      "f",
    ),
    (
      "query Q { s { ... on M { f(n: 1) } ... on C { f(n: 1, a: { x: 1 }) } } }",
      "f",
    ),
    (
      "query Q { s { ... on M { f(a: { x: 1 }) } ... on C { f(a: { y: 1 }) } } }",
      "f",
    ),
    ("query Q { any(of: [1, 2]) any(of: [2, 1]) }", "any"),
    ("query Q { any(of: [1]) any(of: [1, 1]) }", "any"),
    ("query Q { any(of: [1]) any(of: { a: 1 }) }", "any"),
    ("query Q { at(n: TWO) at(n: 2) ...~::other::G }", ""),
    ("query Q { at(n: TWO) ...~::other::F }", "at"),
  ] {
    let text = format!("{schema}{document}");
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("app.graphqlx", text.as_str())]);
    let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
    let reports = analysis.diagnostics().iter();
    let found: Vec<(&str, &str)> = reports
      .map(|report: &Diagnostic| (report.code().as_str(), slice(&text, report.primary())))
      .collect();
    let expected = [(MERGING, said)];
    let expected = if said.is_empty() { &[][..] } else { &expected };
    assert_eq!(found, expected, "{document}");
    let query = named(analysis.model(), Namespace::Operation, "query ^::app::Q");
    assert_eq!(query.place().is_some(), said.is_empty(), "{document}");
  }
}

/// Of three fields of one key, two can be one with the third and not with each other: the one by its
/// value, and the other as it is written. A group is right exactly when each two of it are, in
/// whatever order they stand, and two that are told are two.
#[test]
fn two_that_are_one_with_a_third_can_be_two() {
  // As an `f32` is, 16777217 is 16777216.
  let schema = "interface A { f(x: f32): i32 } interface B { f(x: f64): i32 } \
                type X implements A { f(x: f32): i32 } type Y implements B { f(x: f64): i32 } \
                union U = X | Y type Query { u: U } ";
  let fields = [
    "... on A { f(x: 16777216) }",
    "... on A { f(x: 16777217) }",
    "... on A { f(x: 16777216.0) }",
    "... on B { f(x: 16777216) }",
    "... on B { f(x: 16777217) }",
    "... on B { f(x: 16777216.0) }",
  ];
  // Which two are told of those at `places`, by their places.
  let told = |places: &[usize]| -> Option<(usize, usize)> {
    let mut text = format!("{schema}query Q {{ u {{ ");
    let mut starts = Vec::new();
    for &at in places {
      starts.push(text.len());
      text.push_str(fields[at]);
    }
    text.push_str(" } }");
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("app.graphqlx", text.as_str())]);
    let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
    let query = named(analysis.model(), Namespace::Operation, "query ^::app::Q");
    let mut reports = analysis.diagnostics().iter();
    let report = reports.next();
    assert_eq!(query.place().is_some(), report.is_none(), "{text}");
    let report = report?;
    assert!(reports.next().is_none(), "{text}");
    assert_eq!(report.code().as_str(), MERGING, "{text}");
    let of = |at: Location| {
      let start = at.span().expect("a place").start();
      places[starts.partition_point(|&begins| begins <= start) - 1]
    };
    let other = report.labels_iter().next().expect("the other");
    Some((of(report.primary()), of(other.location())))
  };
  let count = fields.len();
  let two: Vec<Vec<bool>> = (0..count)
    .map(|one| {
      (0..count)
        .map(|other| other != one && told(&[one, other]).is_some())
        .collect()
    })
    .collect();
  // Of one value, of one spelling, and of neither.
  assert!(!two[0][1] && !two[1][3] && !two[1][4] && two[3][4]);
  let mut apart = 0;
  let mut asked = |places: &[usize]| {
    let pairs = places.iter().enumerate();
    let expected = pairs
      .flat_map(|(at, &one)| places[at + 1..].iter().map(move |&other| (one, other)))
      .any(|(one, other)| two[one][other]);
    let found = told(places);
    assert_eq!(found.is_some(), expected, "{places:?}");
    if let Some((one, other)) = found {
      assert!(two[one][other], "{places:?}: {one} and {other}");
      apart += 1;
    }
  };
  for one in 0..count {
    for other in 0..count {
      for third in 0..count {
        if one != other && one != third && other != third {
          asked(&[one, other, third]);
        }
      }
    }
  }
  for left in 0..count {
    let others: Vec<usize> = (0..count).filter(|&at| at != left).collect();
    asked(&others);
    let back: Vec<usize> = others.into_iter().rev().collect();
    asked(&back);
  }
  assert!(apart > 40 && apart < 132, "{apart}");
}

/// A fragment of a library uses no variable: any operation could have one of the name by chance.
/// That is said at the fragment, and an operation that a library writes is refused whole.
#[test]
fn a_librarys_fragment_uses_no_variable() {
  let library = "type Thing { a(n: i32): i32 } fragment Part on Thing { a(n: $n) again: a(n: $n) } \
                 fragment Fine on Thing { a } query Own { ...Part b(n: $b) }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  let app = "type Query { a: ^::lib::Thing } query Q($n: i32) { a { ...^::lib::Part } } \
             query R { a { ...^::lib::Part } }";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_dependencies(["lib"])
    .with_files([SourceFile::new("app.graphqlx", app)]);
  let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
  let found: Vec<(&str, &str)> = analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| (report.code().as_str(), slice(library, report.primary())))
    .collect();
  assert_eq!(found, [(DECLARED, "$n"), (OUTSIDE, "Own")]);
  let report = analysis.diagnostics().iter().next().expect("two reports");
  assert_eq!(
    report.help(),
    Some(
      "an operation of another package has a variable of that name by chance: write the value, or \
       the fragment beside the operation"
    )
  );
}

/// What is said of two fields that cannot be one, of a fragment's variables, and of a subscription's
/// root.
#[test]
fn what_is_said() {
  for (document, message, label, other, help) in [
    (
      "fragment Two on Product { image(size: 2) } \
       query Q { products { ...Two image(size: 50) } }",
      "`image` would have two answers here: `image(size: 50)` and `image(size: 2)`",
      "asked as `image(size: 50)`",
      "and as `image(size: 2)`, by `...Two`",
      "give one of them another name, before a `:`",
    ),
    (
      "query Q { node { ... on Product { x: name } ... on Review { x: text } } }",
      "`x` would be of two types here: `string` and `string!`",
      "of the type `string`",
      "and of the type `string!`",
      "give one of them another name, before a `:`",
    ),
    (
      "const SIZE: i32 = 2 mod other { const SIZE: i32 = 50 \
       fragment Big on ~::Product { image(size: SIZE) } } \
       query Q { products { ...~::other::Big image(size: SIZE) } }",
      "`image` would have two answers here: `image(size: SIZE)` is given two values",
      "asked as `image(size: SIZE)`",
      "and as `image(size: SIZE)` with another value, by `...Big`",
      "give one of them another name, before a `:`",
    ),
    (
      "enum Hue { RED } mod other { enum Hue { RED } } \
       extend type Product { hue: Hue } extend type Review { hue: ~::other::Hue } \
       query Q { node { ... on Product { hue } ... on Review { hue } } }",
      "`hue` would be of two types here: `~::other::Hue` and `Hue`",
      "of the type `~::other::Hue`",
      "and of the type `Hue`",
      "give one of them another name, before a `:`",
    ),
    (
      "fragment A on Product { image(size: $a) } query Q { products { ...A } }",
      "`A` uses `$a`, and `Q`, which spreads it, declares no such variable",
      "not declared",
      "this operation spreads it",
      "declare it at the operation: `i32!` is wanted here",
    ),
    (
      "fragment A on Query { one(of: { a: $a }) } query Q { ...A }",
      "`A` uses `$a`, and `Q`, which spreads it, declares no such variable",
      "not declared",
      "this operation spreads it",
      "declare it at the operation: `i32!` is wanted here",
    ),
    (
      "fragment A on Query { one(of: { a: $a }) } query Q($a: i32) { ...A }",
      "`$a` of `Q` may be null, and the one field of a OneOf input object takes no null",
      "`i32!` is wanted here",
      "declared as `i32`",
      "declare it with a `!`, or with a default that is not `null`",
    ),
    (
      "fragment A on Product { id @skip(if: $b) } query Q($b: i32!) { products { ...A } }",
      "`$b` of `Q` is of the type `i32!`, and `bool!` is wanted",
      "`bool!` is wanted here",
      "declared as `i32!`",
      "give what is of that type, or declare the variable of it",
    ),
  ] {
    let analysis = shop(document);
    let mut reports = analysis.diagnostics().iter();
    let (Some(report), None) = (reports.next(), reports.next()) else {
      panic!("{document}: {:#?}", analysis.diagnostics());
    };
    assert_eq!(report.to_string(), message);
    assert_eq!(report.primary_label(), Some(label), "{document}");
    let text = report.labels_iter().next().expect("a label").text();
    assert_eq!(text, other, "{document}");
    assert_eq!(report.help(), Some(help), "{document}");
  }
  // What tells them apart is cut off where a type is long.
  let deep = |of: &str| format!("{}{of}{}", "[".repeat(20), "]".repeat(20));
  let document = format!(
    "extend type Product {{ deep: {} }} extend type Review {{ deep: {} }} \
     query Q {{ node {{ ... on Product {{ deep }} ... on Review {{ deep }} }} }}",
    deep("i32"),
    deep("string")
  );
  let analysis = shop(&document);
  let shown = format!("{}…{}", "[".repeat(16), "]".repeat(16));
  let said: Vec<String> = analysis
    .diagnostics()
    .iter()
    .map(Diagnostic::to_string)
    .collect();
  let expected = format!("`deep` would be of two types here, both called `{shown}`");
  assert_eq!(said, [expected]);
  for (document, message, help) in [
    (
      "extend type Subscription implements Node { id: id! } \
       subscription S { ... on Node { ... on Product { name } } }",
      "the subscription `S` asks no field of the root, and each event answers one",
      "ask a field of the subscription root",
    ),
    (
      "subscription S { __typename }",
      "the subscription `S` asks no field that an event answers",
      "ask a field of the subscription root: `__typename` is the same in each event",
    ),
    (
      "subscription S { rated { id } sold { id } again: sold { id } }",
      "the subscription `S` asks 3 fields of the root, and each event answers one",
      "write a subscription for each",
    ),
  ] {
    let analysis = shop(document);
    let mut reports = analysis.diagnostics().iter();
    let (Some(report), None) = (reports.next(), reports.next()) else {
      panic!("{document}: {:#?}", analysis.diagnostics());
    };
    assert_eq!(report.to_string(), message);
    assert_eq!(report.help(), Some(help), "{document}");
  }
}

/// The fewest steps within which `analysis` says nothing of a limit.
fn steps(analysis: impl Fn(&Limits) -> Analysis) -> u32 {
  let fits = |max: u32| {
    let analysis = analysis(&Limits::new().with_max_selection_steps(max));
    let mut reports = analysis.diagnostics().iter();
    !reports.any(|report: &Diagnostic| report.code().as_str() == LIMIT)
  };
  let (mut few, mut enough) = (0, 1 << 20);
  assert!(fits(enough));
  while enough - few > 1 {
    let half = few + (enough - few) / 2;
    if fits(half) {
      enough = half;
    } else {
      few = half;
    }
  }
  enough
}

/// Nothing is planned where the schema is refused, and no step is taken for it.
#[test]
fn a_schema_that_is_refused_costs_no_plan() {
  let of = |ty: &str| {
    let document =
      format!("type Other {{ b: {ty} }} query Q {{ node {{ ... on Product {{ id name }} }} }}");
    steps(|limits: &Limits| within(&document, limits))
  };
  let (right, wrong) = (of("i32"), of("Nope"));
  assert!(wrong < right, "{wrong} and {right}");
}

/// What is compared of two values is paid for by its length, whichever of them is the longer: what
/// stands between the tokens of a literal too, the names in one, and the octets of a number.
#[test]
fn what_is_compared_is_paid_for_by_its_length() {
  let two = |one: &str, other: &str| {
    let document = format!("query Q {{ any(of: {one}) any(of: {other}) }}");
    steps(|limits: &Limits| within(&document, limits))
  };
  let few = two("[1, 2]", "[1  2]");
  let wide = format!("[1, 2{}]", " ".repeat(64_000));
  let (first, second) = (two(&wide, "[1, 2]"), two("[1, 2]", &wide));
  assert!(first >= few + 1_000, "{few} and {first}");
  assert_eq!(first, second);
  // These are two values, and are held against each other as they are written besides.
  let few = two("{ a: 1 }", "{ b: 1 }");
  let long = format!("{{ {}: 1 }}", "b".repeat(64_000));
  let (first, second) = (two(&long, "{ a: 1 }"), two("{ a: 1 }", &long));
  assert!(first >= few + 2_000, "{few} and {first}");
  assert!(second >= few + 2_000, "{few} and {second}");

  let numbers = |digits: usize| {
    let number = "9".repeat(digits);
    let text =
      format!("type Query {{ f(n: u65536): i32 }} query Q {{ f(n: {number}) f(n: {number}) }}");
    steps(|limits: &Limits| {
      let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
        .with_integers(IntegerProvider::numo())
        .with_files([SourceFile::new("app.graphqlx", text.as_str())]);
      analyze(&root, &[], limits, &Options::new())
    })
  };
  // Of 2 000 digits are 831 octets.
  let (few, many) = (numbers(1), numbers(2_000));
  assert!(many >= few + 12, "{few} and {many}");
}

/// What the directives of a selection say of it is read once, however many definitions come to it.
#[test]
fn a_condition_is_read_once() {
  let turns = |subscriptions: usize| {
    let mut document = format!(
      "directive @tag repeatable on FIELD fragment F on Subscription {{ rated {} \
       @skip(if: false) {{ id }} }}",
      "@tag ".repeat(100)
    );
    for at in 0..subscriptions {
      document.push_str(&format!(" subscription S{at} {{ ...F }}"));
    }
    let analysis = shop(&document);
    let said = reported(&analysis, &document);
    assert_eq!(said, vec![(SINGLE, "@skip(if: false)"); subscriptions]);
    test_support::work(&analysis)
  };
  let few = turns(1);
  assert!(few > 100, "{few}");
  assert_eq!(few, turns(40));
}

/// The interfaces of an object are told once, in however many spellings the object is written.
#[test]
fn an_object_in_many_spellings_has_its_interfaces_once() {
  const PARAMETERS: usize = 6;
  const INTERFACES: usize = 100;
  // What a query adds to the turns that its schema takes alone.
  let turns = |spellings: usize| {
    let mut text = String::from("type X<");
    for at in 0..PARAMETERS {
      text.push_str(&format!("T{at} "));
    }
    text.push_str("> implements I0");
    for at in 1..INTERFACES {
      text.push_str(&format!(" & I{at}"));
    }
    text.push_str(" { id: i32");
    for at in 0..PARAMETERS {
      text.push_str(&format!(" f{at}: T{at}!"));
    }
    text.push_str(" }");
    for at in 0..INTERFACES {
      text.push_str(&format!(" interface I{at} {{ id: i32 }}"));
    }
    text.push_str(" type Query { i: I0");
    // A `!` or none for each argument, which says nothing of any.
    for at in 0..spellings {
      let arguments: Vec<&str> = (0..PARAMETERS)
        .map(|bit| if at >> bit & 1 == 0 { "i32" } else { "i32!" })
        .collect();
      text.push_str(&format!(" x{at}: X<{}>", arguments.join(" ")));
    }
    text.push_str(" }");
    let of = |text: &str| {
      let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
        .with_files([SourceFile::new("app.graphqlx", text)]);
      let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
      assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
      analysis
    };
    let alone = test_support::work(&of(&text));
    text.push_str(" query Q { i { id } }");
    let analysis = of(&text);
    let model = analysis.model();
    let q = named(model, Namespace::Operation, "query ^::app::Q");
    let whole = q
      .place()
      .and_then(|root| model.place(root).cases().into_iter().next());
    let sites = model.case(whole.expect("a plan")).sites();
    let i = model.site(sites.into_iter().next().expect("a site"));
    let below = model.place(*i.below().unwrap_place_ref()).cases();
    let types = model
      .case(below.into_iter().next().expect("a case"))
      .types();
    assert_eq!(types.len(), 1, "{types:?}");
    test_support::work(&analysis) - alone
  };
  for spellings in [1, 64] {
    let turns = turns(spellings);
    assert!((100..120).contains(&turns), "{spellings}: {turns}");
  }
}

/// A field that `n` fragments bring, each under a condition of its own, has a way of `n` variables,
/// and each fragment one of those behind it. What a way holds is paid for, so that all of them
/// together take about eight times the steps for twice as many, and not four times.
#[test]
fn the_conditions_of_a_way_are_paid_for() {
  let needed = |count: usize| -> u32 {
    let mut document = String::from("query Q(");
    for at in 0..count {
      document.push_str(&format!("$v{at}: bool! "));
    }
    document.push_str(") { ...F0 }\n");
    for at in 0..count {
      let next = at + 1;
      document.push_str(&format!(
        "fragment F{at} on Query {{ ...F{next} @include(if: $v{at}) }}\n"
      ));
    }
    document.push_str(&format!("fragment F{count} on Query {{ node {{ id }} }}\n"));
    assert!(shop(&document).is_ok(), "{document}");
    steps(|limits: &Limits| within(&document, limits))
  };
  let (few, many) = (needed(24), needed(48));
  assert!(many > 5 * few, "{few} and {many}");
}

/// Each directive of a selection is paid for before it is looked at, and each argument of one that
/// says whether the selection is there: also where another of them leaves it out whatever they ask,
/// and in a fragment that nobody spreads.
#[test]
fn each_directive_that_is_read_is_paid_for() {
  let needed = |directive: &str, count: usize| -> u32 {
    let many: String = (0..count)
      .map(|at| directive.replace('#', &at.to_string()))
      .collect();
    let document = format!(
      "directive @tag repeatable on FIELD \
       directive @include(why: string = \"\", if: bool!) repeatable on FIELD \
       fragment F on Query {{ node @skip(if: true){many} {{ id }} }}"
    );
    let analysis = shop(&document);
    assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
    steps(|limits: &Limits| within(&document, limits))
  };
  for (directive, each) in [(" @tag", 1), (" @include(if: $v#)", 3)] {
    let (few, many) = (needed(directive, 1), needed(directive, 1_001));
    assert_eq!(many - few, each * 1_000, "{directive}: {few} and {many}");
  }
}

/// Fragments that spread fragments multiply: the steps of planning are bounded, and the definition
/// that passes the bound is said.
#[test]
fn the_steps_of_a_plan_are_bounded() {
  let mut document = String::from("fragment F0 on Node { id }\n");
  for at in 1..=12 {
    let before = at - 1;
    document.push_str(&format!(
      "fragment F{at} on Owned {{ a: owner {{ ...F{before} }} b: owner {{ ...F{before} }} }}\n"
    ));
  }
  // `Owned` and `Node` have an object in common, so each fits below the other.
  document.push_str("query Q { owned { ...F12 } }");
  let limits = Limits::new().with_max_selection_steps(20_000);
  let analysis = within(&document, &limits);
  let found: Vec<&str> = analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| report.code().as_str())
    .collect();
  assert_eq!(found, [LIMIT]);
}

/// Within whichever limit, all of a program's plan is there or none of it: also where the last
/// steps are missed, those that say which place reads as a fragment does.
#[test]
fn a_plan_is_whole_or_there_is_none() {
  let document = "query Q($a: bool!) { products { ...P } owned { ...O @include(if: $a) } } \
                  fragment P on Product { id name } fragment O on Owned { owner { ...N } } \
                  fragment N on Node { id }";
  let whole = plan(&shop(document));
  for max in 0.. {
    let analysis = within(document, &Limits::new().with_max_selection_steps(max));
    if analysis.is_ok() {
      assert_eq!(plan(&analysis), whole, "within {max} steps");
      break;
    }
    let model = analysis.model();
    for (namespace, name) in [
      (Namespace::Operation, "query ^::app::Q"),
      (Namespace::Type, "^::app::P"),
      (Namespace::Type, "^::app::O"),
      (Namespace::Type, "^::app::N"),
    ] {
      let place = named(model, namespace, name).place();
      assert!(place.is_none(), "`{name}` within {max} steps");
    }
  }
}
