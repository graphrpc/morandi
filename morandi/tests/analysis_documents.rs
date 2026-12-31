//! Operations and fragments as definitions of a package: what each is in the model, the names they
//! may have beside types and beside one another, what a fragment's name means where something else
//! is wanted, their variables under the rules that hold an argument's type, default and directives,
//! and what is refused of them, each at its place.
#![cfg(all(any(feature = "std", feature = "alloc"), feature = "analysis"))]

use morandi::{
  analysis::graphqlx::{
    Analysis, Cx, Def, DefId, DefKind, Diagnostic, DiagnosticKind, Layout, Limits, MemberId,
    MemberKind, Model, Namespace, Options, Package, Packages, RootOperation, Site, SourceFile,
    SourceId, Tier, TyKind, TypeExprId, ValueKind, Visitor, analyze, schema, validation, visit,
  },
  diagnostic::{Diagnose, DiagnoseExt, Location},
};

const INVALID_BOUND: &str = DiagnosticKind::InvalidBound.code().as_str();
const UNNAMED: &str = DiagnosticKind::UnnamedOperation.code().as_str();
const GENERIC: &str = DiagnosticKind::GenericExecutable.code().as_str();
const OUTSIDE: &str = DiagnosticKind::OperationOutsideRoot.code().as_str();
const MODULE_TYPE: &str = DiagnosticKind::ModuleTypeCollision.code().as_str();
const UNRESOLVED: &str = DiagnosticKind::UnresolvedPath.code().as_str();
const SHADOWED: &str = DiagnosticKind::ShadowedPrimitive.code().as_str();
const TYPEREF: &str = DiagnosticKind::TypeRefMisuse.code().as_str();
const TIER: &str = DiagnosticKind::Tier.code().as_str();
const OVERFLOW: &str = DiagnosticKind::WidthOverflow.code().as_str();
const LIMIT: &str = DiagnosticKind::ResourceLimit.code().as_str();
const DUPLICATE_TYPE: &str = schema::DUPLICATE_TYPE_NAME.as_str();
const RESERVED_TYPE: &str = schema::RESERVED_TYPE_NAME.as_str();
const UNDEFINED_TYPE: &str = schema::UNDEFINED_TYPE.as_str();
const UNDEFINED_DIRECTIVE: &str = schema::UNDEFINED_DIRECTIVE.as_str();
const LOCATION: &str = schema::UNSUPPORTED_DIRECTIVE_LOCATION.as_str();
const REPEATED: &str = schema::DUPLICATE_DIRECTIVE_USE.as_str();
const INVALID_DEFAULT: &str = schema::INVALID_DEFAULT_VALUE.as_str();
const OPERATIONS: &str = validation::OPERATION_NAME_UNIQUENESS.as_str();
const FRAGMENTS: &str = validation::FRAGMENT_NAME_UNIQUENESS.as_str();
const VARIABLES: &str = validation::VARIABLE_UNIQUENESS.as_str();
const VARIABLE_TYPE: &str = validation::VARIABLES_ARE_INPUT_TYPES.as_str();

/// The schema the documents of these tests are of.
const SHOP: &str = "\
const PAGE: i32 = 20\n\
directive @on_variable(of: string) on VARIABLE_DEFINITION\n\
directive @on_field on FIELD\n\
directive @tagged(type: TypeRef!) on OBJECT\n\
type Query { products(first: i32! = PAGE, by: Find): Page<Product>! }\n\
type Page<T> { next: string  items: [T!]! }\n\
type Product { id: id!  stock: HashMap<string, Stock!>! }\n\
type Stock { count: u32! }\n\
input ByName { name: string! }\n\
input Meta { type: TypeRef! }\n\
union Find = ByName | id\n\
type Mutation { rate: i32 }\n\
type Subscription { rated: i32 }\n";

