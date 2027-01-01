use morandi_compiler::graphqlx::{Def, Lowering, Namespace, Stands, TypeExpr, schema};
use quote::ToTokens;
use syn::{Attribute, Fields, Item, parse_quote};
use tokora::diagnostic::Diagnose;
use vitrina_codegen::VariantModel;

use crate::{
  ArgumentOptions, CodegenOptions, Derives, DiagnosticKind, ExternPackage, GenCx, Generator, Plan,
  SerdeOptions,
  test_support::{analyze_with_base, generate, generate_with, run_with},
};

/// The options that waive the query root a library has not, with the switch `serde`.
fn switched(serde: SerdeOptions) -> CodegenOptions {
  CodegenOptions::new()
    .with_waived([schema::MISSING_QUERY_ROOT_OPERATION_TYPE])
    .with_serde(Some(serde))
}

fn plain() -> CodegenOptions {
  switched(SerdeOptions::new())
}

/// `tokens` with no space.
fn tight(tokens: &impl ToTokens) -> String {
  tokens.to_token_stream().to_string().replace(' ', "")
}

/// The items of the file generated for `text` under `options`, those of each module among them.
fn items(text: &str, options: &CodegenOptions) -> Vec<Item> {
  let text = format!("use ^::codegen::rust\n{text}");
  let analysis = analyze_with_base(&[("schema.graphqlx", &text)], options);
  let output = generate(&analysis, options);
  let file = output
    .file()
    .unwrap_or_else(|| panic!("no file: {:#?}", output.diagnostics()));
  flatten(syn::parse_file(file).expect("the output parses").items)
}

fn flatten(items: Vec<Item>) -> Vec<Item> {
  let mut out = Vec::new();
  for item in items {
    match item {
      Item::Mod(module) => {
        if let Some((_, items)) = module.content {
          out.extend(flatten(items));
        }
      }
      item => out.push(item),
    }
  }
  out
}

/// The attributes of serde among `attrs`, and the derives of a list, each with no space.
fn serde(attrs: &[Attribute]) -> Vec<String> {
  attrs
    .iter()
    .filter(|attr| attr.path().is_ident("serde"))
    .map(tight)
    .collect()
}

fn derives(attrs: &[Attribute]) -> String {
  attrs
    .iter()
    .filter(|attr| attr.path().is_ident("derive"))
    .map(tight)
    .collect()
}

/// The attributes and the derives of the struct or enum `name`.
fn item(items: &[Item], name: &str) -> (Vec<String>, String) {
  items
    .iter()
    .find_map(|item| match item {
      Item::Struct(item) if item.ident == name => Some((serde(&item.attrs), derives(&item.attrs))),
      Item::Enum(item) if item.ident == name => Some((serde(&item.attrs), derives(&item.attrs))),
      _ => None,
    })
    .unwrap_or_else(|| panic!("no item `{name}`"))
}

/// The attributes of serde of the field or variant `member` of the item `name`.
fn part(items: &[Item], name: &str, member: &str) -> Vec<String> {
  items
    .iter()
    .find_map(|item| match item {
      Item::Struct(item) if item.ident == name => match &item.fields {
        Fields::Named(fields) => fields
          .named
          .iter()
          .find(|field| field.ident.as_ref().is_some_and(|ident| ident == member))
          .map(|field| serde(&field.attrs)),
        _ => None,
      },
      Item::Enum(item) if item.ident == name => item
        .variants
        .iter()
        .find(|variant| variant.ident == member)
        .map(|variant| serde(&variant.attrs)),
      _ => None,
    })
    .unwrap_or_else(|| panic!("no `{name}.{member}`"))
}

#[test]
fn each_name_is_the_schemas() {
  let items = items(
    "type T { userID: ID!  name: String }\n\
     enum E { IN_PROGRESS }\n\
     input P @oneOf { byName: String }\n",
    &plain(),
  );
  assert_eq!(
    part(&items, "T", "user_id"),
    ["#[serde(rename=\"userID\")]"]
  );
  assert!(part(&items, "T", "name").is_empty());
  assert_eq!(
    part(&items, "E", "InProgress"),
    ["#[serde(rename=\"IN_PROGRESS\")]"]
  );
  assert_eq!(part(&items, "P", "ByName"), ["#[serde(rename=\"byName\")]"]);
}

#[test]
fn a_missing_field_reads_as_its_default() {
  let text = "input O { limit: Int! = 10  after: String  d: Int @rust(default: \"Some(7i32)\") }\n";
  for (options, limit, d) in [
    (
      plain().with_schema_defaults(true),
      "default_limit",
      "default_d",
    ),
    (plain(), "__default_limit", "__default_d"),
  ] {
    let items = items(text, &options);
    assert_eq!(
      part(&items, "O", "limit"),
      [format!("#[serde(default=\"super::app::O::{limit}\")]")]
    );
    assert_eq!(
      part(&items, "O", "d"),
      [format!("#[serde(default=\"super::app::O::{d}\")]")]
    );
    assert!(part(&items, "O", "after").is_empty());
  }
}

#[test]
fn a_default_whose_name_is_taken_is_kept() {
  let items = items(
    "input O { limit: Int = 10  default_limit: Int }\n",
    &plain().with_schema_defaults(true),
  );
  assert_eq!(
    part(&items, "O", "limit"),
    ["#[serde(default=\"super::app::O::__default_limit\")]"]
  );
}

#[test]
fn an_objects_default_is_not_serdes() {
  let items = items(
    "type T { limit: Int! @rust(default: \"10i32\")  after: Int @rust(default: \"Some(1i32)\") }\n",
    &plain(),
  );
  assert!(part(&items, "T", "limit").is_empty());
  assert!(part(&items, "T", "after").is_empty());
}

#[test]
fn another_serializers_derive_does_not_hide_the_switch() {
  let derives_ =
    Derives::new().with_structs([parse_quote!(Debug), parse_quote!(::rkyv::Serialize)]);
  let items = items(
    "type T<V> { userID: V! }\n",
    &plain().with_derives(derives_),
  );
  let (attrs, derived) = item(&items, "T");
  assert!(derived.contains("::rkyv::Serialize"), "{derived}");
  assert!(derived.contains("::serde::Serialize"), "{derived}");
  assert!(derived.contains("::serde::Deserialize"), "{derived}");
  assert!(!attrs.is_empty());
  assert_eq!(
    part(&items, "T", "user_id"),
    ["#[serde(rename=\"userID\")]"]
  );
}

#[test]
fn a_default_without_an_expression_is_not_lost() {
  let items = items(
    "input Range<T = Int> { max: T = 10  min: T }\n\
     input I<T = Int> { l: [T] = [1] @rust(default: \"::core::option::Option::None\") }\n",
    &plain(),
  );
  let with = ["#[serde(deserialize_with=\"::serde::Deserialize::deserialize\")]"];
  assert_eq!(part(&items, "Range", "max"), with);
  assert!(part(&items, "Range", "min").is_empty());
  assert_eq!(part(&items, "I", "l"), with);
}

/// The bound of `deserialize` on a parameter `of`, with the key traits `keys`.
fn de(of: &str, keys: &str) -> String {
  format!("{of}:::serde::Deserialize<'de>{keys}")
}

const HASHED: &str = "+::core::cmp::Eq+::core::hash::Hash";
const ORDERED: &str = "+::core::cmp::Ord";

/// The predicates of the `deserialize` bound of the item `name`.
fn bound(items: &[Item], name: &str) -> String {
  let (attrs, _) = item(items, name);
  let attr = attrs
    .iter()
    .find(|attr| attr.starts_with("#[serde(bound("))
    .unwrap_or_else(|| panic!("no bound on `{name}`: {attrs:?}"));
  let (_, after) = attr.split_once("deserialize=\"").expect("a half");
  after.split_once('"').expect("a string").0.to_owned()
}

