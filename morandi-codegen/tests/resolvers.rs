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
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
  assert!(!plugin.sdl().contains('@'), "{}", plugin.sdl());
  let run = Run::new(&generator).with_plan(plugin.plan(&analysis));
  let run = run.with_plugins(&[&plugin]);
  let output = generate_run(run, &analysis, &schema.bind(&analysis)).into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let file: String = resolvers(file).split_whitespace().collect();
  for wanted in [
    "fntheirs(&self,parent:&A,",
    "lend(|__morandi_row:&Self|&__morandi_row.mine)",
  ] {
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
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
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

#[test]
fn schema_names_do_not_collide_with_generated_parameters_or_locals() {
  let text = "type R {\n\
                value: Int!\n\
                row: Int!\n\
                cx: Int!\n\
                args: Int!\n\
                live(args: Int): Int! @resolve(now: true)\n\
                batch: Int! @resolve\n\
              }\n\
              input K @oneOf { id: ID }\n\
              input KPres { note: String @rust(presence: true)  fields: Int }\n\
              type Query { row: R  lookup(key: K!, patch: KPres, note: String @rust(presence: true)): Int }\n";
  let (file, _) = build("colliding-names", text, Calls::Shared).expect("schema builds");
  let shown = resolvers(&file);
  let compact: String = shown.split_whitespace().collect();
  assert!(
    !compact.contains("pubfn__answers<R>()"),
    "type param R shadows schema type R: {shown}"
  );
  assert!(
    !compact.contains("|row:&R|"),
    "closure parameter shadows schema type R: {shown}"
  );
  assert!(
    !compact.contains("impl<K:::morandi_resolver::Kind>::morandi_resolver::Input<K>forK"),
    "type param K shadows schema input K: {shown}"
  );
}

#[test]
fn package_form_ignores_root_directive_in_same_filename() {
  let options = CodegenOptions::new();
  let words = [&resolver::words(&options)];
  let text = "directive @resolve on FIELD_DEFINITION\n\
              type Query { product: Product }\n\
              type Product {\n\
                stored: Int! @resolve\n\
                live: Int! @^::resolver::resolve(now: true)\n\
              }\n";
  // Root file shares the default downstream filename `builtin.graphqlx`.
  let root: Package<&str> = Package::new("shop", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("builtin.graphqlx", text)]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
  let run = Run::new(&generator)
    .with_plan(plugin.plan(&analysis))
    .with_plugins(&[&plugin]);
  let output = generate_run(run, &analysis, &schema.bind(&analysis)).into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let compact: String = resolvers(file).split_whitespace().collect();
  assert!(compact.contains("fnlive("), "{file}");
  assert!(!compact.contains("fnstored("), "{file}");
  assert!(compact.contains(".stored"), "{file}");
}

#[test]
fn routed_container_checks_inner_types_while_opaque_passes() {
  for (name, text, expected) in [
    (
      "routed-vec-u8",
      "type Query { data: bytes! @repr(lang: \"rust\", type: \"Vec<u8>\") }",
      "error[morandi::codegen::unsupported]: no resolver answers `u8` yet",
    ),
    (
      "routed-box-i16-arg",
      "type Query { take(data: bytes! @repr(lang: \"rust\", type: \"Box<i16>\")): Int }",
      "error[morandi::codegen::unsupported]: no argument is read as `i16` yet",
    ),
    (
      "routed-btreeset",
      "type Query { tags: bytes! @repr(lang: \"rust\", type: \"BTreeSet<String>\") }",
      "error[morandi::codegen::unsupported]: no resolver answers `BTreeSet` yet",
    ),
    (
      "routed-hashmap",
      "type Query { meta: bytes! @repr(lang: \"rust\", type: \"HashMap<String, i32>\") }",
      "error[morandi::codegen::unsupported]: no resolver answers `HashMap` yet",
    ),
    (
      "routed-packvec-bytes",
      "type Query { raw: bytes! @repr(lang: \"rust\", type: \"packvec::Bytes\") }",
      "error[morandi::codegen::unsupported]: no resolver answers `bytes` yet",
    ),
  ] {
    assert_eq!(refused_graphqlx(name, text, Calls::Shared), [expected]);
  }

  let ok_text = "type Query {\n\
                   opaque: bytes! @repr(lang: \"rust\", type: \"crate::Blob\")\n\
                   wrapped: bytes! @repr(lang: \"rust\", type: \"Vec<crate::Blob>\")\n\
                 }\n";
  build_named(
    "routed-opaque-passes",
    "shop.graphqlx",
    ok_text,
    Calls::Shared,
  )
  .expect("opaque external type and Vec of opaque external type pass");
}

#[test]
fn object_reused_from_another_resolver_tree_is_refused() {
  let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let words = [&resolver::words(&options)];
  let text = "type Query { product: Product }\n\
              type Product { price: Int! }\n";
  let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("shop.graphql", text)]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
  let product = analysis
    .model()
    .defs()
    .into_iter()
    .find(|&id| analysis.model().def(id).name() == "Product")
    .expect("Product");

  let mut first_plan = plugin.plan(&analysis);
  first_plan.at(syn::parse_quote!(crate::first));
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

  let mut second_plan = plugin.plan(&analysis);
  second_plan
    .at(syn::parse_quote!(crate::second))
    .find_in(product, record);
  let second = generate_run(
    Run::new(&generator)
      .with_plan(second_plan)
      .with_plugins(&[&plugin]),
    &analysis,
    &schema.bind(&analysis),
  )
  .into_output();
  assert!(
    second.file().is_none(),
    "reusing a served object from another tree must be refused"
  );
  assert!(
    second.diagnostics().iter().any(|d| {
      d.code().as_str() == "morandi::codegen::unsupported" && d.to_string().contains("`Product`")
    }),
    "{:#?}",
    second.diagnostics()
  );
}