/// The analysis of `files`, the files of a `std` root package of the layout `layout`.
fn analyze_files(layout: Layout, files: &[(&str, &str)]) -> Analysis {
  let root: Package<&str> = Package::new("app", layout, Tier::Std).with_files(
    files
      .iter()
      .map(|&(path, text)| SourceFile::new(path, text)),
  );
  analyze(&root, &[], &Limits::new(), &Options::new())
}

/// The analysis of `document` beside [`SHOP`], in one module.
fn shop(document: &str) -> Analysis {
  analyze_files(
    Layout::Flat,
    &[("shop.graphqlx", SHOP), ("z.graphqlx", document)],
  )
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

/// The definition `name` names in `namespace`.
fn named<'a>(model: &'a Model, namespace: Namespace, name: &str) -> Def<'a> {
  let def = model
    .lookup(namespace, name)
    .unwrap_or_else(|| panic!("no `{name}`"));
  model.def(def)
}

/// The names of `members`.
fn names(model: &Model, members: impl IntoIterator<Item = MemberId>) -> Vec<&str> {
  members
    .into_iter()
    .map(|member: MemberId| model.member(member).name())
    .collect()
}

/// `at`, in `text`.
fn slice(text: &str, at: Location) -> &str {
  let span = at.span().expect("a place in the file");
  &text[span.start()..span.end()]
}

/// An operation and a fragment are definitions of the module their file is in. An operation says
/// which one it is and has its variables for members; a fragment has the type it is on.
#[test]
fn an_operation_and_a_fragment_are_definitions_of_their_module() {
  let document = "\
    use ~::{Page, Product}\n\
    \"Searches.\"\n\
    query Search(\"How many.\" $first: i32! = 5, $by: ~::Find) { __typename }\n\
    mutation Rate { __typename }\n\
    subscription Rated { __typename }\n\
    \"What a list shows.\"\n\
    fragment Listed on Page<Product> { __typename }\n";
  let analysis = analyze_files(
    Layout::Directory,
    &[
      ("shop.graphqlx", SHOP),
      ("queries/search.graphqlx", document),
    ],
  );
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let module = model
    .module_by_path("^::app::queries")
    .expect("the directory is a module");
  let kinds: Vec<(DefKind, &str)> = model
    .module(module)
    .defs()
    .into_iter()
    .map(|def: DefId| (model.def(def).kind(), model.def(def).name()))
    .collect();
  assert_eq!(
    kinds,
    [
      (DefKind::Operation, "Search"),
      (DefKind::Operation, "Rate"),
      (DefKind::Operation, "Rated"),
      (DefKind::Fragment, "Listed"),
    ]
  );

  let search = named(model, Namespace::Operation, "query ^::app::queries::Search");
  assert_eq!(search.operation(), Some(RootOperation::Query));
  assert_eq!(search.condition(), None);
  assert_eq!(slice(document, search.location()), "Search");
  assert_eq!(
    search.description().map(|text| text.text()),
    Some("Searches.")
  );
  let variables: Vec<MemberId> = search.variables().into_iter().collect();
  assert_eq!(names(model, variables.iter().copied()), ["first", "by"]);
  let first = model.member(variables[0]);
  assert_eq!(first.kind(), MemberKind::Variable);
  assert_eq!(slice(document, first.location()), "$first");
  assert_eq!(
    slice(document, first.extent()),
    "\"How many.\" $first: i32! = 5"
  );
  assert_eq!(
    first.description().map(|text| text.text()),
    Some("How many.")
  );
  let default = model.value(first.default().expect("a default"));
  assert!(matches!(default.kind(), ValueKind::Int(int) if int.to_i128() == Some(5)));

  for (name, operation) in [
    ("mutation ^::app::queries::Rate", RootOperation::Mutation),
    (
      "subscription ^::app::queries::Rated",
      RootOperation::Subscription,
    ),
  ] {
    let def = named(model, Namespace::Operation, name);
    assert_eq!(def.operation(), Some(operation));
    assert!(def.variables().is_empty());
    assert_eq!(model.canonical_name(def.id()).to_string(), name);
  }

  let listed = named(model, Namespace::Type, "^::app::queries::Listed");
  assert_eq!(
    (listed.kind(), listed.operation()),
    (DefKind::Fragment, None)
  );
  let condition = listed.condition().expect("the type it is on");
  assert_eq!(
    slice(document, model.type_expr(condition).location()),
    "Page<Product>"
  );
  let TyKind::Named(page) = model.ty(model.type_expr(condition).ty()).kind() else {
    panic!("`Page<Product>` is a named type");
  };
  assert_eq!(model.def(page.def()).name(), "Page");
}

