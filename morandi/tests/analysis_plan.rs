//! The views of a document's plan, over tables written by hand: places, their cases, the sites and
//! the spreads of each, and when one of them is there.
#![cfg(all(any(feature = "std", feature = "alloc"), feature = "analysis"))]

use morandi::analysis::graphqlx::{
  Analysis, Def, DefId, IdRange, Layout, Limits, MemberId, Model, Namespace, Options, Package,
  SourceFile, Sym, Tier, TyId, analyze,
  plan::{Below, Case, Place, Site, VariableIs},
  test_support::planned,
};

/// ```graphql
/// query Q($all: bool!, $few: bool!) {
///   node {
///     id
///     ... on Product { ...Card stock @include(if: $all) { count } stock @skip(if: $few) { count } }
///   }
/// }
/// ```
const TEXT: &str = "\
type Query { node: Node }\n\
interface Node { id: id! }\n\
type Product implements Node { id: id!  name: string!  stock: [Stock!] }\n\
type Shop implements Node { id: id! }\n\
type Stock { count: i32! }\n\
fragment Card on Product { name }\n\
query Q($all: bool!, $few: bool!) {\n\
  node {\n\
    id\n\
    ... on Product { ...Card stock @include(if: $all) { count } stock @skip(if: $few) { count } }\n\
  }\n\
}\n\
query Other { __typename }\n";

fn named<'a>(model: &'a Model, name: &str) -> Def<'a> {
  let namespace = if name.contains(' ') {
    Namespace::Operation
  } else {
    Namespace::Type
  };
  let def = model
    .lookup(namespace, name)
    .unwrap_or_else(|| panic!("no `{name}`"));
  model.def(def)
}

/// The member of `members` named `name`.
fn member(model: &Model, members: IdRange<MemberId>, name: &str) -> MemberId {
  members
    .into_iter()
    .find(|&id: &MemberId| model.member(id).name() == name)
    .unwrap_or_else(|| panic!("no `{name}`"))
}

/// The field `name` of `of`, with its key and its type.
fn field(model: &Model, of: Def<'_>, name: &str) -> (Sym, MemberId, TyId) {
  let id = member(model, of.fields(), name);
  let field = model.member(id);
  let ty = model
    .type_expr(field.ty().expect("a field has a type"))
    .ty();
  (field.sym(), id, ty)
}

/// The type of the fragment's condition, `Product`.
fn product(model: &Model) -> TyId {
  let on = named(model, "^::app::Card").condition().expect("a type");
  model.type_expr(on).ty()
}

/// The analysis of [`TEXT`], with the plan of the query `Q` that stands above it.
fn analysis() -> Analysis {
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("shop.graphqlx", TEXT)]);
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  planned(analysis, |model, plan| {
    let of = |name: &str| named(model, &format!("^::app::{name}"));
    let q = named(model, "query ^::app::Q");
    // One that the query declares, and one that it does not, as in the plan of a fragment.
    let all = member(model, q.variables(), "all");
    let all = |value: bool| VariableIs::new(model.member(all).sym(), Some(all), value);
    let few = member(model, q.variables(), "few");
    let few = |value: bool| VariableIs::new(model.member(few).sym(), None, value);
    let card = of("Card");
    let (node, node_field, node_ty) = field(model, of("Query"), "node");
    let (id, id_field, id_ty) = field(model, of("Node"), "id");
    let (name, name_field, name_ty) = field(model, of("Product"), "name");
    let (stock, stock_field, stock_ty) = field(model, of("Product"), "stock");
    let (count, count_field, count_ty) = field(model, of("Stock"), "count");

    // The plan needs no type of the root here: any type of the model stands for it.
    let root = plan.push_place(q.id(), node_ty, None);
    let whole = plan.push_case(root, Some(node_ty), &[], &[]);
    let at = plan.push_site(whole, node, Some(node_field), node_ty, &[]);

    let below = plan.push_place(q.id(), node_ty, Some(at));
    let rest = plan.push_case(below, None, &[], &[]);
    let of_product = plan.push_case(
      below,
      Some(product(model)),
      &[card.condition().expect("a type")],
      &[product(model)],
    );
    plan.push_site(rest, id, Some(id_field), id_ty, &[]);
    plan.push_site(of_product, id, Some(id_field), id_ty, &[]);
    plan.push_site(of_product, name, Some(name_field), name_ty, &[]);
    let stocks = plan.push_site(
      of_product,
      stock,
      Some(stock_field),
      stock_ty,
      &[&[all(true)], &[few(false)]],
    );
    let spread = plan.push_spread(of_product, card.id(), None, &[]);
    let through = plan.push_spread(
      of_product,
      card.id(),
      Some(spread),
      &[&[all(true), few(true)]],
    );
    assert!(spread < through);

    let last = plan.push_place(q.id(), stock_ty, Some(stocks));
    let only = plan.push_case(last, None, &[], &[]);
    plan.push_site(only, count, Some(count_field), count_ty, &[]);
    let _ = plan.push_site(only, count, None, count_ty, &[]);
    plan.set_item(last, spread);
  })
}

fn keys<'a>(model: &'a Model, case: Case<'a>) -> Vec<&'a str> {
  case
    .sites()
    .into_iter()
    .map(|site| model.site(site).key())
    .collect()
}