#[test]
fn example_preserves_qualification_on_colliding_type_names() {
  let text = "type Option { value: Int! }\n\
              type Result { ok: Boolean! }\n\
              type Query { item: Option  status: Result! }\n";
  let (file, _) = build("colliding-example", text, Calls::Shared).expect("schema builds");
  let docs = doc_comments(&file);
  let compact: String = docs.split_whitespace().collect();
  assert!(
    compact.contains(
      "->::core::result::Result<::core::option::Option<shop::schema::Option>,Self::Error,>"
    ),
    "expected rooted shop::schema::Option inside qualified std Option/Result: {docs}"
  );
  assert!(
    compact.contains("->::core::result::Result<shop::schema::Result,Self::Error>"),
    "expected rooted shop::schema::Result inside qualified std Result: {docs}"
  );

  // Two modules or external types sharing a Rust last segment stay distinct from the example root.
  let multi = "scalar First @extern(lang: \"rust\", type: \"crate::a::Id\")\n\
               scalar Second @extern(lang: \"rust\", type: \"crate::b::Id\")\n\
               mod a { type Alpha @~::rust(name: \"Item\") { x: Int! } }\n\
               mod b { type Beta @~::rust(name: \"Item\") { y: Int! } }\n\
               type Query { first: a::Alpha!  second: b::Beta!  id1: First!  id2: Second! }\n";
  let (multi_file, _) =
    build_named("colliding-modules", "shop.graphqlx", multi, Calls::Shared).expect("schema builds");
  let multi_docs = doc_comments(&multi_file);
  let multi_compact: String = multi_docs.split_whitespace().collect();
  assert!(
    multi_compact.contains("::core::result::Result<shop::schema::a::Item,Self::Error>"),
    "expected rooted shop::schema::a::Item in doc example: {multi_docs}"
  );
  assert!(
    multi_compact.contains("::core::result::Result<shop::schema::b::Item,Self::Error>"),
    "expected rooted shop::schema::b::Item in doc example: {multi_docs}"
  );
  assert!(
    multi_compact.contains("::core::result::Result<crate::a::Id,Self::Error>"),
    "expected qualified crate::a::Id in doc example: {multi_docs}"
  );
  assert!(
    multi_compact.contains("::core::result::Result<crate::b::Id,Self::Error>"),
    "expected qualified crate::b::Id in doc example: {multi_docs}"
  );
}