/// An operation is found under its own keyword, in its own namespace, and in no other.
#[test]
fn an_operation_is_looked_up_by_its_keyword() {
  let analysis = shop("query Product { __typename }");
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let model = analysis.model();
  let of = |namespace: Namespace, name: &str| {
    model
      .lookup(namespace, name)
      .map(|def: DefId| model.def(def).kind())
  };
  let (types, operations) = (Namespace::Type, Namespace::Operation);
  assert_eq!(of(types, "^::app::Product"), Some(DefKind::Object));
  assert_eq!(
    of(operations, "query ^::app::Product"),
    Some(DefKind::Operation)
  );
  for name in [
    "^::app::Product",
    "mutation ^::app::Product",
    "query ^::app::Page",
    "query  ^::app::Product",
    "query",
  ] {
    assert_eq!(of(operations, name), None, "{name}");
  }
}

/// A module's operations are named apart from its types and its directives; its fragments are named
/// among its types, and the type keeps the name wherever the two stand.
#[test]
fn which_names_stand_in_each_others_way() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    // An operation in nobody's way but another operation's.
    ("query Product { __typename }", &[]),
    ("query on_field { __typename }", &[]),
    (
      "query Card { __typename } fragment Card on Product { __typename }",
      &[],
    ),
    (
      "mod inner { query Q { __typename } } query Q { __typename }",
      &[],
    ),
    ("mod Q {} query Q { __typename }", &[]),
    (
      "query Q { __typename } mutation Q { __typename }",
      &[(OPERATIONS, "Q")],
    ),
    (
      "query Q { __typename } query Q { __typename } query Q { __typename }",
      &[(OPERATIONS, "Q"), (OPERATIONS, "Q")],
    ),
    // A fragment beside a type, a constant and another fragment.
    (
      "fragment Product on Product { __typename }",
      &[(DUPLICATE_TYPE, "Product")],
    ),
    (
      "fragment New on New { __typename } type New { a: Int }",
      &[(DUPLICATE_TYPE, "New")],
    ),
    (
      "fragment PAGE on Product { __typename }",
      &[(DUPLICATE_TYPE, "PAGE")],
    ),
    (
      "fragment F on Product { __typename } fragment F on Stock { __typename }",
      &[(FRAGMENTS, "F")],
    ),
    (
      "mod inner { use ..::{Product} fragment F on Product { __typename } } \
       fragment F on Product { __typename }",
      &[],
    ),
    // A module's name is a type's in its parent, and so a fragment's.
    (
      "mod cards {} fragment cards on Product { __typename }",
      &[(MODULE_TYPE, "cards")],
    ),
    // Introspection reserves the names of types, and of no operation and no fragment.
    (
      "query __Q { __typename } fragment __F on Product { __typename }",
      &[],
    ),
    ("type __T { a: Int }", &[(RESERVED_TYPE, "__T")]),
    // The prelude's names are not a module's.
    ("fragment i8 on Product { __typename }", &[(SHADOWED, "i8")]),
  ];
  for &(document, expected) in rows {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), expected, "{document}");
  }
}