#[test]
fn the_bounds_are_the_parameters_own() {
  let both = |of: &str| [de(of, ""), de(&format!("{of}::NonNull"), "")].join(",");
  let keyed = |of: &str, keys: &str| [de(of, keys), de(&format!("{of}::NonNull"), keys)].join(",");
  let rows: Vec<(&str, &str, String)> = vec![
    ("type P<T> { a: T }", "P", de("T", "")),
    ("type P<T> { a: T!  b: T }", "P", both("T")),
    (
      "type P<T> { a: T!  b: T }\ntype S<U> { p: P<U> }",
      "S",
      both("U"),
    ),
    (
      "type I<K, V> where K: MapKey { m: HashMap<K, V>!  k: K }",
      "I",
      format!("{},{}", keyed("K", HASHED), de("V", "")),
    ),
    (
      "type I<K, V> where K: MapKey { m: HashMap<K, V>!  k: K }\n\
       type J<K> where K: MapKey { i: I<K, Int>! }",
      "J",
      keyed("K", HASHED),
    ),
    (
      "type B<K> where K: MapKey { s: BTreeSet<K>!  k: K }",
      "B",
      keyed("K", ORDERED),
    ),
    (
      "type R<T> { v: T!  w: T  children: [R<T>!]! }",
      "R",
      both("T"),
    ),
    ("type N<T> { id: ID! }", "N", de("T", "")),
    (
      "scalar M<K, V> @extern(lang: \"rust\", type: \"::std::collections::HashMap\")\n\
       type X<K> { m: M<K, Int>! }",
      "X",
      de("K", HASHED),
    ),
    (
      "scalar M<K, V> @extern(lang: \"rust\", type: \"::std::collections::BTreeMap\")\n\
       type X<K> { m: M<K, Int>!  k: K! }",
      "X",
      keyed("K", ORDERED),
    ),
  ];
  for (text, name, expected) in rows {
    let items = items(&format!("{text}\n"), &plain());
    assert_eq!(bound(&items, name), expected, "{text}");
  }
}

#[test]
fn a_key_that_no_run_writes_is_not_asked() {
  let options = plain();
  let text = "use ^::codegen::rust\ntype L<K> where K: MapKey { s: BTreeSet<K>!  k: K }\n";
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &options);
  let model = analysis.model();
  let def = model.lookup(Namespace::Type, "^::app::L").expect("`L`");
  let left = model
    .def(def)
    .fields()
    .into_iter()
    .find(|&field| model.member(field).name() == "s")
    .expect("`L.s`");
  let mut plan = Plan::new(&analysis);
  plan.leave_out(left);
  let generator = crate::Base::new(options);
  let output = run_with(&generator, plan, &[], &analysis);
  let file = output
    .file()
    .unwrap_or_else(|| panic!("no file: {:#?}", output.diagnostics()));
  let items = flatten(syn::parse_file(file).expect("the output parses").items);
  assert_eq!(bound(&items, "L"), de("K", ""));
}

#[test]
fn a_tree_that_others_name_bounds_the_plain_parameter_alone() {
  let options =
    plain().with_extern_packages([ExternPackage::new("app", parse_quote!(::app_items))]);
  let items = items(
    "type C<T> { a: T! }\ntype H<K> where K: MapKey { m: HashMap<K, Int>! }\n",
    &options,
  );
  assert_eq!(bound(&items, "C"), de("T", ""));
  assert_eq!(bound(&items, "H"), de("K", HASHED));
}

#[test]
fn two_members_of_one_name_are_refused_at_the_later() {
  let text = "use ^::codegen::rust\n\
    mod geo { type Pin { a: Int } }\n\
    mod shop { use ^::codegen::rust\n\
      type Pin @rust(name: \"ShopPin\") { a: Int } }\n\
    union Spot = geo::Pin | shop::Pin\n";
  let options = plain();
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &options);
  let output = generate(&analysis, &options);
  assert!(output.file().is_none());
  let [report] = output.diagnostics().iter().collect::<Vec<_>>()[..] else {
    panic!("not one report: {:#?}", output.diagnostics());
  };
  assert_eq!(report.code(), DiagnosticKind::Unsupported.code());
  assert_eq!(
    report.primary().span().map(|span| span.start()),
    text.rfind("shop::Pin")
  );

  let off = options.with_serde(None);
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &off);
  let output = generate(&analysis, &off);
  assert!(output.file().is_some(), "{:#?}", output.diagnostics());
}

#[test]
fn a_union_is_tagged_by_its_types_names() {
  let items = items(
    "type User { a: Int }\ntype user_row { a: Int }\nunion U = User | user_row\n",
    &plain(),
  );
  let (attrs, _) = item(&items, "U");
  assert_eq!(attrs, ["#[serde(tag=\"__typename\")]"]);
  assert!(part(&items, "U", "User").is_empty());
  assert_eq!(
    part(&items, "U", "UserRow"),
    ["#[serde(rename=\"user_row\")]"]
  );
}

#[test]
fn an_instances_enum_has_no_bound_of_its_interface() {
  let text = "interface Edge<T> { node: T! }\ntype User { id: ID! }\n\
              type UserEdge implements Edge<User> { node: User! }\n";
  let tag = "#[serde(tag=\"__typename\")]";
  let elsewhere = SerdeOptions::new().with_path(parse_quote!(crate::serde));
  for (options, expected) in [
    (plain(), &[tag][..]),
    (
      switched(elsewhere),
      &["#[serde(crate=\"crate::serde\")]", tag],
    ),
  ] {
    let (attrs, _) = item(&items(text, &options), "EdgeUserValue");
    assert_eq!(attrs, expected);
  }
}

#[test]
fn a_member_with_no_map_is_refused() {
  for text in [
    "union E<A> = A\n",
    "type Page<T> { a: T }\ntype User { a: Int }\ntype Repo { a: Int }\n\
     union U = Page<User> | Repo\n",
    "scalar S\nunion U = S\n",
    "interface N { a: Int }\ntype T implements N { a: Int }\nunion U = N | T\n",
  ] {
    let source = format!("use ^::codegen::rust\n{text}");
    let options = plain();
    let analysis = analyze_with_base(&[("schema.graphqlx", &source)], &options);
    let output = generate(&analysis, &options);
    assert!(output.file().is_none(), "{text}");
    assert!(
      output
        .diagnostics()
        .iter()
        .any(|report| report.code() == DiagnosticKind::Unsupported.code()),
      "{text}: {:#?}",
      output.diagnostics()
    );
    let off = options.with_serde(None);
    let analysis = analyze_with_base(&[("schema.graphqlx", &source)], &off);
    let output = generate(&analysis, &off);
    assert!(
      !output
        .diagnostics()
        .iter()
        .any(|report| report.to_string().contains("__typename")),
      "{text}: {:#?}",
      output.diagnostics()
    );
  }
}

/// Each report of `text` under the switch, all `unsupported`: where it starts, and its message.
fn unwritten(text: &str) -> Vec<(usize, String)> {
  let options = plain();
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &options);
  let output = generate(&analysis, &options);
  assert!(output.file().is_none(), "{text}");
  let mut out = Vec::new();
  for report in output.diagnostics().iter() {
    assert_eq!(
      report.code(),
      DiagnosticKind::Unsupported.code(),
      "{report:#?}"
    );
    let at = report.primary().span().expect("a span").start();
    out.push((at, report.to_string()));
  }
  out
}