#[test]
fn mismatched_base_form_still_finds_registered_resolve_directive() {
  // Words built in Package form registered on a File-form generator.
  let pkg_options = CodegenOptions::new();
  let words = [&resolver::words(&pkg_options)];
  let file_options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let text = "type Query { item: Item }\n\
              type Item { cost: Int @resolve }\n";
  let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("shop.graphql", text)]);
  let generator = Base::new(file_options);
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
  let output = generate_run(
    Run::new(&generator)
      .with_plan(plugin.plan(&analysis))
      .with_plugins(&[&plugin]),
    &analysis,
    &schema.bind(&analysis),
  )
  .into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let compact: String = resolvers(file).split_whitespace().collect();
  assert!(compact.contains("traitItemResolver"), "{file}");
  assert!(compact.contains("fncost("), "{file}");
  assert!(!compact.contains("::morandi_resolver::lend("), "{file}");

  // Reverse: words built in File form registered on a Package-form generator.
  let file_words_opts = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let file_words = [&resolver::words(&file_words_opts)];
  let pkg_text = "type Query { item: Item }\n\
                  type Item { cost: Int @^::resolver::resolve }\n";
  let root: Package<&str> = Package::new("shop", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("shop.graphqlx", pkg_text)]);
  let generator = Base::new(CodegenOptions::new());
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&file_words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&schema, &analysis, file_words[0]);
  let output = generate_run(
    Run::new(&generator)
      .with_plan(plugin.plan(&analysis))
      .with_plugins(&[&plugin]),
    &analysis,
    &schema.bind(&analysis),
  )
  .into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let compact: String = resolvers(file).split_whitespace().collect();
  assert!(compact.contains("traitItemResolver"), "{file}");
  assert!(compact.contains("fncost("), "{file}");
}

#[test]
fn qualified_associated_type_does_not_panic_in_doc_example() {
  let text = "scalar Amount @extern(lang: \"rust\", type: \"<crate::Cfg as crate::Types>::Amount\")\n\
              type Query { total: Amount! }\n";
  let (file, _) =
    build_named("qself-assoc", "shop.graphqlx", text, Calls::Shared).expect("schema builds");
  assert!(
    file.contains("Result<<crate::Cfg as crate::Types>::Amount, Self::Error>"),
    "expected intact qualified associated type in doc example: {file}"
  );
}

#[test]
fn static_reference_extern_scalar_passes_while_builtin_refs_fail() {
  let ok_text = "scalar Country @extern(lang: \"rust\", type: \"&'static crate::Country\")\n\
                 type Query { country: Country!  countries: [Country!]! }\n";
  let (file, _) =
    build_named("static-ref-ok", "shop.graphqlx", ok_text, Calls::Shared).expect("schema builds");
  assert!(file.contains("fn country("), "{file}");

  for (name, text, expected) in [
    (
      "static-ref-str",
      "scalar StrRef @extern(lang: \"rust\", type: \"&'static str\")\ntype Query { s: StrRef! }\n",
      "error[morandi::codegen::unsupported]: no resolver answers `& 'static :: core :: primitive :: str` yet",
    ),
    (
      "nonstatic-ref",
      "scalar Borrowed @extern(lang: \"rust\", type: \"&crate::Country\")\ntype Query { c: Borrowed! }\n",
      "error[morandi::codegen::unsupported]: no resolver answers `& crate :: Country` yet",
    ),
    (
      "static-ref-std-duration",
      "scalar Dur @extern(lang: \"rust\", type: \"&'static ::std::time::Duration\")\ntype Query { d: Dur! }\n",
      "error[morandi::codegen::unsupported]: no resolver answers `& 'static :: std :: time :: Duration` yet",
    ),
  ] {
    let refused = refused_graphqlx(name, text, Calls::Shared);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
      refused[0].starts_with("error[morandi::codegen::unsupported]: no resolver answers `"),
      "expected unsupported refusal for {name} (approx {expected}), got: {refused:?}"
    );
  }
}