/// The type binds a name that a fragment has too, so nothing else in the program changes its
/// meaning; and the report names both.
#[test]
fn a_type_keeps_its_name_beside_a_fragment() {
  // The fragment stands first, in the first file.
  let document = "fragment Product on Product { __typename }";
  let analysis = analyze_files(
    Layout::Flat,
    &[("a.graphqlx", document), ("shop.graphqlx", SHOP)],
  );
  let reports: Vec<&Diagnostic> = analysis.diagnostics().iter().collect();
  let [report] = reports[..] else {
    panic!("one report: {reports:#?}");
  };
  assert_eq!(report.code(), schema::DUPLICATE_TYPE_NAME);
  assert_eq!(slice(document, report.primary()), "Product");
  assert_eq!(
    report.to_string(),
    "the fragment `Product` has the name of a type of this module"
  );
  assert!(
    report
      .help()
      .is_some_and(|help| help.contains("ProductCard")),
    "{report:#?}"
  );
  let label = report.labels_iter().next().expect("a label at the type");
  assert_eq!(slice(SHOP, label.location()), "Product");
}

/// A `use` item brings a fragment as it brings a type, and no path names an operation.
#[test]
fn a_fragment_is_brought_by_use_and_an_operation_is_not() {
  let cards = "use ~::{Product}  fragment Card on Product { __typename }  query Q { __typename }";
  for (document, expected) in [
    ("use ~::cards::{Card}", &[][..]),
    ("use ~::cards::{Card as Shown}", &[]),
    ("use ~::cards::*", &[]),
    ("use ~::cards::{Q}", &[(UNRESOLVED, "Q")]),
  ] {
    let analysis = analyze_files(
      Layout::Directory,
      &[
        ("shop.graphqlx", SHOP),
        ("cards/cards.graphqlx", cards),
        ("queries/q.graphqlx", document),
      ],
    );
    assert_eq!(reported(&analysis, document), expected, "{document}");
  }
}

/// A fragment is no type: where one is wanted its name is refused, with what it is.
#[test]
fn a_fragment_is_refused_where_a_type_is_wanted() {
  let cards = "fragment Card on Product { __typename } ";
  for (rest, at) in [
    ("type A { f: Card }", "Card"),
    ("type A { f(a: [Card!]): Int }", "Card"),
    ("type A { f: Page<Card> }", "Card"),
    ("fragment F on Card { __typename }", "Card"),
    ("query Q($a: Card) { __typename }", "Card"),
    ("union U = Product | Card", "Card"),
    ("extend type Card { a: Int }", "Card"),
    ("type A implements Card { a: Int }", "Card"),
    ("type A @tagged(type: Card) { a: Int }", "Card"),
    ("type C = Card", "Card"),
  ] {
    let document = format!("{cards}{rest}");
    let analysis = shop(&document);
    let reports: Vec<&Diagnostic> = analysis.diagnostics().iter().collect();
    let [report] = reports[..] else {
      panic!("{document}: one report: {reports:#?}");
    };
    assert_eq!(slice(&document, report.primary()), at, "{document}");
    assert!(
      report.to_string().contains("a fragment"),
      "{document}: {report}"
    );
  }
}

/// A fragment that takes a type's name in a module of its own hides the type from its own condition.
#[test]
fn a_fragment_hides_a_type_that_is_brought_from_its_own_condition() {
  let document = "use ~::*  fragment Product on Product { __typename }";
  let analysis = analyze_files(
    Layout::Directory,
    &[("shop.graphqlx", SHOP), ("cards/a.graphqlx", document)],
  );
  assert_eq!(reported(&analysis, document), [(UNDEFINED_TYPE, "Product")]);
  let report = analysis.diagnostics().iter().next().expect("one report");
  assert_eq!(
    report.to_string(),
    "`Product` names a fragment, where a type is wanted"
  );
  // The fragment is there, and its condition names nothing.
  let model = analysis.model();
  let card = named(model, Namespace::Type, "^::app::cards::Product");
  assert_eq!(card.kind(), DefKind::Fragment);
  let condition = card.condition().expect("it is written");
  assert!(matches!(
    model.ty(model.type_expr(condition).ty()).kind(),
    TyKind::Unresolved
  ));
}