#[test]
fn an_input_union_is_one_key() {
  let by_name = "input ByName { name: String! }\n";
  let items = items(
    &format!("{by_name}union Filter = Int | ByName | [Int!]\n"),
    &plain(),
  );
  assert!(item(&items, "Filter").0.is_empty());
  for (variant, key) in [("Int", "int"), ("ByName", "byName"), ("IntList", "intList")] {
    assert_eq!(
      part(&items, "Filter", variant),
      [format!("#[serde(rename=\"{key}\")]")]
    );
  }

  // A scalar by Rust's name has the key and the variant that it has by GraphQL's.
  let items = self::items(
    &format!("{by_name}union Filter = i32 | f64 | bool | ByName\n"),
    &plain(),
  );
  for (variant, key) in [("Int", "int"), ("Float", "float"), ("Boolean", "boolean")] {
    assert_eq!(
      part(&items, "Filter", variant),
      [format!("#[serde(rename=\"{key}\")]")]
    );
  }

  let alone = "union IdOrSlug = ID | String\n";
  let nested =
    format!("{by_name}input ById {{ id: ID! }}\nunion In = Int | ById\nunion Out = In | ByName\n");
  for (text, at, part) in [
    (alone.to_owned(), "IdOrSlug", "nothing in `IdOrSlug` says"),
    (
      format!("{alone}input Find {{ by: IdOrSlug }}\n"),
      "IdOrSlug",
      "nothing in `IdOrSlug` says",
    ),
    (nested, "In | ByName", "form is flat"),
    (
      String::from("type User { a: Int }\nunion U = User | Int\n"),
      "Int\n",
      "`__typename`",
    ),
  ] {
    let reports = unwritten(&text);
    let [(found, message)] = reports.as_slice() else {
      panic!("{text}: not one report: {reports:#?}");
    };
    let expected = if at == "Int\n" {
      text.rfind(at)
    } else {
      text.find(at)
    };
    assert_eq!(Some(*found), expected, "{text}");
    assert!(message.contains(part), "{text}: {message}");
  }
}

/// The base, but for the variant `Int`, which is named `Whole`.
struct Whole(CodegenOptions);

impl Generator for Whole {
  type Options = CodegenOptions;

  fn options(&self) -> &CodegenOptions {
    &self.0
  }

  fn union_member(
    &self,
    cx: &mut GenCx<'_, '_>,
    owner: Def<'_>,
    member: TypeExpr<'_>,
  ) -> Option<VariantModel> {
    let mut variant = cx.default_union_member(self, owner, member)?;
    if variant.ident() == "Int" {
      variant.set_ident(parse_quote!(Whole));
    }
    Some(variant)
  }
}

#[test]
fn a_key_is_the_schemas_name() {
  let text = "use ^::codegen::rust\n\
              input ByName @rust(name: \"NameFilter\") { name: String! }\n\
              union Filter = Int | ByName\n";
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &plain());
  let output = generate_with(&Whole(plain()), &analysis);
  let file = output
    .file()
    .unwrap_or_else(|| panic!("no file: {:#?}", output.diagnostics()));
  let items = flatten(syn::parse_file(file).expect("the output parses").items);
  assert_eq!(
    part(&items, "Filter", "Whole"),
    ["#[serde(rename=\"int\")]"]
  );
  assert_eq!(
    part(&items, "Filter", "NameFilter"),
    ["#[serde(rename=\"byName\")]"]
  );
}

#[test]
fn one_half_can_be_turned_off() {
  let items = items(
    "type P<T> { a: T }\n",
    &switched(SerdeOptions::new().with_deserialize(false)),
  );
  let (attrs, derived) = item(&items, "P");
  assert!(derived.contains("::serde::Serialize"), "{derived}");
  assert!(!derived.contains("Deserialize"), "{derived}");
  assert_eq!(
    attrs,
    ["#[serde(bound(serialize=\"T:::serde::Serialize\"))]"]
  );
}

#[test]
fn another_path_is_written_everywhere() {
  let items = items(
    "input Range<T = Int> { max: T = 10 }\n",
    &switched(SerdeOptions::new().with_path(parse_quote!(::my::serde))),
  );
  let (attrs, derived) = item(&items, "Range");
  assert!(derived.contains("::my::serde::Serialize"), "{derived}");
  assert!(
    attrs.contains(&String::from("#[serde(crate=\"::my::serde\")]")),
    "{attrs:?}"
  );
  assert!(bound(&items, "Range").starts_with("T:::my::serde::Deserialize<'de>"));
  assert_eq!(
    part(&items, "Range", "max"),
    ["#[serde(deserialize_with=\"::my::serde::Deserialize::deserialize\")]"]
  );
}

#[test]
fn a_downstreams_own_derives_get_no_names_or_bounds() {
  let derives_ = Derives::new().with_structs([
    parse_quote!(::serde::Serialize),
    parse_quote!(::serde::Deserialize),
  ]);
  let options = CodegenOptions::new()
    .with_waived([schema::MISSING_QUERY_ROOT_OPERATION_TYPE])
    .with_derives(derives_);
  let items = items("type T<V> { userID: V! }\n", &options);
  assert!(item(&items, "T").0.is_empty());
  assert!(part(&items, "T", "user_id").is_empty());
}

#[test]
fn two_implementors_of_one_name_are_refused() {
  let text = "use ^::codegen::rust\n\
    interface Node { a: Int }\n\
    mod geo { type Pin implements ~::Node { a: Int } }\n\
    mod shop { use ^::codegen::rust\n\
      type Pin implements ~::Node @rust(name: \"ShopPin\") { a: Int } }\n";
  let options = plain();
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &options);
  let output = generate(&analysis, &options);
  assert!(output.file().is_none());
  let report = output
    .diagnostics()
    .iter()
    .find(|report| report.to_string().contains("are tagged `Pin`"))
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  assert_eq!(report.code(), DiagnosticKind::Unsupported.code());
  assert!(report.primary().span().map(|span| span.start()) >= text.find("mod shop"));

  let off = options.with_serde(None);
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &off);
  let output = generate(&analysis, &off);
  assert!(output.file().is_some(), "{:#?}", output.diagnostics());
}

#[test]
fn the_declaring_types_bounds_are_not_its_arguments() {
  let options = plain().with_arguments(Some(ArgumentOptions::new()));
  let items = items(
    "type Page<T> { v: T  n(a: Int, inOrder: Int! = 1): Int }\n",
    &options,
  );
  bound(&items, "Page");
  let (attrs, derives) = item(&items, "PageNArgs");
  assert!(attrs.is_empty(), "{attrs:?}");
  assert!(
    derives.contains("::serde::Serialize") && derives.contains("::serde::Deserialize"),
    "{derives}"
  );
  // The schema's name, and the default that a missing value reads as.
  let attrs = part(&items, "PageNArgs", "in_order").concat();
  assert!(attrs.contains("rename=\"inOrder\""), "{attrs}");
  assert!(
    attrs.contains("default=\"super::app::PageNArgs::__default_in_order\""),
    "{attrs}"
  );
}

/// The options with the JSON of the lowered schema.
fn lowered() -> CodegenOptions {
  switched(SerdeOptions::new().with_lowered_form(true))
}

/// `form` with each `W` in it as the path of the client crate's module, and the paths of the wrappers
/// as the output writes them.
fn form(form: &str) -> String {
  let form = form
    .replace("W::", "::morandi_client::wire::")
    .replace("Option<", "::core::option::Option<")
    .replace("Vec<", "::std::vec::Vec<");
  format!("#[serde(with=\"::morandi_client::wire::As::<{form}>\")]")
}

const DEFAULT: &str = "#[serde(default)]";