#[test]
fn example_qualifies_local_type_and_preserves_crate_path() {
  let text = "scalar Price @extern(lang: \"rust\", type: \"crate::money::Item\")\n\
              type Query { item: Item }\n\
              type Item { price: Price @resolve }\n";
  let (file, _) = build_named("crate-path-collision", "shop.graphqlx", text, Calls::Shared)
    .expect("schema builds");
  let docs = doc_comments(&file);
  let compact: String = docs.split_whitespace().collect();
  assert!(
    compact.contains("parents:::morandi_resolver::Level<'_,shop::schema::Item>"),
    "expected rooted shop::schema::Item parent in doc example: {docs}"
  );
  assert!(
    compact.contains(
      "::core::result::Result<::morandi_resolver::Each<::core::option::Option<crate::money::Item>>,Self::Error,>"
    ),
    "expected preserved crate::money::Item in doc example: {docs}"
  );
}

#[test]
fn file_form_resolve_works_beside_unrelated_resolver_dependency() {
  let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let words = [&resolver::words(&options)];
  let dep: Package<&str> =
    Package::new("resolver", Layout::Flat, Tier::Std).with_files([SourceFile::new(
      "types.graphqlx",
      "type Extra { x: Int! }\n",
    )]);
  let text = "type Query { item: Item }\n\
              type Item { price: Int! @resolve }\n";
  let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
    .with_dependencies(["resolver"])
    .with_files([SourceFile::new("shop.graphqlx", text)]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[dep]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
  let output = generate_run(
    Run::new(&generator)
      .with_plan(plugin.plan(&analysis))
      .with_plugins(&[&plugin]),
    &analysis,
    &schema.bind(&analysis),
  )
  .into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let compact: String = resolvers(file).split_whitespace().collect();
  assert!(compact.contains("traitItemResolver"), "{file}");
  assert!(compact.contains("fnprice("), "{file}");
  assert!(!compact.contains("::morandi_resolver::lend("), "{file}");
}

#[test]
fn bare_nonzero_name_resolving_to_local_schema_type_passes() {
  let text = "enum Count @rust(name: \"NonZeroU32\") { ONE }\n\
              type Query { c: Count! @repr(lang: \"rust\", type: \"NonZeroU32\") }\n";
  build_named("local-nonzero-name", "shop.graphqlx", text, Calls::Shared)
    .expect("local schema item named NonZeroU32 passes");

  assert_eq!(
    refused_graphqlx(
      "qualified-nonzero-still-refused",
      "type Query { c: Int! @repr(lang: \"rust\", type: \"core::num::NonZeroU32\") }\n",
      Calls::Shared,
    ),
    ["error[morandi::codegen::unsupported]: no resolver answers `NonZeroU32` yet"]
  );
}

#[test]
fn file_form_resolve_ignores_resolver_dependency_defining_same_file_and_directive() {
  let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let words = [&resolver::words(&options)];
  let dep: Package<&str> =
    Package::new("resolver", Layout::Flat, Tier::Std).with_files([SourceFile::new(
      "resolver-builtin.graphqlx",
      "directive @resolve on FIELD_DEFINITION\n",
    )]);
  let text = "type Query { item: Item }\n\
              type Item { price: Int! @resolve(now: true) }\n";
  let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
    .with_dependencies(["resolver"])
    .with_files([SourceFile::new("shop.graphqlx", text)]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[dep]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
  let output = generate_run(
    Run::new(&generator)
      .with_plan(plugin.plan(&analysis))
      .with_plugins(&[&plugin]),
    &analysis,
    &schema.bind(&analysis),
  )
  .into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let compact: String = resolvers(file).split_whitespace().collect();
  assert!(compact.contains("traitItemResolver"), "{file}");
  assert!(compact.contains("fnprice("), "{file}");
  assert!(!compact.contains("::morandi_resolver::lend("), "{file}");
}

#[test]
fn downstream_source_tracks_registered_file_and_rejects_unregistered_or_foreign_analysis() {
  for form in [
    morandi_codegen::BaseForm::File,
    morandi_codegen::BaseForm::Package,
  ] {
    let options = CodegenOptions::new().with_base_form(form);
    let words = resolver::words(&options);
    let unregistered = morandi_codegen::Downstream::new("other", &options)
      .with_definitions("directive @other on FIELD_DEFINITION");
    let routes_only =
      morandi_codegen::Downstream::new("routes", &options).with_route("^::alloc::string", "String");
    let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("shop.graphqlx", "type Query { x: Int! }\n")]);
    let generator = Base::new(options.clone());
    let downstreams = [&words, &routes_only];
    let schema = Schema::new(&generator, &root, &[]).with_downstreams(&downstreams);
    let analysis = schema.analyze(&Limits::new(), &Options::new());

    let source = schema
      .downstream_source(&analysis, &words)
      .expect("registered downstream source found");
    assert_eq!(analysis.sources().source(source).path(), words.file());
    assert_eq!(
      schema.downstream_source(&analysis, &words.clone()),
      Some(source)
    );
    assert_eq!(schema.downstream_source(&analysis, &unregistered), None);
    assert_eq!(schema.downstream_source(&analysis, &routes_only), None);

    // An analysis without that downstream does not match.
    let without_schema = Schema::new(&generator, &root, &[]);
    let without_analysis = without_schema.analyze(&Limits::new(), &Options::new());
    assert_eq!(schema.downstream_source(&without_analysis, &words), None);
  }
}