/// A name that is misspelt is answered with a type's, and no fragment is offered for one.
#[test]
fn no_fragment_is_offered_where_a_type_is_misspelt() {
  // As near as the type's name, and before it in the alphabet.
  let document = "fragment Atok on Stock { __typename } type A { f: Stok }";
  let analysis = shop(document);
  let report = analysis.diagnostics().iter().next().expect("one report");
  assert_eq!(slice(document, report.primary()), "Stok");
  let help = report.help().unwrap_or_default();
  assert!(help.contains("did you mean `Stock`?"), "{report:#?}");
}

/// An operation has a name.
#[test]
fn an_operation_without_a_name_is_reported_at_its_keyword() {
  let document = "query { __typename } mutation($a: Nothing) { __typename } type A { a: Int }";
  let analysis = shop(document);
  assert_eq!(
    reported(&analysis, document),
    [(UNNAMED, "query"), (UNNAMED, "mutation")]
  );
  let texts: Vec<(String, Option<&str>)> = analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| (report.to_string(), report.help()))
    .collect();
  assert_eq!(
    texts,
    [
      (
        String::from("this query has no name"),
        Some("write `query Name { .. }`: the name is what a program calls it by")
      ),
      (
        String::from("this mutation has no name"),
        Some("write `mutation Name { .. }`: the name is what a program calls it by")
      ),
    ]
  );
  // The rest of the file is there.
  let model = analysis.model();
  assert!(model.lookup(Namespace::Type, "^::app::A").is_some());
}

/// Type parameters have no meaning on an operation and on a fragment, nor has a `where` clause: each
/// is refused with a word, once, and no name in it is looked for.
#[test]
fn type_parameters_and_a_where_clause_are_refused() {
  for (document, code, at) in [
    ("query Q<T>($p: T, $q: U) { __typename }", GENERIC, "<T>"),
    ("fragment F<T> on Page<T> { __typename }", GENERIC, "<T>"),
    ("fragment<T> F<T> on Page<T> { __typename }", GENERIC, "<T>"),
    (
      "query Q<T>($p: T) where T: Nothing { __typename }",
      GENERIC,
      "<T>",
    ),
    (
      "query Q where T: Nothing { __typename }",
      INVALID_BOUND,
      "where T: Nothing",
    ),
    (
      "fragment F on Product where T: Nothing { __typename }",
      INVALID_BOUND,
      "where T: Nothing",
    ),
  ] {
    let analysis = shop(document);
    assert_eq!(reported(&analysis, document), [(code, at)], "{document}");
  }
  // What stands beside the clause is lowered; of a generic one the name alone is there.
  let analysis = shop(
    "query Q($p: i32) where T: Nothing { __typename } fragment F<T> on Page<T> { __typename }",
  );
  let model = analysis.model();
  let q = named(model, Namespace::Operation, "query ^::app::Q");
  assert_eq!(names(model, q.variables()), ["p"]);
  let f = named(model, Namespace::Type, "^::app::F");
  assert_eq!((f.condition(), f.has_errors()), (None, true));
}

/// What a `where` clause on an operation or on a fragment names is no part of the model, whether it
/// names something or not: the clause is refused as one, and a walk comes to nothing in it.
#[test]
fn nothing_of_a_refused_clause_is_in_the_model() {
  struct Reached<'t> {
    document: &'t str,
    types: Vec<&'t str>,
  }
  impl Visitor for Reached<'_> {
    fn type_expr(&mut self, cx: &mut Cx<'_>, ty: TypeExprId) {
      let at = cx.model().type_expr(ty).location();
      if cx.sources().source(SourceId::new(at.source())).len() == self.document.len() {
        assert_ne!(cx.site(), Some(Site::Bound));
        self.types.push(slice(self.document, at));
      }
    }
  }
  for (document, clause, types) in [
    (
      "query Q where Nothing: Nowhere { __typename }",
      "where Nothing: Nowhere",
      &[][..],
    ),
    (
      "fragment F on Stock where Nothing: Nowhere, Find: Product { __typename }",
      "where Nothing: Nowhere, Find: Product",
      &["Stock"],
    ),
  ] {
    let analysis = shop(document);
    assert_eq!(
      reported(&analysis, document),
      [(INVALID_BOUND, clause)],
      "{document}"
    );
    let mut reached = Reached {
      document,
      types: Vec::new(),
    };
    assert!(visit(&analysis, Packages::Supplied, &mut reached).is_empty());
    assert_eq!(reached.types, types, "{document}");
  }
}