#[test]
fn a_wide_integer_has_the_form_of_text() {
  let items = items(
    "type Key = u64\n\
     type T {\n\
       a: i64!  b: u64  c: [i128!]!  d: [u64]  e: Int!  f: u32!  g: Key!\n\
     }\n",
    &lowered(),
  );
  assert_eq!(part(&items, "T", "a"), [form("W::Text")]);
  assert_eq!(
    part(&items, "T", "b"),
    [String::from(DEFAULT), form("Option<W::Text>")]
  );
  assert_eq!(part(&items, "T", "c"), [form("Vec<W::Text>")]);
  assert_eq!(
    part(&items, "T", "d"),
    [String::from(DEFAULT), form("Option<Vec<Option<W::Text>>>")]
  );
  assert!(part(&items, "T", "e").is_empty());
  assert!(part(&items, "T", "f").is_empty());
  assert_eq!(part(&items, "T", "g"), [form("W::Text")]);
}

#[test]
fn a_map_has_the_form_of_its_entries() {
  let items = items(
    "type T {\n\
       a: HashMap<string, Int!>!\n\
       b: HashMap<u64, [i64!]!>\n\
       c: HashMap<string, HashMap<string, u64!>!>!\n\
     }\n",
    &lowered(),
  );
  assert_eq!(
    part(&items, "T", "a"),
    [form("W::Entries<W::Same,W::Same>")]
  );
  assert_eq!(
    part(&items, "T", "b"),
    [
      String::from(DEFAULT),
      form("Option<W::Entries<W::Text,Vec<W::Text>>>")
    ]
  );
  assert_eq!(
    part(&items, "T", "c"),
    [form("W::Entries<W::Same,W::Entries<W::Same,W::Text>>")]
  );
}

#[test]
fn a_set_has_a_form_where_its_members_have_one() {
  let items = items(
    "type T { a: HashSet<u64>!  b: HashSet<string>! }\n",
    &lowered(),
  );
  assert_eq!(part(&items, "T", "a"), [form("W::Members<W::Text>")]);
  assert!(part(&items, "T", "b").is_empty());
}

#[test]
fn an_inputs_default_stays_beside_its_form() {
  let items = items(
    "input I { first: i64! = 10  max: u64 = 5  by: HashMap<string, i64!> }\n",
    &lowered(),
  );
  let default = |of: &str| format!("#[serde(default=\"super::app::I::__default_{of}\")]");
  assert_eq!(
    part(&items, "I", "first"),
    [default("first"), form("W::Text")]
  );
  assert_eq!(
    part(&items, "I", "max"),
    [default("max"), form("Option<W::Text>")]
  );
  assert_eq!(
    part(&items, "I", "by"),
    [
      String::from(DEFAULT),
      form("Option<W::Entries<W::Same,W::Text>>")
    ]
  );
}

/// serde takes one function for a field, and that of a form makes a missing field an error by itself.
#[test]
fn a_default_that_the_item_cannot_hold_is_still_an_error() {
  let items = items(
    "input I<T = Int> {\n\
       l: HashMap<u64, T> = map!{1 => 1} @rust(default: \"::core::option::Option::None\")\n\
     }\n",
    &lowered(),
  );
  assert_eq!(
    part(&items, "I", "l"),
    [form("Option<W::Entries<W::Text,W::Same>>")]
  );
}

#[test]
fn a_presence_keeps_its_attribute() {
  let text = "input P { limit: u64 @rust(presence: true) }\n";
  let before = part(&items(text, &plain()), "P", "limit");
  let after = part(&items(text, &lowered()), "P", "limit");
  let with = form("::vitrina::Presence<W::Text>");
  assert_eq!(after, [before, vec![with]].concat());
}

#[test]
fn a_variant_has_the_form_of_its_payload() {
  let items = items(
    "input K @oneOf { id: u64  name: String }\n\
     input ByName { name: String! }\n\
     union F = u64 | ByName\n",
    &lowered(),
  );
  assert_eq!(part(&items, "K", "Id").last(), Some(&form("W::Text")));
  assert!(
    !part(&items, "K", "Name")
      .iter()
      .any(|it| it.contains("wire"))
  );
  assert_eq!(part(&items, "F", "U64").last(), Some(&form("W::Text")));
  assert!(
    !part(&items, "F", "ByName")
      .iter()
      .any(|it| it.contains("wire"))
  );
}

#[test]
fn an_argument_that_a_generic_item_cannot_see_is_refused() {
  let text = "type Page<T> { items: [T!]! }\ntype Q { p: Page<u64>!  q: Page<Int>! }\n";
  let options = lowered();
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &options);
  let output = generate(&analysis, &options);
  assert!(output.file().is_none());
  let reports: Vec<_> = output.diagnostics().iter().collect();
  assert_eq!(reports.len(), 1, "{reports:#?}");
  assert_eq!(reports[0].code(), DiagnosticKind::Unsupported.code());
  assert_eq!(
    reports[0].primary().span().map(|span| span.start()),
    text.find("p: Page")
  );

  let options = plain();
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &options);
  assert!(generate(&analysis, &options).file().is_some());
}

#[test]
fn a_form_has_one_half_where_the_switch_has_one() {
  let text = "type T { a: u64 }\n";
  for (serde, attrs) in [
    (
      SerdeOptions::new().with_deserialize(false),
      vec![
        "#[serde(serialize_with=\"::morandi_client::wire::As::<::core::option::Option<::morandi_client::wire::Text>>::serialize\")]",
      ],
    ),
    (
      SerdeOptions::new().with_serialize(false),
      vec![
        DEFAULT,
        "#[serde(deserialize_with=\"::morandi_client::wire::As::<::core::option::Option<::morandi_client::wire::Text>>::deserialize\")]",
      ],
    ),
  ] {
    let items = items(text, &switched(serde.with_lowered_form(true)));
    assert_eq!(part(&items, "T", "a"), attrs);
  }
}

#[test]
fn the_client_crate_is_reached_by_its_path() {
  let options = lowered().with_client(parse_quote!(::my::client));
  let items = items("type T { a: u64!  b: HashMap<string, Int!>! }\n", &options);
  for field in ["a", "b"] {
    let attrs = part(&items, "T", field).concat();
    assert!(attrs.contains("::my::client::wire::"), "{attrs}");
    assert!(!attrs.contains("morandi_client"), "{attrs}");
  }
}

/// Which integers are strings, and how an entry's fields are called, are the lowering's to say.
#[test]
fn the_lowering_says_the_same() {
  for width in [8, 16, 32, 64, 128] {
    for sign in ["i", "u"] {
      let int = format!("{sign}{width}");
      let options = lowered();
      let text = format!("use ^::codegen::rust\ntype Query {{ x: {int}! }}\n");
      let analysis = analyze_with_base(&[("schema.graphqlx", &text)], &options);
      let schema = Lowering::new().lower(&analysis).expect("it lowers");
      let as_text = schema.sdl().contains("written as a string");
      let items = items(&format!("type Query {{ x: {int}! }}\n"), &options);
      let with = [form("W::Text")];
      let expected: &[String] = if as_text { &with } else { &[] };
      assert_eq!(part(&items, "Query", "x"), expected, "{int}");
    }
  }

  let options = lowered();
  let analysis = analyze_with_base(
    &[(
      "schema.graphqlx",
      "use ^::codegen::rust\ntype Query { m: HashMap<string, i64!>! }\n",
    )],
    &options,
  );
  let schema = Lowering::new().lower(&analysis).expect("it lowers");
  let entry = schema
    .types()
    .find(|ty| matches!(ty.stands_for(), Stands::Entry(_)))
    .expect("an entry type for the map");
  let header = format!("type {} {{\n", entry.name());
  let body = schema
    .sdl()
    .split_once(&header)
    .expect("entry definition in SDL")
    .1
    .split_once("\n}")
    .expect("closing brace of entry")
    .0;
  let fields: Vec<&str> = body
    .lines()
    .map(|line| line.trim().split(':').next().unwrap().trim())
    .collect();
  assert_eq!(fields, ["key", "value"]);
}

