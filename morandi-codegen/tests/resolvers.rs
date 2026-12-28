//! What a build writes for the resolvers of a schema, in each form of its calls.
//!
//! A golden holds what names `morandi_resolver` alone, since `golden.rs` has the types. That it compiles
//! and answers is `tests/morandi-resolver-shop`'s to show.

use std::path::PathBuf;

use morandi_codegen::{
  Base, CodegenOptions, Run,
  build::Schema,
  diagnostic::Diagnose,
  generate_run,
  graphqlx::{Layout, Limits, Options, Package, SourceFile, Tier},
  quote::ToTokens,
  resolver::{self, Calls, Resolvers, graphql},
  syn,
};

// The helper is shared by every golden test of this crate, and this one uses `check` alone.
#[allow(dead_code)]
#[path = "support/golden.rs"]
mod golden;

/// A directory of its own for one test, with the schema `text` in `file_name`.
fn build_named(
  name: &str,
  file_name: &str,
  text: &str,
  calls: Calls,
) -> Result<(String, String), String> {
  let dir = std::env::temp_dir().join(format!("morandi-resolvers-{}-{name}", std::process::id()));
  let schema = dir.join("schema");
  std::fs::create_dir_all(&schema).expect("a directory for the test");
  std::fs::write(schema.join(file_name), text).expect("the schema is written");
  let built = graphql(&schema).with_calls(calls).write_into(&dir, "shop");
  let read = built.map(|files| {
    (
      std::fs::read_to_string(files.rust()).expect("the Rust file"),
      std::fs::read_to_string(files.graphql()).expect("the GraphQL schema"),
    )
  });
  std::fs::remove_dir_all(&dir).expect("the directory is removed");
  read.map_err(|failed| failed.to_string())
}

/// A directory of its own for one test, with the schema `text`.
fn build(name: &str, text: &str, calls: Calls) -> Result<(String, String), String> {
  build_named(name, "shop.graphql", text, calls)
}

/// The items of `file` that name the resolvers' crate, by their modules.
fn resolvers(file: &str) -> String {
  fn keep(items: &mut Vec<syn::Item>) {
    items.retain_mut(|item| match item {
      syn::Item::Mod(module) => {
        let (_, items) = module.content.as_mut().expect("a module of the tree");
        keep(items);
        true
      }
      item => item
        .to_token_stream()
        .to_string()
        .contains("morandi_resolver"),
    });
  }
  let mut file = syn::parse_file(file).expect("the output parses");
  keep(&mut file.items);
  prettyplease::unparse(&file)
}

fn case(calls: Calls, form: &str) {
  let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests")
    .join("golden");
  let text = std::fs::read_to_string(dir.join("calls.graphql")).expect("the case");
  let (file, sdl) = build(form, &text, calls).expect("the case is written");
  // A client never sees a word of the build, nor a type that nothing reaches.
  for word in ["@", "Unreached"] {
    assert!(!sdl.contains(word), "{sdl}");
  }
  if let Err(report) = golden::check(&dir.join(format!("calls_{form}.rs")), &resolvers(&file)) {
    panic!("{report}");
  }
}

// One field of each kind, in each form.

#[test]
fn shared() {
  case(Calls::Shared, "shared");
}

#[test]
fn local() {
  case(Calls::Local, "local");
}

#[test]
fn blocking() {
  case(Calls::Blocking, "blocking");
}

/// What a build of `text` refuses, the first line of each report.
fn refused(name: &str, text: &str, calls: Calls) -> Vec<String> {
  let failed = build(name, text, calls).expect_err("the build is refused");
  failed
    .lines()
    .filter(|line| line.starts_with("error"))
    .map(str::to_owned)
    .collect()
}

macro_rules! refusals {
  ($($name:ident: $calls:ident, $text:literal => [$($told:literal),+];)+) => {$(
    #[test]
    fn $name() {
      assert_eq!(refused(stringify!($name), $text, Calls::$calls), [$($told),+]);
    }
  )+};
}