/// A variable's type, default and directives are held as an argument's are.
#[test]
fn a_variable_is_judged_as_an_argument_is() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    (
      "query Q($a: i32, $b: [Find!]!, $c: Meta2) { __typename } input Meta2 { a: Int }",
      &[],
    ),
    (
      "query Q($a: HashMap<string, u8!>! = map!{\"a\" => 1}) { __typename }",
      &[],
    ),
    ("query Q($a: i32! = PAGE) { __typename }", &[]),
    ("query Q($by: Find = { name: \"tea\" }) { __typename }", &[]),
    // The name.
    (
      "query Q($a: i32, $b: i32, $a: string) { __typename }",
      &[(VARIABLES, "$a")],
    ),
    // The type.
    (
      "query Q($a: Product) { __typename }",
      &[(VARIABLE_TYPE, "Product")],
    ),
    (
      "query Q($a: [Page<Product>!]!) { __typename }",
      &[(VARIABLE_TYPE, "Page<Product>!")],
    ),
    (
      "query Q($a: HashMap<string, Stock>) { __typename }",
      &[(VARIABLE_TYPE, "Stock")],
    ),
    (
      "query Q($a: Nothing) { __typename }",
      &[(UNDEFINED_TYPE, "Nothing")],
    ),
    (
      "query Q($a: TypeRef) { __typename }",
      &[(TYPEREF, "TypeRef")],
    ),
    (
      "query Q($a: [Meta!]) { __typename }",
      &[(TYPEREF, "[Meta!]")],
    ),
    // The default.
    (
      "query Q($a: i32 = \"a\") { __typename }",
      &[(INVALID_DEFAULT, "\"a\"")],
    ),
    ("query Q($a: u8 = 300) { __typename }", &[(OVERFLOW, "300")]),
    // Its directives.
    (
      "query Q($a: i32 @on_variable(of: \"a\")) { __typename }",
      &[],
    ),
    (
      "query Q($a: i32 @on_field) { __typename }",
      &[(LOCATION, "@on_field")],
    ),
    // `core`'s own say that of a field's type or of an argument's, and nothing more of a variable's.
    (
      "query Q($a: i32 @heap) { __typename }",
      &[(LOCATION, "@heap")],
    ),
    (
      "query Q($a: i32 @repr(lang: \"rust\", type: \"i32\", for: i32)) { __typename }",
      &[(LOCATION, "@repr")],
    ),
    (
      "query Q($a: i32 @nothing) { __typename }",
      &[(UNDEFINED_DIRECTIVE, "nothing")],
    ),
    (
      "query Q($a: i32 @on_variable @on_variable) { __typename }",
      &[(REPEATED, "@on_variable")],
    ),
  ];
  for &(document, expected) in rows {
    let analysis = shop(document);
    let found: Vec<(&str, &str)> = reported(&analysis, document)
      .into_iter()
      .map(|(code, at)| (code, at.trim_start_matches('@')))
      .collect();
    let expected: Vec<(&str, &str)> = expected
      .iter()
      .map(|&(code, at)| (code, at.trim_start_matches('@')))
      .collect();
    assert_eq!(found, expected, "{document}: {:#?}", analysis.diagnostics());
  }
}