#[test]
fn a_serde_module_with_a_packvec_key_carries_mutable_key_allow() {
  let has_mod_allow = |schema: &str, options: &CodegenOptions| {
    let text = format!("use ^::codegen::rust\n{schema}");
    let analysis = analyze_with_base(&[("schema.graphqlx", &text)], options);
    let output = generate(&analysis, options);
    let file = output
      .file()
      .unwrap_or_else(|| panic!("no file: {:#?}", output.diagnostics()));
    let parsed = syn::parse_file(file).expect("the output parses");
    let app = parsed
      .items
      .iter()
      .find_map(|item| match item {
        Item::Mod(module) if module.ident == "app" => Some(module),
        _ => None,
      })
      .expect("`pub mod app`");
    app
      .attrs
      .iter()
      .any(|attr| tight(attr).contains("clippy::mutable_key_type"))
  };

  let with_string_map = "type T { m: HashMap<string, Int!>! }\n";
  let with_int_map = "type T { m: HashMap<Int, Int!>! }\n";
  let with_string_set = "type T { s: HashSet<string>! }\n";

  assert!(has_mod_allow(with_string_map, &lowered()));
  assert!(has_mod_allow(
    with_string_map,
    &switched(SerdeOptions::new())
  ));
  assert!(!has_mod_allow(with_int_map, &lowered()));
  assert!(!has_mod_allow(
    with_string_map,
    &CodegenOptions::new().with_waived([schema::MISSING_QUERY_ROOT_OPERATION_TYPE]),
  ));

  let manual_serde = CodegenOptions::new()
    .with_waived([schema::MISSING_QUERY_ROOT_OPERATION_TYPE])
    .with_derives(Derives::new().with_structs([parse_quote!(::serde::Deserialize)]));
  assert!(has_mod_allow(with_string_set, &manual_serde));
}

#[test]
fn lowered_form_generic_map_keys_bound_serialize_and_deserialize() {
  let schema = "type HashIndex<K> where K: MapKey { m: HashMap<K, Int!>! }\n\
                type TreeIndex<K> where K: MapKey { m: BTreeMap<K, Int!>! }\n\
                type BothIndex<K> where K: MapKey { m: HashMap<K, Int!>!  k: K }\n";
  let bound_attr = |items: &[Item], name: &str| {
    let (attrs, _) = item(items, name);
    attrs
      .into_iter()
      .find(|attr| attr.starts_with("#[serde(bound("))
      .unwrap_or_else(|| panic!("no bound on `{name}`"))
  };

  let both = items(schema, &lowered());
  assert_eq!(
    bound_attr(&both, "HashIndex"),
    format!(
      "#[serde(bound(serialize=\"K:::serde::Serialize{HASHED}\",deserialize=\"K:::serde::Deserialize<'de>{HASHED}\"))]"
    )
  );
  assert_eq!(
    bound_attr(&both, "TreeIndex"),
    format!(
      "#[serde(bound(serialize=\"K:::serde::Serialize{ORDERED}\",deserialize=\"K:::serde::Deserialize<'de>{ORDERED}\"))]"
    )
  );
  assert_eq!(
    bound_attr(&both, "BothIndex"),
    format!(
      "#[serde(bound(serialize=\"K:::serde::Serialize{HASHED},K::NonNull:::serde::Serialize{HASHED}\",deserialize=\"K:::serde::Deserialize<'de>{HASHED},K::NonNull:::serde::Deserialize<'de>{HASHED}\"))]"
    )
  );

  let ser_only = items(
    schema,
    &switched(
      SerdeOptions::new()
        .with_deserialize(false)
        .with_lowered_form(true),
    ),
  );
  assert_eq!(
    bound_attr(&ser_only, "HashIndex"),
    format!("#[serde(bound(serialize=\"K:::serde::Serialize{HASHED}\"))]")
  );
  assert_eq!(
    bound_attr(&ser_only, "TreeIndex"),
    format!("#[serde(bound(serialize=\"K:::serde::Serialize{ORDERED}\"))]")
  );

  let de_only = items(
    schema,
    &switched(
      SerdeOptions::new()
        .with_serialize(false)
        .with_lowered_form(true),
    ),
  );
  assert_eq!(
    bound_attr(&de_only, "HashIndex"),
    format!("#[serde(bound(deserialize=\"K:::serde::Deserialize<'de>{HASHED}\"))]")
  );
  assert_eq!(
    bound_attr(&de_only, "TreeIndex"),
    format!("#[serde(bound(deserialize=\"K:::serde::Deserialize<'de>{ORDERED}\"))]")
  );

  // Native form keeps serialize bounds free of key traits.
  let native = items(schema, &plain());
  assert_eq!(
    bound_attr(&native, "HashIndex"),
    format!(
      "#[serde(bound(serialize=\"K:::serde::Serialize\",deserialize=\"K:::serde::Deserialize<'de>{HASHED}\"))]"
    )
  );
}