refusals! {
  a_word_on_an_interface: Shared,
    "type Query { a: A } interface N { x: Int @resolve } type A implements N { x: Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@resolve` stands on an interface's field, and a resolver answers an object's"];
  now_and_blocking: Shared,
    "type Query { a: A } type A { x: Int @resolve(now: true, blocking: true) }"
    => ["error[morandi::codegen::resolve-misuse]: `@resolve` says both `now` and `blocking`"];
  now_at_a_root: Shared,
    "type Query { a: Int @resolve(now: true) }"
    => ["error[morandi::codegen::resolve-misuse]: `@resolve(now: true)` stands on a root's field, which has no parent to read"];
  blocking_on_one_thread: Local,
    "type Query { a: A } type A { x: Int @resolve(blocking: true) }"
    => ["error[morandi::codegen::resolve-misuse]: `@resolve(blocking: true)` stands in a program whose calls stay on one thread, and would stop it"];
  a_subscription: Shared,
    "type Query { a: Int } type Subscription { b: Int }"
    => ["error[morandi::codegen::unsupported]: `Subscription` is the root of the subscriptions, and no resolver answers one yet"];
  type_parameters: Shared,
    "type Query { a: P<Int> } type P<T> { x: T }"
    => ["error[morandi::codegen::unsupported]: `P` has type parameters, and no resolver answers one yet"];
  a_union_of_a_scalar: Shared,
    "type Query { a: U } type A { x: Int } union U = A | Int"
    => ["error[morandi::codegen::unsupported]: `Int` of `U` holds no object, and no resolver answers one yet"];
  two_methods_of_one_name: Shared,
    "type Query { fooBar: Int foo_bar: Int }"
    => ["error[morandi::codegen::name-collision]: `foo_bar` is spelled `foo_bar` in Rust, which collides with the field `fooBar` in the same scope"];
  a_trait_of_a_type_s_name: Shared,
    "type Query { a: QueryResolver } type QueryResolver { x: Int }"
    => ["error[morandi::codegen::name-collision]: the plugin `resolver` adds `QueryResolver` for `Query`, and the generator's item for `QueryResolver` has that name in the module `schema` already"];
  a_word_twice: Shared,
    "type Query { a: A } type A { x: Int @resolve @resolve }"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::duplicate-directive-use`", "error[morandi::schema::duplicate-directive-use]: the directive `@resolve` is applied to the field `x` of `A` again, and it is not repeatable"];
  a_word_that_it_has_not: Shared,
    "type Query { a: A } type A { x: Int @resolve(needs: [\"x\"]) }"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::undefined-directive-argument`", "error[morandi::schema::undefined-directive-argument]: the directive `@resolve` declares no argument named `needs`"];
}

/// A blocking resolver takes a level and is no future, and a root's is asked in the same way.
#[test]
fn blocking_in_a_shared_program() {
  let text =
    "type Query { a: A @resolve(blocking: true) } type A { x: Int @resolve(blocking: true) }";
  let (file, _) = build("blocking-word", text, Calls::Shared).expect("it is written");
  let file = resolvers(&file);
  assert!(!file.contains("Future"), "{file}");
  assert_eq!(
    file.matches("::morandi_resolver::blocking(").count(),
    2,
    "{file}"
  );
  assert!(file.contains("::morandi_resolver::Shared"), "{file}");
}

/// A trait with many methods names the first of them to whoever lacks it.
#[test]
fn a_long_trait_is_told_shortly() {
  let fields: String = (0..10).map(|field| format!(" f{field}: Int")).collect();
  let (file, _) =
    build("long", &format!("type Query {{{fields} }}"), Calls::Shared).expect("it is written");
  assert!(file.contains("`f6`, `f7`, and 2 more\""), "{file}");
}

/// A build of one's own: another name for the package, another plugin, and the base as a package, where a
/// schema's own `@resolve` is not the one that is read.
#[test]
fn a_build_of_ones_own() {
  let options = CodegenOptions::new();
  let words = [&resolver::words(&options)];
  let text = "use ^::resolver::resolve as asked\n\
              directive @resolve(now: Boolean) on FIELD_DEFINITION\n\
              type Query { a: A }\n\
              type A { mine: Int @resolve(now: true)  theirs: Int @asked(now: true) }\n";
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("app.graphqlx", text)]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&analysis, words[0]);
  assert!(!plugin.sdl().contains('@'), "{}", plugin.sdl());
  let run = Run::new(&generator).with_plan(plugin.plan(&analysis));
  let run = run.with_plugins(&[&plugin]);
  let output = generate_run(run, &analysis, &schema.bind(&analysis)).into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let file: String = resolvers(file).split_whitespace().collect();
  for wanted in ["fntheirs(&self,parent:&A,", "lend(|row:&A|&row.mine)"] {
    assert!(file.contains(wanted), "{file}");
  }
}

/// What a build of a GraphQLx schema refuses, the first line of each report.
fn refused_graphqlx(name: &str, text: &str, calls: Calls) -> Vec<String> {
  let failed = build_named(name, "shop.graphqlx", text, calls).expect_err("the build is refused");
  failed
    .lines()
    .filter(|line| line.starts_with("error"))
    .map(str::to_owned)
    .collect()
}

macro_rules! refusals_graphqlx {
  ($($name:ident: $calls:ident, $text:literal => [$($told:literal),+];)+) => {$(
    #[test]
    fn $name() {
      assert_eq!(refused_graphqlx(stringify!($name), $text, Calls::$calls), [$($told),+]);
    }
  )+};
}