/// Every view answers what was written, and leads to what lies above and below it.
#[test]
fn each_view_answers_what_was_written() {
  let analysis = analysis();
  let model = analysis.model();
  let q = named(model, "query ^::app::Q");
  let root: Place<'_> = model.place(q.place().expect("the query is planned"));
  assert_eq!((root.of(), root.under(), root.item()), (q.id(), None, None));
  assert_eq!(root.cases().len(), 1);

  let whole = model.case(root.cases().into_iter().next().expect("a case"));
  assert_eq!(whole.place(), root.id());
  assert!(whole.conditions().is_empty() && whole.spreads().is_empty());
  assert_eq!(keys(model, whole), ["node"]);

  let node: Site<'_> = model.site(whole.sites().into_iter().next().expect("a site"));
  assert_eq!(node.case(), whole.id());
  assert!(node.when().is_always() && node.when().ways().len() == 0);
  assert_eq!(
    node.field().map(|field| model.member(field).name()),
    Some("node")
  );
  let Below::Place(below) = node.below() else {
    panic!("a node has braces: {node:?}");
  };

  let below = model.place(below);
  assert_eq!((below.of(), below.under()), (q.id(), Some(node.id())));
  let [rest, of_product] = below.cases().into_iter().collect::<Vec<_>>()[..] else {
    panic!("two cases: {below:?}");
  };
  let (rest, of_product) = (model.case(rest), model.case(of_product));
  assert_eq!((rest.object(), rest.types()), (None, &[][..]));
  assert_eq!(keys(model, rest), ["id"]);
  assert_eq!(of_product.object(), Some(product(model)));
  assert_eq!(of_product.types(), [product(model)]);
  assert_eq!(of_product.conditions().len(), 1);
  assert_eq!(keys(model, of_product), ["id", "name", "stock"]);
}

/// A site under a condition is there in any of its ways, and each way asks all that it lists.
#[test]
fn a_condition_is_kept_as_the_ways_to_be_there() {
  let analysis = analysis();
  let model = analysis.model();
  let shown = |when: morandi::analysis::graphqlx::plan::When<'_>| -> Vec<Vec<(String, bool)>> {
    when
      .ways()
      .map(|way: &[VariableIs]| {
        way
          .iter()
          .map(|asks: &VariableIs| {
            let name = model.name(asks.name());
            assert_eq!(asks.declared().is_some(), name == "all");
            (String::from(name), asks.value())
          })
          .collect()
      })
      .collect()
  };
  let (all, few) = (String::from("all"), String::from("few"));

  let of_product = of_product(model);
  let stock = model.site(of_product.sites().into_iter().next_back().expect("a site"));
  assert!(!stock.when().is_always());
  assert_eq!(
    shown(stock.when()),
    [vec![(all.clone(), true)], vec![(few.clone(), false)]]
  );
  assert_eq!(
    format!(
      "{:?}",
      model
        .site(of_product.sites().into_iter().next().expect("a site"))
        .when()
    ),
    "Always"
  );

  let [spread, through] = of_product.spreads().into_iter().collect::<Vec<_>>()[..] else {
    panic!("two spreads: {of_product:?}");
  };
  let (spread, through) = (model.spread(spread), model.spread(through));
  assert_eq!(model.def(spread.fragment()).name(), "Card");
  assert_eq!((spread.through(), spread.case()), (None, of_product.id()));
  assert_eq!(through.through(), Some(spread.id()));
  assert_eq!(shown(through.when()), [vec![(all, true), (few, true)]]);
}

/// The second case of the place below the query's `node`.
fn of_product(model: &Model) -> Case<'_> {
  let root = model.place(
    named(model, "query ^::app::Q")
      .place()
      .expect("the query is planned"),
  );
  let whole = model.case(root.cases().into_iter().next().expect("a case"));
  let node = model.site(whole.sites().into_iter().next().expect("a site"));
  let below = model.place(*node.below().unwrap_place_ref());
  model.case(below.cases().into_iter().next_back().expect("a case"))
}

/// The place below a site says whose item it has, and `__typename` is no field.
#[test]
fn a_place_has_the_item_of_a_fragment() {
  let analysis = analysis();
  let model = analysis.model();
  let stock = model.site(
    of_product(model)
      .sites()
      .into_iter()
      .next_back()
      .expect("a site"),
  );
  let last = model.place(*stock.below().unwrap_place_ref());
  let item = model.spread(last.item().expect("a fragment's item"));
  assert_eq!(model.def(item.fragment()).name(), "Card");
  let case = model.case(last.cases().into_iter().next().expect("a case"));
  let fields: Vec<bool> = case
    .sites()
    .into_iter()
    .map(|site| model.site(site).field().is_some())
    .collect();
  assert_eq!(fields, [true, false]);
  assert!(
    case
      .sites()
      .into_iter()
      .all(|site| model.site(site).below().is_nothing())
  );
}

/// A definition that is not planned has no place, and neither has a type.
#[test]
fn what_is_not_planned_has_no_place() {
  let analysis = analysis();
  let model = analysis.model();
  let planned: Vec<DefId> = model
    .defs()
    .into_iter()
    .filter(|&def: &DefId| model.def(def).place().is_some())
    .collect();
  assert_eq!(planned, [named(model, "query ^::app::Q").id()]);
}

/// An id of another analysis is refused.
#[test]
#[should_panic(expected = "place id 0 is past the 0 places of this model")]
fn a_place_of_another_analysis_is_refused() {
  let planned = analysis();
  let place = named(planned.model(), "query ^::app::Q")
    .place()
    .expect("the query is planned");
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("shop.graphqlx", "type Query { a: i32 }")]);
  let other = analyze(&root, &[], &Limits::new(), &Options::new());
  let _ = other.model().place(place);
}