#[test]
fn repr_and_extern_write_themselves_while_collection_routes_keep_entries() {
  let schema = "type Key = u64\n\
     scalar Custom @extern(lang: \"rust\", type: \"u64\")\n\
     type T {\n\
       plainU64: u64!\n\
       plainBytes: bytes!\n\
       plainMap: HashMap<u64, bytes!>!\n\
       sameU64: u64! @repr(lang: \"rust\", type: \"u64\")\n\
       sameI64: i64 @repr(lang: \"rust\", type: \"::core::primitive::i64\")\n\
       sameI128: i128! @repr(lang: \"rust\", type: \"i128\")\n\
       sameU128: u128! @repr(lang: \"rust\", type: \"std::primitive::u128\")\n\
       sameNz: NonZeroU64! @repr(lang: \"rust\", type: \"NonZero<u64>\")\n\
       sameNzAlias: NonZeroI64! @repr(lang: \"rust\", type: \"::core::num::NonZeroI64\")\n\
       sameNzComma: NonZeroU64! @repr(lang: \"rust\", type: \"::core::num::NonZero<u64,>\")\n\
       sameBytes: bytes! @repr(lang: \"rust\", type: \"::packvec::Bytes\")\n\
       sameVecU64: [u64!]! @repr(lang: \"rust\", type: \"Vec<u64>\")\n\
       sameVecOpt: [u64] @repr(lang: \"rust\", type: \"Vec<Option<u64,>,>\")\n\
       sameMap: HashMap<u64, bytes!>! @repr(lang: \"rust\", type: \"HashMap<u64, ::packvec::Bytes,>\")\n\
       sameKey: Key! @repr(lang: \"rust\", type: \"u64\")\n\
       otherNewtype: u64! @repr(lang: \"rust\", type: \"crate::MyId\")\n\
       otherBytes: bytes! @repr(lang: \"rust\", type: \"Vec<u8>\")\n\
       otherSign: u64! @repr(lang: \"rust\", type: \"i64\")\n\
       narrowAsWide: Int! @repr(lang: \"rust\", type: \"u64\")\n\
       customScalar: Custom!\n\
     }\n\
     type Index<K> where K: MapKey {\n\
       first: K!\n\
       other: K\n\
       m: HashMap<K, u64!>! @repr(lang: \"rust\", type: \"HashMap<K::NonNull, u64>\")\n\
     }\n";
  let pos = items(schema, &lowered());
  // Unrouted fields keep the lowered form.
  assert_eq!(part(&pos, "T", "plain_u64").last(), Some(&form("W::Text")));
  assert_eq!(
    part(&pos, "T", "plain_bytes").last(),
    Some(&form("W::Base64"))
  );
  assert_eq!(
    part(&pos, "T", "plain_map").last(),
    Some(&form("W::Entries<W::Text,W::Base64>"))
  );
  // Every position-level `@repr` and non-generic `@extern` writes itself, even when repeating the
  // default Rust type.
  for field in [
    "same_u64",
    "same_i64",
    "same_i128",
    "same_u128",
    "same_nz",
    "same_nz_alias",
    "same_nz_comma",
    "same_bytes",
    "same_vec_u64",
    "same_vec_opt",
    "same_map",
    "same_key",
    "other_newtype",
    "other_bytes",
    "other_sign",
    "narrow_as_wide",
    "custom_scalar",
  ] {
    assert!(
      !part(&pos, "T", field).iter().any(|a| a.contains("wire")),
      "{field}: {:?}",
      part(&pos, "T", field)
    );
  }
  // A nullable `@repr` field needs no `#[serde(default)]` either when serde reads `Option` itself.
  assert_eq!(
    part(&pos, "T", "same_i64"),
    ["#[serde(rename=\"sameI64\")]"]
  );
  // A generic map with position-level `@repr` uses its own serde and needs no key bounds.
  assert!(!part(&pos, "Index", "m").iter().any(|a| a.contains("wire")));

  // With `lowered_form` off, no field gets a wire adapter and `@repr` preserves native types
  // and getter signatures.
  let off_options = plain();
  let off_analysis = analyze_with_base(&[("schema.graphqlx", schema)], &off_options);
  let off_file = generate(&off_analysis, &off_options)
    .file()
    .expect("native output writes")
    .to_owned();
  assert!(
    !off_file.contains("wire::As"),
    "lowered_form off emitted wire adapter:\n{off_file}"
  );
  assert!(
    off_file.contains("same_nz_alias: ::core::num::NonZeroI64"),
    "alias field type changed with lowered_form off:\n{off_file}"
  );
  assert!(
    off_file.contains("fn same_nz_alias(&self,) -> & ::core::num::NonZeroI64"),
    "alias getter signature changed with lowered_form off:\n{off_file}"
  );
  assert!(
    off_file.contains("same_nz_comma: ::core::num::NonZero< ::core::primitive::u64, >"),
    "trailing comma type changed with lowered_form off:\n{off_file}"
  );

  // Schema-level `@repr(for:)` without arguments writes itself, even when repeating the Rust type.
  // An unrouted map still uses `Entries` with `Same` for routed elements; `NonZero` is unrouted.
  let schema_routed = items(
    "schema @repr(for: u64, lang: \"rust\", type: \"u64\")\n\
            @repr(for: bytes, lang: \"rust\", type: \"::packvec::Bytes\") {\n\
       query: Query\n\
     }\n\
     type Query {\n\
       n: u64!\n\
       xs: [u64!]!\n\
       b: bytes!\n\
       m: HashMap<u64, bytes!>!\n\
       nz: NonZeroU64!\n\
     }\n",
    &lowered(),
  );
  assert!(part(&schema_routed, "Query", "n").is_empty());
  assert!(part(&schema_routed, "Query", "xs").is_empty());
  assert!(part(&schema_routed, "Query", "b").is_empty());
  assert_eq!(
    part(&schema_routed, "Query", "m"),
    [form("W::Entries<W::Same,W::Same>")]
  );
  assert_eq!(part(&schema_routed, "Query", "nz"), [form("W::Text")]);

  // A route with arguments whose definition is a map or set keeps entries/members, while a
  // position-level `@repr` on the field writes itself.
  let schema_collection = items(
    "schema @repr(for: HashMap, lang: \"rust\", type: \"BTreeMap\")\n\
            @repr(for: HashSet, lang: \"rust\", type: \"BTreeSet\") {\n\
       query: Query\n\
     }\n\
     type Query {\n\
       a: HashMap<u64, u64!>!\n\
       b: HashMap<u64, u64!>! @repr(lang: \"rust\", type: \"BTreeMap<u64, u64>\")\n\
       s: HashSet<u64>!\n\
     }\n",
    &lowered(),
  );
  assert_eq!(
    part(&schema_collection, "Query", "a"),
    [form("W::Entries<W::Text,W::Text>")]
  );
  assert!(part(&schema_collection, "Query", "b").is_empty());
  assert_eq!(
    part(&schema_collection, "Query", "s"),
    [form("W::Members<W::Text>")]
  );
}

#[test]
fn bytes_has_the_form_of_base64_in_fields_lists_maps_and_unions() {
  let items = items(
    "type T {\n\
       raw: bytes!\n\
       opt: bytes\n\
       list: [bytes!]!\n\
       byId: HashMap<Int, bytes!>!\n\
     }\n\
     input P { raw: bytes @rust(presence: true) }\n\
     input K @oneOf { raw: bytes  name: String }\n\
     input ByName { name: String! }\n\
     union F = bytes | ByName\n",
    &lowered(),
  );
  assert_eq!(part(&items, "T", "raw"), [form("W::Base64")]);
  assert_eq!(
    part(&items, "T", "opt"),
    [String::from(DEFAULT), form("Option<W::Base64>")]
  );
  assert_eq!(part(&items, "T", "list"), [form("Vec<W::Base64>")]);
  assert_eq!(
    part(&items, "T", "by_id"),
    [
      String::from("#[serde(rename=\"byId\")]"),
      form("W::Entries<W::Same,W::Base64>")
    ]
  );
  assert_eq!(
    part(&items, "P", "raw").last(),
    Some(&form("::vitrina::Presence<W::Base64>"))
  );
  assert_eq!(part(&items, "K", "Raw").last(), Some(&form("W::Base64")));
  assert_eq!(part(&items, "F", "Bytes").last(), Some(&form("W::Base64")));

  // A generic item instantiated with `bytes` is refused, as with `u64`.
  let hidden = "type Page<T> { items: [T!]! }\ntype Q { p: Page<bytes>! }\n";
  let options = lowered();
  let analysis = analyze_with_base(&[("schema.graphqlx", hidden)], &options);
  let output = generate(&analysis, &options);
  assert!(output.file().is_none());
  assert!(
    output
      .diagnostics()
      .iter()
      .any(|report| report.code() == DiagnosticKind::Unsupported.code())
  );
}