refusals_graphqlx! {
  wide_number_in_answer: Shared,
    "type Query { product: Product } type Product { stock: u64 }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `u64` yet"];
  wide_number_in_argument: Shared,
    "type Query { product(n: i64): Int }"
    => ["error[morandi::codegen::unsupported]: no argument is read as `i64` yet"];
  set_in_answer: Shared,
    "type Query { product: Product } type Product { tags: BTreeSet<String> }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `BTreeSet` yet"];
  set_in_argument: Shared,
    "type Query { product(tags: BTreeSet<String>): Int }"
    => ["error[morandi::codegen::unsupported]: no argument is read as `BTreeSet` yet"];
  map_in_answer: Shared,
    "type Query { product: Product } type Product { seen: BTreeMap<String, Int> }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `BTreeMap` yet"];
  map_in_argument: Shared,
    "type Query { product(seen: BTreeMap<String, Int>): Int }"
    => ["error[morandi::codegen::unsupported]: no argument is read as `BTreeMap` yet"];
  bytes_in_answer: Shared,
    "type Query { payload: bytes }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `bytes` yet"];
  bytes_in_argument: Shared,
    "type Query { upload(data: bytes): Int }"
    => ["error[morandi::codegen::unsupported]: no argument is read as `bytes` yet"];
  f32_in_answer: Shared,
    "type Query { product: Product } type Product { ratio: f32 }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `f32` yet"];
  char_in_input: Shared,
    "type Query { check(input: Filter!): Int } input Filter { letter: char }"
    => ["error[morandi::codegen::unsupported]: no argument is read as `char` yet"];
  nonzero_in_answer: Shared,
    "type Query { product: Product } type Product { count: NonZeroU32 }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `NonZeroU32` yet"];
}

/// An `@extern` scalar passes the table type check in both answers and arguments.
#[test]
fn extern_scalar_passes() {
  let text = "scalar Day @extern(lang: \"rust\", type: \"crate::Day\")\n\
              type Query { count(since: Day): Int!  today: Day! }\n";
  let (file, _) = build_named("extern-scalar", "shop.graphqlx", text, Calls::Shared)
    .expect("extern scalar builds");
  assert!(file.contains("fn count("), "{file}");
  assert!(file.contains("fn today("), "{file}");
}

/// An unserved object implementing a served interface (`implements Node` alone — `Node` is never
/// named at a field position, so `Attic` is not reached) still removes the interface getter when it
/// marks that field `@resolve`, and `morandi::codegen::getter-left-out` warns about it.
#[test]
fn unreached_implementor_of_served_interface_warns_getter_left_out() {
  let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let words = [&resolver::words(&options)];
  let text = "type Query { product: Product }\n\
              interface Node { id: ID! }\n\
              type Product implements Node { id: ID! }\n\
              type Attic implements Node { id: ID! @resolve }\n";
  let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("shop.graphql", text)]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&analysis, words[0]);
  assert!(!plugin.sdl().contains("Attic"), "{}", plugin.sdl());
  let run = Run::new(&generator)
    .with_plan(plugin.plan(&analysis))
    .with_plugins(&[&plugin]);
  let output = generate_run(run, &analysis, &schema.bind(&analysis)).into_output();
  let codes: Vec<&str> = output
    .diagnostics()
    .iter()
    .map(|d| d.code().as_str())
    .collect();
  assert!(
    output.file().is_some(),
    "unexpected errors: {:#?}",
    output.diagnostics()
  );
  assert!(
    codes.contains(&"morandi::codegen::getter-left-out"),
    "expected getter-left-out warning, got: {codes:?}"
  );
}

/// A tree holding objects with no resolver trait still emits a valid `answers` signature with
/// `R: ::morandi_resolver::Resolver` first in both Shared and Local forms.
#[test]
fn answers_without_any_resolver_trait_keeps_resolver_bound() {
  for calls in [Calls::Shared, Calls::Local] {
    let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
    let words = [&resolver::words(&options)];
    let text = "type Query { item: Item }\n\
                type Item { name: String! }\n";
    let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("shop.graphql", text)]);
    let generator = Base::new(options);
    let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
    let analysis = schema.analyze(&Limits::new(), &Options::new());
    let plugin = Resolvers::new(&analysis, words[0]).with_calls(calls);
    let query = analysis
      .model()
      .defs()
      .into_iter()
      .find(|&id| analysis.model().def(id).name() == "Query")
      .expect("Query");

    let mut first_plan = plugin.plan(&analysis);
    first_plan.at(syn::parse_quote!(crate::roots));
    let first = generate_run(
      Run::new(&generator)
        .with_plan(first_plan)
        .with_plugins(&[&plugin]),
      &analysis,
      &schema.bind(&analysis),
    );
    let record = first
      .written()
      .unwrap_or_else(|| panic!("{:#?}", first.output().diagnostics()));

    // A second tree finds `Query` in `crate::roots` (which carried the `resolver` plugin) and emits
    // only `Item` (which has no resolver methods), so `bounds` in `root_items` is empty.
    let mut second_plan = plugin.plan(&analysis);
    second_plan
      .at(syn::parse_quote!(crate::items))
      .find_in(query, record);
    let second = generate_run(
      Run::new(&generator)
        .with_plan(second_plan)
        .with_plugins(&[&plugin]),
      &analysis,
      &schema.bind(&analysis),
    )
    .into_output();
    let file = second
      .file()
      .unwrap_or_else(|| panic!("{:#?}", second.diagnostics()));
    let shown = resolvers(file);
    let compact: String = shown.split_whitespace().collect();
    assert!(compact.contains("pubfnanswers<R>()"), "{shown}");
    assert!(
      compact.contains("whereR:::morandi_resolver::Resolver"),
      "{shown}"
    );
    assert!(!compact.contains("QueryResolver"), "{shown}");
  }
}