/// None of the language's own directives may stand on a variable, and each that does is told once, by
/// its location: what else is said of it where it may stand is not said there.
#[test]
fn a_directive_of_the_languages_own_is_told_once_on_a_variable() {
  for directive in [
    "@marker",
    "@set",
    "@map",
    "@extern(lang: \"rust\", type: \"A\")",
    "@repr(lang: \"rust\", type: \"A\") @repr(lang: \"rust\", type: \"B\")",
    "@heap",
    "@skip(if: true)",
    "@include(if: true)",
    "@deprecated",
    "@specifiedBy(url: \"a\")",
    "@oneOf",
  ] {
    let document = format!("query Q($a: i32! {directive}) {{ __typename }}");
    let analysis = shop(&document);
    for (code, _) in reported(&analysis, &document) {
      assert_eq!(code, LOCATION, "{directive}: {:#?}", analysis.diagnostics());
    }
    let count = directive.matches('@').count();
    assert_eq!(analysis.diagnostics().iter().count(), count, "{directive}");
  }
}

/// The words of a variable's reports name it with its `$` and its operation.
#[test]
fn a_variables_reports_name_it() {
  for (document, says) in [
    (
      "query Q($a: i32, $a: i32) { __typename }",
      "`Q` declares the variable `$a` again",
    ),
    (
      "query Q($a: Product) { __typename }",
      "the variable `$a` of `Q`",
    ),
    (
      "query Q($a: Meta) { __typename }",
      "the variable `$a` of `Q` takes a value that can hold the input field `type` of `Meta`",
    ),
    (
      "query Q($a: i32 @on_variable @on_variable) { __typename }",
      "applied to the variable `$a` of `Q` again",
    ),
  ] {
    let analysis = shop(document);
    let report = analysis.diagnostics().iter().next().expect("one report");
    assert!(report.to_string().contains(says), "{document}: {report}");
  }
}

/// A primitive that a document alone writes is there: in a variable's type, in its default's suffix
/// and in the type a fragment is on.
#[test]
fn a_document_writes_the_primitives_it_names() {
  for (document, primitive) in [
    ("query Q($a: i16) { __typename }", "^::core::i16"),
    ("query Q($a: [u64!]) { __typename }", "^::core::u64"),
    ("fragment F on Page<i128> { __typename }", "^::core::i128"),
  ] {
    let analysis = shop(document);
    assert!(
      analysis
        .model()
        .lookup(Namespace::Type, primitive)
        .is_some(),
      "{document}: {:#?}",
      analysis.diagnostics()
    );
    assert!(
      shop("")
        .model()
        .lookup(Namespace::Type, primitive)
        .is_none()
    );
  }
}

/// An operation is the root package's; a fragment may stand in a library.
#[test]
fn an_operation_in_a_dependency_is_refused() {
  let library = "type Thing { a: Int } fragment Part on Thing { __typename } \
                 query Q { __typename } mutation M { __typename }";
  let dependency: Package<&str> = Package::new("lib", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("lib.graphqlx", library)]);
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_dependencies(["lib"])
    .with_files([SourceFile::new(
      "app.graphqlx",
      "use ^::lib::{Part} type Query { a: ^::lib::Thing } query Q { __typename }",
    )]);
  let analysis = analyze(&root, &[dependency], &Limits::new(), &Options::new());
  let found: Vec<(&str, &str)> = analysis
    .diagnostics()
    .iter()
    .map(|report: &Diagnostic| (report.code().as_str(), slice(library, report.primary())))
    .collect();
  assert_eq!(found, [(OUTSIDE, "Q"), (OUTSIDE, "M")]);
  let report = analysis.diagnostics().iter().next().expect("a report");
  assert_eq!(
    report.to_string(),
    "package `lib` defines the query `Q`, and only the root package defines an operation"
  );
}

/// A definition past the limit is told by what it is.
#[test]
fn a_document_counts_against_the_limit_of_definitions() {
  for (document, what) in [
    (
      "type Query { a: Int } query Search { __typename }",
      "the operation `Search`",
    ),
    (
      "type Query { a: Int } fragment Card on Query { __typename }",
      "the fragment `Card`",
    ),
  ] {
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("a.graphqlx", document)]);
    let all = analyze(&root, &[], &Limits::new(), &Options::new());
    let count = all.model().defs().len() as u32;
    let limits = Limits::new().with_max_definitions(count - 1);
    let analysis = analyze(&root, &[], &limits, &Options::new());
    let found: Vec<(&str, String)> = analysis
      .diagnostics()
      .iter()
      .filter(|report: &&Diagnostic| report.code().as_str() == LIMIT)
      .map(|report: &Diagnostic| (report.code().as_str(), report.to_string()))
      .collect();
    let [(_, message)] = &found[..] else {
      panic!("{document}: one report: {:#?}", analysis.diagnostics());
    };
    assert!(message.starts_with(what), "{message}");
  }
}