#[test]
fn manual_serde_derives_conflict_with_disabled_lowered_form_switches() {
  let text = "use ^::codegen::rust\ntype Query { n: u64! }\n";
  let run = |options: &CodegenOptions| {
    let analysis = analyze_with_base(&[("schema.graphqlx", text)], options);
    generate(&analysis, options)
  };

  // Manual Deserialize while `with_deserialize(false)` and `with_lowered_form(true)`.
  for derives in [
    Derives::new().with_structs([parse_quote!(::serde::Deserialize)]),
    Derives::new().with_unit_enums([parse_quote!(Deserialize)]),
    Derives::new().with_value_enums([parse_quote!(serde::Deserialize)]),
  ] {
    let options = switched(
      SerdeOptions::new()
        .with_deserialize(false)
        .with_lowered_form(true),
    )
    .with_derives(derives);
    let output = run(&options);
    assert!(output.file().is_none());
    let [report] = output.diagnostics().iter().collect::<Vec<_>>()[..] else {
      panic!("not one report: {:#?}", output.diagnostics());
    };
    assert_eq!(report.code(), DiagnosticKind::ModelError.code());
    let full = format!("{report} {}", report.help().unwrap_or_default());
    assert!(full.contains("Deserialize"), "{full}");
    assert!(
      full.contains("SerdeOptions::with_deserialize(true)"),
      "{full}"
    );
  }

  // Manual Serialize while `with_serialize(false)` and `with_lowered_form(true)`.
  let options = switched(
    SerdeOptions::new()
      .with_serialize(false)
      .with_lowered_form(true),
  )
  .with_derives(Derives::new().with_structs([parse_quote!(::serde::Serialize)]));
  let output = run(&options);
  assert!(output.file().is_none());
  let [report] = output.diagnostics().iter().collect::<Vec<_>>()[..] else {
    panic!("not one report: {:#?}", output.diagnostics());
  };
  assert_eq!(report.code(), DiagnosticKind::ModelError.code());
  let full = format!("{report} {}", report.help().unwrap_or_default());
  assert!(full.contains("Serialize"), "{full}");
  assert!(
    full.contains("SerdeOptions::with_serialize(true)"),
    "{full}"
  );

  // Both switches off with lowered form on and manual derives across multiple lists: one report per trait.
  let both_manual = Derives::new()
    .with_structs([
      parse_quote!(::serde::Serialize),
      parse_quote!(::serde::Deserialize),
    ])
    .with_value_enums([
      parse_quote!(::serde::Serialize),
      parse_quote!(::serde::Deserialize),
    ]);
  let options = switched(
    SerdeOptions::new()
      .with_serialize(false)
      .with_deserialize(false)
      .with_lowered_form(true),
  )
  .with_derives(both_manual);
  let output = run(&options);
  assert!(output.file().is_none());
  assert_eq!(output.diagnostics().iter().count(), 2);

  // Custom `SerdeOptions::path` is matched too (with or without leading `::`).
  for derive in [
    parse_quote!(::my::custom::Deserialize),
    parse_quote!(my::custom::Deserialize),
  ] {
    let options = switched(
      SerdeOptions::new()
        .with_path(parse_quote!(::my::custom))
        .with_deserialize(false)
        .with_lowered_form(true),
    )
    .with_derives(Derives::new().with_structs([derive]));
    let output = run(&options);
    assert!(output.file().is_none());
    assert_eq!(output.diagnostics().iter().count(), 1);
  }

  // Non-conflicting setups remain valid: another serializer, matching switch on, or lowered form off.
  for options in [
    switched(
      SerdeOptions::new()
        .with_deserialize(false)
        .with_lowered_form(true),
    )
    .with_derives(Derives::new().with_structs([parse_quote!(::rkyv::Deserialize)])),
    switched(SerdeOptions::new().with_lowered_form(true))
      .with_derives(Derives::new().with_structs([parse_quote!(::serde::Deserialize)])),
    switched(SerdeOptions::new().with_deserialize(false))
      .with_derives(Derives::new().with_structs([parse_quote!(::serde::Deserialize)])),
  ] {
    let output = run(&options);
    assert!(output.file().is_some(), "{:#?}", output.diagnostics());
  }
}

#[test]
fn generic_root_alias_and_default_instantiations_with_lowered_args_are_refused() {
  let check_refused = |label: &str, text: &str, options: &CodegenOptions| {
    let analysis = analyze_with_base(&[("schema.graphqlx", text)], options);
    assert!(
      analysis.diagnostics().is_empty(),
      "{label}: analysis failed: {:#?}",
      analysis.diagnostics()
    );
    let output = generate(&analysis, options);
    assert!(
      output.file().is_none(),
      "{label}: expected refusal, but generated a file"
    );
    assert!(
      output
        .diagnostics()
        .iter()
        .any(|report| report.code() == DiagnosticKind::Unsupported.code()),
      "{label}: expected unsupported diagnostic, got {:#?}",
      output.diagnostics()
    );
  };
  let check_ok = |label: &str, text: &str, options: &CodegenOptions| {
    let analysis = analyze_with_base(&[("schema.graphqlx", text)], options);
    assert!(
      analysis.diagnostics().is_empty(),
      "{label}: analysis failed: {:#?}",
      analysis.diagnostics()
    );
    let output = generate(&analysis, options);
    assert!(
      output.file().is_some(),
      "{label}: expected success, got {:#?}",
      output.diagnostics()
    );
  };
  let opts = lowered();

  // 1. Operation roots: query, mutation, subscription, NonZero, routed map, alias, unmapped
  // sibling, and deeply shared generic defaults.
  check_refused(
    "query root Page<u64!>",
    "schema { query: Page<u64!> }\ntype Page<T> { n: T }\n",
    &opts,
  );
  check_refused(
    "mutation root Page<bytes!>",
    "schema { query: Q  mutation: Page<bytes!> }\ntype Q { ok: Int! }\ntype Page<T> { n: T }\n",
    &opts,
  );
  check_refused(
    "subscription root Page<HashMap>",
    "schema { query: Q  subscription: Page<HashMap<Int, Int!>!> }\n\
     type Q { ok: Int! }\n\
     type Page<T> { n: T }\n",
    &opts,
  );
  check_refused(
    "query root Page<NonZeroU64!>",
    "schema { query: Page<NonZeroU64!> }\ntype Page<T> { n: T }\n",
    &opts,
  );
  check_refused(
    "query root through alias",
    "type Root = Page<u64!>\nschema { query: Root }\ntype Page<T> { n: T }\n",
    &opts,
  );
  check_refused(
    "query root Page<u64!, Money!> with unmapped sibling scalar",
    "scalar Money\nschema { query: Page<u64!, Money!> }\ntype Page<T, U> { n: T  price: U }\n",
    &opts,
  );
  check_refused(
    "query root Page<Money!, u64!> with unmapped first sibling scalar",
    "scalar Money\nschema { query: Page<Money!, u64!> }\ntype Page<T, U> { n: T  price: U }\n",
    &opts,
  );
  check_refused(
    "query root Page<HashMap> with schema @repr(for: HashMap, type: BTreeMap)",
    "schema @repr(for: HashMap, lang: \"rust\", type: \"BTreeMap\") {\n\
       query: Page<HashMap<Int, Int!>!>\n\
     }\n\
     type Page<T> { n: T }\n",
    &opts,
  );

  // Memoized inspection handles exponentially shared generic defaults in linear steps.
  let nested = |leaf: &str| {
    let mut ty = String::from(leaf);
    for _ in 0..16 {
      ty = format!("F<{ty}>");
    }
    format!("type F<T, A = T, B = T> {{ v: T }}\nschema {{ query: {ty} }}\n")
  };
  check_refused(
    "16-level shared defaults hiding u64",
    &nested("u64!"),
    &opts,
  );
  check_ok(
    "16-level shared defaults with plain Int",
    &nested("Int!"),
    &opts,
  );

  // 2. Alias bodies hiding a lowered form directly or inside lists/maps/interfaces.
  check_refused(
    "type alias to Page<u64!>",
    "type Page<T> { n: T }\ntype U64Page = Page<u64!>\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_refused(
    "type alias to list of Page<u64!>",
    "type Page<T> { n: T }\ntype Pages = [Page<u64!>!]\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_refused(
    "type alias to map of Page<u64!>",
    "type Page<T> { n: T }\ntype ByInt = HashMap<Int, Page<u64!>!>\ntype Query { ok: Int! }\n",
    &opts,
  );

  // 3. Type-parameter defaults: items refuse defaults that have or hide a form; aliases refuse a
  // default only when it hides a form itself or when substituting the defaults into the alias body
  // hides a form inside a generic item.
  check_refused(
    "item type parameter default with lowered form",
    "type Page<T = u64!> { n: T }\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_refused(
    "item type parameter default hiding a lowered form",
    "type Page<T> { n: T }\ntype Holder<T = Page<u64!>!> { x: T }\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_refused(
    "alias type parameter default supplying u64! to generic item",
    "type Page<T> { n: T }\ntype DefaultPage<T = u64!> = Page<T>\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_refused(
    "alias type parameter default supplying nullable u64 to generic item",
    "type Page<T> { n: T }\ntype P<T = u64> = Page<T>\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_refused(
    "alias type parameter default hiding a lowered form",
    "type Page<T> { n: T }\ntype Wrap<T = Page<u64!>!> = [T]\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_refused(
    "chained alias parameter default hiding u64 in generic item",
    "type Page<T> { n: T }\ntype Chain<T = u64, U = Page<T>> = [U]\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_refused(
    "chained alias parameter default forwarding u64 to generic item",
    "type Page<T> { n: T }\ntype Chain<T = u64, U = T> = Page<U>\ntype Query { ok: Int! }\n",
    &opts,
  );
  check_ok(
    "alias type parameter default with lowered form in non-hiding body",
    "type Alias<T = u64!> = [T]\ntype Query { ok: Int! }\n",
    &opts,
  );
  // Field argument IS refused when ArgumentOptions emits an arguments struct.
  check_refused(
    "field argument naming Page<u64!> with ArgumentOptions on",
    "input Page<T> { n: T }\ntype Query { find(p: Page<u64!>!): Int! }\n",
    &opts.clone().with_arguments(Some(ArgumentOptions::new())),
  );

  // Controls: non-lowered arg, schema route without args (even repeating `u64`), lowered_form off.
  check_ok(
    "query root Page<Int!>",
    "schema { query: Page<Int!> }\ntype Page<T> { n: T  wide: u64! }\n",
    &opts,
  );
  check_ok(
    "query root Page<u64!> with schema @repr repeating u64",
    "schema @repr(for: u64, lang: \"rust\", type: \"u64\") { query: Page<u64!> }\n\
     type Page<T> { n: T }\n",
    &opts,
  );
  check_ok(
    "query root Page<u64!> with distinct schema @repr",
    "schema @repr(for: u64, lang: \"rust\", type: \"crate::CustomWide\") { query: Page<u64!> }\n\
     type Page<T> { n: T }\n",
    &opts,
  );
  check_ok(
    "query root Page<u64!> with lowered_form off",
    "schema { query: Page<u64!> }\ntype Page<T> { n: T }\n",
    &plain(),
  );

  // Sites that are NOT checked: constants, interface fields, `implements`, `where`, and unemitted
  // field arguments (including nested generic defaults on an unemitted argument).
  check_ok(
    "non-JSON sites are not checked",
    "input InPage<T> { n: T }\n\
     input F<T, A = T, B = T> { v: T }\n\
     type Page<T> { n: T }\n\
     const P: InPage<u64!>! = { n: 7 }\n\
     interface HasPage { p: Page<u64!>! }\n\
     interface Boxed<T> { ok: Int! }\n\
     interface Mark<T> @marker\n\
     type User implements Boxed<Page<u64!>!> { ok: Int! }\n\
     type Holder<T> where T: Mark<Page<u64!>!> { x: T }\n\
     type Query {\n\
       find(p: InPage<u64!>!, deep: F<F<F<F<F<F<F<F<Int>>>>>>>>): Int!\n\
     }\n",
    &opts,
  );
  check_ok(
    "valid non-hidden aliases, constant, interface default, and interface instantiation",
    "type Key = u64\n\
     type WideList = [u64!]!\n\
     type WideMap = HashMap<u64, bytes!>!\n\
     const BIG: u64! = 7\n\
     interface Node<T = u64!> { id: T }\n\
     type Item implements Node<u64!> { id: u64! }\n\
     type Query { find(id: u64!): Node<u64!>! }\n",
    &opts,
  );
}