#[test]
fn reserved_morandi_prefix_is_refused_in_rust_name_repr_and_route() {
  for (name, text) in [
    (
      "rust-name-upper",
      "enum Color @rust(name: \"__MorandiK\") { RED }\n\
       type Query { c: Color }\n",
    ),
    (
      "rust-name-raw",
      "enum Color @rust(name: \"r#__MorandiR\") { RED }\n\
       type Query { c: Color }\n",
    ),
    (
      "rust-name-lower",
      "type Query { x: Int @rust(name: \"__morandi_x\") }\n",
    ),
    (
      "rust-default",
      "type Query { f(x: Int = 1 @rust(default: \"__morandi_fields\")): Int! }\n",
    ),
    (
      "repr-position",
      "enum Color { RED }\n\
       input Choice @oneOf {\n\
         color: Color @repr(lang: \"rust\", type: \"__MorandiK\")\n\
       }\n\
       type Query { f(input: Choice): Int! }\n",
    ),
    (
      "route-schema",
      "enum Color { RED }\n\
       extend schema @repr(for: Color, lang: \"rust\", type: \"__MorandiK\")\n\
       type Query { c: Color }\n",
    ),
    (
      "extern-lifetime",
      "scalar S @extern(lang: \"rust\", type: \"&'__morandi_c str\")\n\
       type Query { s: S }\n",
    ),
  ] {
    let errors = refused_graphqlx(name, text, Calls::Shared);
    assert!(
      errors
        .iter()
        .any(|line| line.starts_with("error[morandi::codegen::invalid-rust-type]:")),
      "expected invalid-rust-type refusal for {name}, got: {errors:?}"
    );
  }

  // `Plan::hold_as` (both `HeldType::new` and `HeldType::beside`) also refuses reserved names.
  let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let words = [&resolver::words(&options)];
  let root: Package<&str> =
    Package::new("schema", Layout::Flat, Tier::Std).with_files([SourceFile::new(
      "shop.graphqlx",
      "enum Color { RED }\ntype Query { c: Color }\n",
    )]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let color = analysis
    .model()
    .defs()
    .into_iter()
    .find(|&id| analysis.model().def(id).name() == "Color")
    .expect("Color");
  for held in [
    morandi_codegen::HeldType::new(syn::parse_quote!(__MorandiK)),
    morandi_codegen::HeldType::beside(syn::parse_quote!(__morandi_color)),
  ] {
    let mut plan = morandi_codegen::Plan::new(&analysis);
    plan.hold_as(color, held);
    let output = generate_run(
      Run::new(&generator).with_plan(plan),
      &analysis,
      &schema.bind(&analysis),
    )
    .into_output();
    assert!(output.file().is_none());
    assert!(
      output
        .diagnostics()
        .iter()
        .any(|d| d.code().as_str() == "morandi::codegen::invalid-rust-type"),
      "{:#?}",
      output.diagnostics()
    );
  }
}

#[test]
fn reserved_morandi_prefix_is_refused_in_attribute_arguments_and_derived_names() {
  for (name, text, arguments) in [
    (
      "attr-arg-in-default",
      "type Query {\n\
         n: Int! @rust(default: \"{ #[derive(__MorandiD)] struct X; 1 }\")\n\
       }\n",
      false,
    ),
    (
      "joined-argument-struct",
      "type Query @rust(name: \"__\") {\n\
         morandi(n: Int!): Int!\n\
       }\n",
      true,
    ),
    (
      "union-import-alias-variant",
      "use ~::Product as __MorandiR\n\
       type Product { id: ID! }\n\
       type Other { id: ID! }\n\
       union Pick = __MorandiR | Other\n\
       type Query { pick: Pick! }\n",
      false,
    ),
  ] {
    let mut options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
    if arguments {
      options = options.with_arguments(Some(morandi_codegen::ArgumentOptions::new()));
    }
    let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("shop.graphqlx", text)]);
    let generator = Base::new(options);
    let schema = Schema::new(&generator, &root, &[]);
    let analysis = schema.analyze(&Limits::new(), &Options::new());
    let output =
      generate_run(Run::new(&generator), &analysis, &schema.bind(&analysis)).into_output();
    assert!(output.file().is_none(), "{name}: expected refusal");
    assert!(
      output
        .diagnostics()
        .iter()
        .any(|d| d.code().as_str() == "morandi::codegen::invalid-rust-type"),
      "{name}: expected invalid-rust-type, got {:#?}",
      output.diagnostics()
    );
  }

  // `TypeFacts::with_field_attr` also walks attribute tokens for reserved prefixes.
  let options = CodegenOptions::new()
    .with_base_form(morandi_codegen::BaseForm::File)
    .with_type_facts([
      morandi_codegen::TypeFacts::of("crate::C").with_field_attr("#[derive(__MorandiD)]")
    ]);
  let root: Package<&str> =
    Package::new("schema", Layout::Flat, Tier::Std).with_files([SourceFile::new(
      "shop.graphqlx",
      "scalar C @extern(lang: \"rust\", type: \"crate::C\")\ntype Query { c: C }\n",
    )]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let output = generate_run(Run::new(&generator), &analysis, &schema.bind(&analysis)).into_output();
  assert!(
    output.file().is_none(),
    "expected TypeFacts field_attr refusal"
  );
  assert!(
    output
      .diagnostics()
      .iter()
      .any(|d| d.code().as_str() == "morandi::codegen::invalid-rust-type"),
    "{:#?}",
    output.diagnostics()
  );
}