/// A walk enters an operation's variables as members and meets the type a fragment is on.
#[test]
fn a_visitor_reaches_variables_and_conditions() {
  #[derive(Default)]
  struct Reached {
    members: Vec<String>,
    conditions: Vec<String>,
  }
  impl Visitor for Reached {
    fn enter_member(&mut self, cx: &mut Cx<'_>, member: MemberId) {
      let model = cx.model();
      if model.member(member).kind() == MemberKind::Variable {
        self.members.push(String::from(model.member(member).name()));
      }
    }

    fn type_expr(&mut self, cx: &mut Cx<'_>, ty: TypeExprId) {
      let model = cx.model();
      if cx.site() == Some(Site::TypeCondition)
        && let TyKind::Named(named) = model.ty(model.type_expr(ty).ty()).kind()
      {
        self
          .conditions
          .push(String::from(model.def(named.def()).name()));
      }
    }
  }

  let analysis = shop(
    "query Q($a: i32, $b: [string]) { __typename } fragment F on Page<Product> { __typename }",
  );
  let mut reached = Reached::default();
  let reports = visit(&analysis, Packages::Supplied, &mut reached);
  assert!(reports.is_empty());
  assert_eq!(reached.members, ["a", "b"]);
  assert_eq!(reached.conditions, ["Page", "Product"]);
}

/// A package's tier holds what its documents write, and a definition has the tier of what it writes.
#[test]
fn a_documents_types_count_for_the_tier() {
  let text = "type Query { a: i32 } type T { a: i32 }";
  for (document, expected) in [
    (
      "query Q($a: i32) { __typename } fragment F on T { __typename }",
      &[][..],
    ),
    ("query Q($a: [i32!]) { __typename }", &[(TIER, "[i32!]")]),
    // `@heap` has no meaning on a variable: it is refused there, and asks nothing of the tier.
    (
      "query Q($a: i32 @heap) { __typename }",
      &[(LOCATION, "heap")],
    ),
  ] {
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Core).with_files([
      SourceFile::new("a.graphqlx", text),
      SourceFile::new("z.graphqlx", document),
    ]);
    let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
    assert_eq!(reported(&analysis, document), expected, "{document}");
    let query = named(analysis.model(), Namespace::Operation, "query ^::app::Q");
    let listed = document.contains('[');
    assert_eq!(query.tier() == Tier::Core, !listed, "{document}");
  }
  let analysis = shop(
    "fragment F on Product { __typename } fragment G on Stock { __typename } \
     query Q($a: id) { __typename }",
  );
  let model = analysis.model();
  for (namespace, name, tier) in [
    (Namespace::Type, "^::app::F", Tier::Std),
    (Namespace::Type, "^::app::G", Tier::Core),
    (Namespace::Operation, "query ^::app::Q", Tier::Alloc),
  ] {
    assert_eq!(named(model, namespace, name).tier(), tier, "{name}");
  }
}

/// Documents change nothing of what a schema is as GraphQL.
#[cfg(feature = "validator")]
#[test]
fn a_document_is_no_part_of_the_lowered_schema() {
  use morandi::analysis::graphqlx::Lowering;
  let document = "query Q($a: i32) { __typename } fragment F on Stock { __typename }";
  let (with, without) = (shop(document), shop(""));
  assert!(with.is_ok(), "{:#?}", with.diagnostics());
  let sdl = |analysis: &Analysis| {
    let lowered = Lowering::new().lower(analysis).expect("it is GraphQL");
    String::from(lowered.sdl())
  };
  assert_eq!(sdl(&with), sdl(&without));
}