#[test]
fn routed_generic_scalar_has_no_lowered_form() {
  let opts = lowered();

  // An `@extern` generic scalar (not a map or set) writes itself, whatever its arguments are:
  // as a field, in a list, at a root, in an alias, in a type-parameter default, and inside a
  // generated generic object.
  let extern_schema = "scalar Ref<T> @extern(lang: \"rust\", type: \"crate::Ref\")\n\
     type Page<T> { item: T }\n\
     type RefAlias = Page<Ref<u64!>!>\n\
     type DefaultRef<T = Ref<u64!>!> { item: T }\n\
     schema { query: Page<Ref<u64!>!> }\n\
     type Holder {\n\
       direct: Ref<u64!>!\n\
       list: [Ref<[u64!]!>!]!\n\
       paged: Page<Ref<u64!>!>!\n\
     }\n";
  let extern_items = items(extern_schema, &opts);
  for field in ["direct", "list", "paged"] {
    assert!(
      !part(&extern_items, "Holder", field)
        .iter()
        .any(|a| a.contains("wire")),
      "Holder.{field}: {:?}",
      part(&extern_items, "Holder", field)
    );
  }

  // The same for a generic scalar routed through `schema @repr(for: ..)`.
  let repr_schema = "scalar Ref<T>\n\
     type Page<T> { item: T }\n\
     type RefAlias = Page<Ref<u64!>!>\n\
     type DefaultRef<T = Ref<u64!>!> { item: T }\n\
     schema @repr(for: Ref, lang: \"rust\", type: \"crate::Ref\") {\n\
       query: Page<Ref<u64!>!>\n\
     }\n\
     type Holder {\n\
       direct: Ref<u64!>!\n\
       list: [Ref<[u64!]!>!]!\n\
       paged: Page<Ref<u64!>!>!\n\
     }\n";
  let repr_items = items(repr_schema, &opts);
  for field in ["direct", "list", "paged"] {
    assert!(
      !part(&repr_items, "Holder", field)
        .iter()
        .any(|a| a.contains("wire")),
      "Holder.{field}: {:?}",
      part(&repr_items, "Holder", field)
    );
  }

  // A routed generated generic object stays refused both in a field and at a root.
  for (label, schema) in [
    (
      "routed generic object in field",
      "schema @repr(for: Page, lang: \"rust\", type: \"crate::MyPage\") { query: Query }\n\
       type Page<T> { n: T }\n\
       type Query { p: Page<u64!>! }\n",
    ),
    (
      "routed generic object at root",
      "schema @repr(for: Page, lang: \"rust\", type: \"crate::MyPage\") { query: Page<u64!> }\n\
       type Page<T> { n: T }\n",
    ),
  ] {
    let analysis = analyze_with_base(&[("schema.graphqlx", schema)], &opts);
    assert!(
      analysis.diagnostics().is_empty(),
      "{label}: {:#?}",
      analysis.diagnostics()
    );
    let out = generate(&analysis, &opts);
    assert!(
      out.file().is_none(),
      "{label}: expected refusal, got:\n{}",
      out.file().unwrap_or("")
    );
    assert!(
      out
        .diagnostics()
        .iter()
        .any(|d| d.code() == DiagnosticKind::Unsupported.code()),
      "{label}: {:?}",
      out.diagnostics()
    );
  }
}

#[test]
fn alias_type_parameter_defaults_expand_with_lowered_form() {
  let opts = lowered();
  let schema = "type Ids<T = u64> = [T!]\n\
     type Counts<V = u64> = HashMap<string, V!>\n\
     type ById<V, K = u64> = HashMap<K, V> where K: MapKey\n\
     type Alias<T = u64!> = [T]\n\
     type User { name: String! }\n\
     type Query {\n\
       ids: Ids!\n\
       counts: Counts!\n\
       users: ById<User!>!\n\
       items: Alias!\n\
     }\n";
  let generated = items(schema, &opts);
  for (field, expected) in [
    ("ids", "Vec<::morandi_client::wire::Text>"),
    (
      "counts",
      "Entries<::morandi_client::wire::Same,::morandi_client::wire::Text>",
    ),
    (
      "users",
      "Entries<::morandi_client::wire::Text,::morandi_client::wire::Same>",
    ),
    ("items", "Vec<::morandi_client::wire::Text>"),
  ] {
    let attrs = part(&generated, "Query", field);
    assert!(
      attrs.iter().any(|attr| attr.contains(expected)),
      "Query.{field}: expected `{expected}`, got {attrs:?}"
    );
  }
}