/// Extracts the text inside `///` doc comments from `file`.
fn doc_comments(file: &str) -> String {
  file
    .lines()
    .filter_map(|line| line.trim_start().strip_prefix("///"))
    .map(|line| line.strip_prefix(' ').unwrap_or(line))
    .collect::<Vec<_>>()
    .join("\n")
}

#[test]
fn example_qualifies_shop_and_scope_from_example_root_and_preserves_user_super_repr() {
  let text = "type Query { shop: Shop!  scope: Scope! }\n\
              type Shop { id: ID! }\n\
              type Scope { id: ID! }\n";
  let (file, _) = build("shop-and-scope-example", text, Calls::Shared).expect("schema builds");
  let docs = doc_comments(&file);
  assert!(
    docs.contains("impl shop::schema::QueryResolver for Shop"),
    "expected rooted trait path in example: {docs}"
  );
  assert!(
    docs.contains("-> ::core::result::Result<shop::schema::Shop, Self::Error>"),
    "expected rooted shop::schema::Shop return type in example: {docs}"
  );
  assert!(
    docs.contains("-> ::core::result::Result<shop::schema::Scope, Self::Error>"),
    "expected rooted shop::schema::Scope return type in example: {docs}"
  );
  assert!(
    docs.contains("cx: shop::schema::ShopCx<'_, Self>"),
    "expected rooted shop::schema::ShopCx in example: {docs}"
  );
  assert!(
    docs.contains("cx: shop::schema::ScopeCx<'_, Self>"),
    "expected rooted shop::schema::ScopeCx in example: {docs}"
  );
  assert!(
    docs.contains(
      "Written for a schema included as `mod shop`; paths written in `@repr` stay as written."
    ),
    "expected module note in trait docs: {docs}"
  );

  // User-written `super::` in `@repr` must stay untouched (never rewritten on finished tokens).
  let super_repr = "type Query { custom: Int! @repr(lang: \"rust\", type: \"super::Custom\") }\n";
  let (super_file, _) = build_named(
    "user-super-repr",
    "shop.graphqlx",
    super_repr,
    Calls::Shared,
  )
  .expect("schema builds");
  let super_docs = doc_comments(&super_file);
  assert!(
    super_docs.contains("-> ::core::result::Result<super::Custom, Self::Error>"),
    "expected user-written super::Custom preserved verbatim in example: {super_docs}"
  );
  assert!(
    !super_docs.contains("shop::Custom"),
    "must not rewrite user-written super::Custom: {super_docs}"
  );

  // When `Plan::at` sets the tree root, examples use that root directly.
  let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let words = [&resolver::words(&options)];
  let root: Package<&str> =
    Package::new("schema", Layout::Flat, Tier::Std).with_files([SourceFile::new(
      "shop.graphql",
      "type Query { item: Item! }\ntype Item { id: ID! }\n",
    )]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
  let mut plan = plugin.plan(&analysis);
  plan.at(syn::parse_quote!(crate::rows));
  let output = generate_run(
    Run::new(&generator)
      .with_plan(plan)
      .with_plugins(&[&plugin]),
    &analysis,
    &schema.bind(&analysis),
  )
  .into_output();
  let planned_file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let planned_docs = doc_comments(planned_file);
  assert!(
    planned_docs.contains(
      "Written for a schema included at `crate::rows`; paths written in `@repr` stay as written."
    ),
    "expected Plan::at root note in trait docs: {planned_docs}"
  );
  assert!(
    planned_docs.contains("impl crate::rows::schema::QueryResolver for Shop"),
    "expected Plan::at rooted trait path: {planned_docs}"
  );
  assert!(
    planned_docs.contains("cx: crate::rows::schema::ItemCx<'_, Self>"),
    "expected Plan::at rooted context path: {planned_docs}"
  );
  assert!(
    planned_docs.contains("-> ::core::result::Result<crate::rows::schema::Item, Self::Error>"),
    "expected Plan::at rooted return path: {planned_docs}"
  );
}

#[test]
fn example_preserves_associated_constant_specializations() {
  let text = "type Query {\n\
                a: Int! @repr(lang: \"rust\", type: \"crate::Ticket<{crate::Size::<4>::N}>\")\n\
                b: Int! @repr(lang: \"rust\", type: \"crate::Ticket<{crate::Size::<8>::N}>\")\n\
              }\n";
  let (file, _) = build_named(
    "assoc-const-specializations",
    "shop.graphqlx",
    text,
    Calls::Shared,
  )
  .expect("schema builds");
  let docs = doc_comments(&file);
  let compact: String = docs.split_whitespace().collect();
  assert!(
    compact.contains("crate::Ticket<{crate::Size::<4>::N}>"),
    "expected intact Size::<4>::N in example: {docs}"
  );
  assert!(
    compact.contains("crate::Ticket<{crate::Size::<8>::N}>"),
    "expected intact Size::<8>::N in example: {docs}"
  );
}

#[test]
fn interface_without_value_enum_uses_plain_cx_instead_of_missing_alias() {
  let options = CodegenOptions::new()
    .with_base_form(morandi_codegen::BaseForm::File)
    .with_interfaces(morandi_codegen::InterfaceOptions::new().with_value_enum(false));
  let words = [&resolver::words(&options)];
  let text = "interface Node { id: ID! }\n\
              type User implements Node { id: ID! }\n\
              type Query {\n\
                node: Node! @repr(lang: \"rust\", type: \"crate::shop::schema::User\")\n\
                user: User!\n\
              }\n";
  let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("shop.graphqlx", text)]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]).with_downstreams(&words);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let plugin = Resolvers::new(&schema, &analysis, words[0]);
  let output = generate_run(
    Run::new(&generator)
      .with_plan(plugin.plan(&analysis))
      .with_plugins(&[&plugin]),
    &analysis,
    &schema.bind(&analysis),
  )
  .into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let _parsed = syn::parse_file(file).expect("generated file parses");
  let docs = doc_comments(file);
  let compact: String = file.split_whitespace().collect();
  let compact_docs: String = docs.split_whitespace().collect();
  assert!(
    !file.contains("NodeCx"),
    "must not reference unemitted NodeCx alias:\n{file}"
  );
  assert!(
    compact.contains("fnnode(&self,cx:::morandi_resolver::Cx<'_,Self>)"),
    "expected plain ::morandi_resolver::Cx on trait method for interface without value enum:\n{file}"
  );
  assert!(
    compact_docs.contains("asyncfnnode(&self,cx:::morandi_resolver::Cx<'_,Self>,)"),
    "expected plain ::morandi_resolver::Cx in doc example for interface without value enum:\n{docs}"
  );
  assert!(
    file.contains("pub type UserCx<")
      && compact.contains("fnuser(&self,cx:super::schema::UserCx<'_,Self>)"),
    "expected UserCx alias and trait parameter for served object:\n{file}"
  );
  assert!(
    compact_docs.contains("asyncfnuser(&self,cx:shop::schema::UserCx<'_,Self>,)"),
    "expected shop::schema::UserCx in doc example for served object:\n{docs}"
  );
}

#[test]
fn unregistered_resolver_words_are_refused() {
  for form in [
    morandi_codegen::BaseForm::Package,
    morandi_codegen::BaseForm::File,
  ] {
    let options = CodegenOptions::new().with_base_form(form);
    let unregistered = resolver::words(&options);
    let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("shop.graphqlx", "type Query { x: Int! }\n")]);
    let generator = Base::new(options.clone());
    let schema = Schema::new(&generator, &root, &[]);
    let analysis = schema.analyze(&Limits::new(), &Options::new());
    let plugin = Resolvers::new(&schema, &analysis, &unregistered);
    let output = generate_run(
      Run::new(&generator)
        .with_plan(plugin.plan(&analysis))
        .with_plugins(&[&plugin]),
      &analysis,
      &schema.bind(&analysis),
    )
    .into_output();
    assert!(
      output.file().is_none(),
      "{form:?}: unregistered resolver words must refuse generation"
    );
    assert!(
      output
        .diagnostics()
        .iter()
        .any(|d| d.code().as_str() == "morandi::codegen::model-error"),
      "{form:?}: expected model-error, got {:#?}",
      output.diagnostics()
    );

    // A registered downstream that does not define `@resolve` is also refused.
    let other =
      morandi_codegen::Downstream::new("other", &options).with_definitions("scalar Extra\n");
    let downstreams = [&other];
    let schema = Schema::new(&generator, &root, &[]).with_downstreams(&downstreams);
    let analysis = schema.analyze(&Limits::new(), &Options::new());
    let plugin = Resolvers::new(&schema, &analysis, &other);
    let output = generate_run(
      Run::new(&generator)
        .with_plan(plugin.plan(&analysis))
        .with_plugins(&[&plugin]),
      &analysis,
      &schema.bind(&analysis),
    )
    .into_output();
    assert!(
      output.file().is_none(),
      "{form:?}: downstream without @resolve must refuse generation"
    );
    assert!(
      output
        .diagnostics()
        .iter()
        .any(|d| d.code().as_str() == "morandi::codegen::model-error"),
      "{form:?}: expected model-error, got {:#?}",
      output.diagnostics()
    );
  }
}
