//! What a build writes for the resolvers of a schema, in each form of its calls.
//!
//! A golden holds what names `morandi_resolver` alone, since `golden.rs` has the types. That it compiles
//! and answers is `tests/morandi-resolver-shop`'s to show.

use std::path::PathBuf;

use morandi_codegen::{
  Base, CodegenOptions, Downstream, Run, Scalar,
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

/// A directory of its own for one test, with the schema `text` in `file_name` and optional `calls`.
fn build_with(
  name: &str,
  file_name: &str,
  text: &str,
  calls: Option<Calls>,
) -> Result<(String, String), String> {
  let dir = std::env::temp_dir().join(format!("morandi-resolvers-{}-{name}", std::process::id()));
  let schema = dir.join("schema");
  std::fs::create_dir_all(&schema).expect("a directory for the test");
  std::fs::write(schema.join(file_name), text).expect("the schema is written");
  let mut builder = graphql(&schema);
  if let Some(calls) = calls {
    builder = builder.with_calls(calls);
  }
  let built = builder.write_into(&dir, "shop");
  let read = built.map(|files| {
    (
      std::fs::read_to_string(files.rust()).expect("the Rust file"),
      std::fs::read_to_string(files.graphql()).expect("the GraphQL schema"),
    )
  });
  std::fs::remove_dir_all(&dir).expect("the directory is removed");
  read.map_err(|failed| failed.to_string())
}

/// A directory of its own for one test, with the schema `text` in `file_name`.
fn build_named(
  name: &str,
  file_name: &str,
  text: &str,
  calls: Calls,
) -> Result<(String, String), String> {
  build_with(name, file_name, text, Some(calls))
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
      // What a type is made of is reached through that crate too.
      item => item
        .to_token_stream()
        .to_string()
        .replace("morandi_resolver :: __private", "")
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
  two_words_on_a_field: Shared,
    "type Query { a: A } type A { x: Int @sync @blocking }"
    => ["error[morandi::codegen::resolve-misuse]: `@sync` and `@blocking` both stand on `A.x`"];
  two_words_on_an_object: Shared,
    "type Query { a: A } type A @async @sync { x: Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@async` and `@sync` both stand on `A`"];
  two_words_across_extension: Shared,
    "type Query { a: A } type A @sync { x: Int } extend type A @blocking { y(n: Int): Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@sync` and `@blocking` both stand on `A`"];
  two_words_on_schema: Shared,
    "extend schema @sync @async type Query { a: Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@sync` and `@async` both stand on the schema"];
  blocking_on_one_thread: Local,
    "type Query { a: A } type A { x: Int @blocking }"
    => ["error[morandi::codegen::resolve-misuse]: `@blocking` stands on `A.x` in a program whose calls stay on one thread, and would stop it"];
  async_in_blocking_program: Blocking,
    "type Query { a: A } type A { x: Int @async }"
    => ["error[morandi::codegen::resolve-misuse]: `@async` stands on `A.x` in a program of `Calls::Blocking`, which has no futures"];
  async_on_schema_in_blocking_program: Blocking,
    "extend schema @async type Query { a: Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@async` stands on the schema in a program of `Calls::Blocking`, which has no futures"];
  local_disagrees_with_shared: Shared,
    "extend schema @local type Query { a: Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@local` on the schema disagrees with `with_calls(Calls::Shared)`"];
  local_disagrees_with_blocking: Blocking,
    "extend schema @local type Query { a: Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@local` on the schema disagrees with `with_calls(Calls::Blocking)`"];
  a_blocking_source_on_one_thread: Local,
    "type Query { a: Int } type Subscription { b: Int @blocking }"
    => ["error[morandi::codegen::resolve-misuse]: `@blocking` stands on `Subscription.b` in a program whose calls stay on one thread, and would stop it"];
  a_blocking_word_in_an_interface_that_nothing_reaches: Local,
    "type Query { ok: Boolean } interface I { x: Int @blocking } type Spare implements I { x: Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@blocking` stands on `I.x` in a program whose calls stay on one thread, and would stop it"];
  an_async_word_in_an_interface_that_nothing_reaches: Blocking,
    "type Query { ok: Boolean } interface I { x: Int @async } type Spare implements I { x: Int }"
    => ["error[morandi::codegen::resolve-misuse]: `@async` stands on `I.x` in a program of `Calls::Blocking`, which has no futures"];
  a_blocking_word_that_a_nearer_one_overrides: Local,
    "interface I { x: Int @blocking } type A implements I { x: Int @sync } type Query { item: I a: A }"
    => ["error[morandi::codegen::resolve-misuse]: `@blocking` stands on `I.x` in a program whose calls stay on one thread, and would stop it"];
  an_async_word_that_a_nearer_one_overrides: Blocking,
    "interface I { x: Int @async } type A implements I { x: Int @sync } type Query { item: I a: A }"
    => ["error[morandi::codegen::resolve-misuse]: `@async` stands on `I.x` in a program of `Calls::Blocking`, which has no futures"];
  a_field_of_the_events_root: Shared,
    "type Query { sub: Subscription } type Subscription { tick: Int! }"
    => ["error[morandi::codegen::unsupported]: `Query.sub` can give `Subscription`, the root of the subscriptions: the fields of that are sources of events, which no field gives a value of"];
  a_list_of_the_events_root: Shared,
    "type Query { a: A } type A { subs(n: Int): [[Subscription!]] } type Subscription { tick: Int! }"
    => ["error[morandi::codegen::unsupported]: `A.subs` can give `Subscription`, the root of the subscriptions: the fields of that are sources of events, which no field gives a value of"];
  an_interface_of_the_events_root: Shared,
    "interface I { tick: Int! } type Query { any: I } type Subscription implements I { tick: Int! }"
    => ["error[morandi::codegen::unsupported]: `Query.any` can give `Subscription`, the root of the subscriptions: the fields of that are sources of events, which no field gives a value of"];
  a_union_of_the_events_root: Shared,
    "union U = A | Subscription type A { x: Int } type Query { any: [U] } type Subscription { tick: Int! }"
    => ["error[morandi::codegen::unsupported]: `Query.any` can give `Subscription`, the root of the subscriptions: the fields of that are sources of events, which no field gives a value of"];
  packvec_where_the_output_reaches_it: Shared,
    "scalar Blob @extern(lang: \"rust\", type: \"::morandi_resolver::__private::packvec::Bytes\") type Query { ok: Boolean! } type Subscription { data: Blob! }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `bytes` yet"];
  packvec_with_an_empty_list: Shared,
    "scalar Blob @extern(lang: \"rust\", type: \"::morandi_resolver::__private::packvec::Bytes<>\") type Query { ok: Boolean! } type Subscription { data: Blob! }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `bytes` yet"];
  presence_by_the_resolvers_crate: Shared,
    "type Query { check(value: Int! @repr(lang: \"rust\", type: \"::morandi_resolver::Presence<i32>\")): Boolean }"
    => ["error[morandi::codegen::unsupported]: no argument is read as `Presence` yet"];
  presence_by_its_private_module: Shared,
    "type Query { check(value: Int! @repr(lang: \"rust\", type: \"::morandi_resolver::__private::vitrina::Presence<i32>\")): Boolean }"
    => ["error[morandi::codegen::unsupported]: no argument is read as `Presence` yet"];
  a_lent_text_by_the_resolvers_crate: Shared,
    "scalar Label @extern(lang: \"rust\", type: \"&'static ::morandi_resolver::Utf8Bytes\") type Query { a: Label }"
    => ["error[morandi::codegen::unsupported]: no resolver answers `& 'static :: morandi_resolver :: Utf8Bytes` yet"];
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
    "type Query { a: A } type A { x: Int @async @async }"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::duplicate-directive-use`", "error[morandi::schema::duplicate-directive-use]: the directive `@async` is applied to the field `x` of `A` again, and it is not repeatable"];
  a_word_twice_by_extension: Shared,
    "type Query { a: A } type A @sync { x: Int } extend type A @sync { y: Int }"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::duplicate-directive-use`", "error[morandi::schema::duplicate-directive-use]: the directive `@sync` is applied to the type `A` again, and it is not repeatable"];
  a_word_that_it_has_not: Shared,
    "type Query { a: A } type A { x: Int @async(needs: [\"x\"]) }"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::undefined-directive-argument`", "error[morandi::schema::undefined-directive-argument]: the directive `@async` declares no argument named `needs`"];
  word_on_union: Shared,
    "type Query { u: U } type A { x: Int } union U @sync = A"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::unsupported-directive-location`", "error[morandi::schema::unsupported-directive-location]: the directive `@sync` is applied to a union, and its definition does not list `UNION`"];
  word_on_input: Shared,
    "type Query { f(i: In): Int } input In @sync { x: Int }"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::unsupported-directive-location`", "error[morandi::schema::unsupported-directive-location]: the directive `@sync` is applied to an input object, and its definition does not list `INPUT_OBJECT`"];
  word_on_enum: Shared,
    "type Query { c: Color } enum Color @sync { RED }"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::unsupported-directive-location`", "error[morandi::schema::unsupported-directive-location]: the directive `@sync` is applied to an enum, and its definition does not list `ENUM`"];
  word_on_scalar: Shared,
    "type Query { d: Day } scalar Day @sync"
    => ["error[morandi::codegen::analysis-not-ok]: the analysis is not ok: it reports `morandi::schema::unsupported-directive-location`", "error[morandi::schema::unsupported-directive-location]: the directive `@sync` is applied to a scalar, and its definition does not list `SCALAR`"];
}

/// A build of `text` in the file `file_name`, whose scalar `upload` is a file.
fn build_upload(name: &str, file_name: &str, text: &str, upload: &str) -> Result<String, String> {
  let dir = std::env::temp_dir().join(format!("morandi-resolvers-{}-{name}", std::process::id()));
  let schema = dir.join("schema");
  std::fs::create_dir_all(&schema).expect("a directory for the test");
  std::fs::write(schema.join(file_name), text).expect("the schema is written");
  let built = graphql(&schema)
    .with_upload(upload)
    .write_into(&dir, "shop");
  let read = built.map(|files| {
    let sdl = std::fs::read_to_string(files.graphql()).expect("the GraphQL schema");
    assert!(!sdl.contains("extern"), "{sdl}");
    std::fs::read_to_string(files.rust()).expect("the Rust file")
  });
  std::fs::remove_dir_all(&dir).expect("the directory is removed");
  read.map_err(|failed| failed.to_string())
}

/// One Rust type by two paths is one argument of a generic type, which takes one impl for it.
#[test]
fn a_type_by_two_paths_takes_one_impl() {
  let impls = |label: &str| {
    let text = format!(
      "scalar Label @extern(lang: \"rust\", type: \"{label}\")\n\
       type Page<T> {{ first: T! maybe: T }} type Spare {{ a: Page<String> b: Page<Label> }}\n\
       type Query {{ ok: Boolean }}"
    );
    let built = build_named("two-paths", "shop.graphqlx", &text, Calls::Shared);
    let (file, _) = built.unwrap_or_else(|told| panic!("{told}"));
    // The root of the tree has them all.
    let file = syn::parse_file(&file).expect("the output parses");
    let of_trait = file.items.iter().filter_map(|item| {
      let syn::Item::Impl(item) = item else {
        return None;
      };
      let (trait_, _) = item.trait_.as_ref()?;
      let is_it = trait_
        .segments
        .last()?
        .ident
        .to_string()
        .contains("Nullness");
      is_it.then(|| item.self_ty.to_token_stream().to_string())
    });
    of_trait.collect::<Vec<_>>()
  };
  for label in [
    "::morandi_resolver::Utf8Bytes",
    "::morandi_resolver::__private::packvec::Utf8Bytes",
    "::packvec::Utf8Bytes",
    "::morandi_resolver::r#Utf8Bytes",
    "::morandi_resolver::__private::r#packvec::Utf8Bytes",
    "::packvec::Utf8Bytes<>",
  ] {
    let found = impls(label);
    assert_eq!(found.len(), 1, "{label}: {found:?}");
  }
  let found = impls("::labels::Label");
  assert_eq!(found.len(), 2, "{found:?}");
}

/// A run that passes over an error of the analysis has no schema for a server, and says which error it is.
#[test]
fn a_waived_error_leaves_nothing_to_serve() {
  let code = morandi_codegen::graphqlx::schema::MISSING_QUERY_ROOT_OPERATION_TYPE;
  let dir = std::env::temp_dir().join(format!("morandi-resolvers-{}-waived", std::process::id()));
  let schema = dir.join("schema");
  std::fs::create_dir_all(&schema).expect("a directory for the test");
  let text = "type Subscription { tick: Int! }";
  std::fs::write(schema.join("shop.graphql"), text).expect("the schema is written");
  let build = graphql(&schema).with_options(CodegenOptions::new().with_waived([code]));
  let refused = build
    .write_into(&dir, "shop")
    .map_err(|told| told.to_string());
  let written = dir.join("shop.rs").exists();
  std::fs::remove_dir_all(&dir).expect("the directory is removed");
  let refused = refused.expect_err("there is nothing to serve");
  let told = format!("`{code}` is waived, and a schema with that error is none that a server");
  assert_eq!(refused.matches(&told).count(), 1, "{refused}");
  assert!(!written, "{refused}");
}

/// The scalar of a file is said to be one, under the name that the schema has for it.
#[test]
fn an_upload() {
  let text = "scalar File type Query { a: Int } input Two { one: File! more: [File!]! }\n\
              type Mutation { put(file: File!, two: Two): Int }";
  let file = build_upload("upload", "shop.graphql", text, "File");
  let file = file.unwrap_or_else(|failed| panic!("{failed}"));
  assert!(
    file.contains("file: ::morandi_reactor::UploadHandle"),
    "{file}"
  );
  let compact: String = file.split_whitespace().collect();
  for named in [r#"("file")"#, r#"("one")"#, r#"("more")"#] {
    let named = format!(r#"{named}.of_scalar("File")"#);
    assert!(compact.contains(&named), "{named} in {file}");
  }
  let unknown = build_upload("no-upload", "shop.graphql", text, "Upload");
  let unknown = unknown.expect_err("there is no such scalar");
  assert!(unknown.contains("`Upload`"), "{unknown}");
}

/// The scalar is the one that its name leads to, an import too, and an alias of it is the same. A scalar
/// beside it is none, with whatever type.
#[test]
fn an_upload_is_told_by_the_schema() {
  for (kept, name, text) in [
    (
      &["file"][..],
      "import",
      "mod files { scalar File } use files::File type Query { read(file: File!): Int! }",
    ),
    (
      &["file", "all"],
      "alias",
      "scalar File type Handle = File type Same = Handle type Given<T = File!> = T\n\
       type Query { read(file: Same! all: [Given!]): Int! }",
    ),
    (
      &["file"],
      "beside",
      r#"scalar File
         scalar Mode @extern(lang: "rust", type: "::modes::Mode")
         type Query {
           read(file: File! mode: Mode! @repr(lang: "rust", type: "::modes::Own")): Int!
         }"#,
    ),
  ] {
    let file = build_upload(&format!("upload-{name}"), "shop.graphql", text, "File");
    let file = file.unwrap_or_else(|failed| panic!("{name}: {failed}"));
    let compact: String = file.split_whitespace().collect();
    for member in kept {
      let read = format!(r#"("{member}").of_scalar("File")"#);
      assert!(compact.contains(&read), "{name}, {member}: {file}");
    }
    let found = compact.matches("of_scalar").count();
    assert_eq!(found, kept.len(), "{name}: {file}");
  }
}

/// A file is read as the handle of one, whatever type is written: at a place, or for the scalar.
#[test]
fn an_upload_has_no_other_type() {
  for (what, text) in [
    (
      "`File` of `Query.read(file:)`",
      r#"scalar File type Same = File
         type Query { read(file: [Same!]! @repr(lang: "rust", type: "self::Same")): Int! }"#,
    ),
    (
      "`File` of `In.file`",
      r#"scalar File input In { file: File @repr(lang: "rust", type: "::files::Mine") }
         type Query { read(in: In): Int! }"#,
    ),
    (
      "`File`",
      r#"extend schema @repr(for: Same, lang: "rust", type: "::files::Mine")
         scalar File type Same = File type Query { read(file: File!): Int! }"#,
    ),
  ] {
    let refused = build_upload("upload-other", "shop.graphql", text, "File").expect_err(what);
    let told = format!("{what} stands for a file, and a file is read as the handle of one");
    assert_eq!(refused.matches("error[").count(), 1, "{refused}");
    assert!(refused.contains(&told), "{refused}");
  }
}

/// A file is an argument, and no answer: neither what a resolver gives nor what a struct holds.
#[test]
fn an_upload_is_no_answer() {
  for (field, name) in [
    ("read(file: File!): File!", "Query.read"),
    ("all: [File]", "Query.all"),
    ("a: A } type A { held: File", "A.held"),
  ] {
    let text = format!("scalar File type Query {{ ok: Int {field} }}");
    let refused = build_upload("upload-answer", "shop.graphql", &text, "File");
    let refused = refused.expect_err(name);
    let told = format!("`{name}` answers a file, which no resolver does");
    assert!(refused.contains(&told), "{refused}");
  }
  let text = "scalar File type Query { put(file: File!): Int } type Spare { held: File }";
  let built = build_upload("upload-spare", "shop.graphql", text, "File");
  assert!(built.is_ok(), "{built:?}");
}

/// The roots of queries and mutations may be given by a field, and a type of the subscription's root that
/// is no root of it is any other.
#[test]
fn other_roots_are_given_by_fields() {
  for text in [
    "type Query { a: Int again: Query } type Mutation { put: Put } type Put { query: Query }\n\
     type Subscription { put: Put }",
    "schema { query: Query } type Query { of: Subscription } type Subscription { paid: Boolean }",
  ] {
    let built = build("other-roots", text, Calls::Shared);
    assert!(built.is_ok(), "{text}: {built:?}");
  }
}

/// What a build cannot make a file of is said of `with_upload`, whose line in the schema nobody wrote.
#[test]
fn a_wrong_name_of_an_upload_is_told() {
  let text = r#"scalar File enum Mode { A }
                scalar Day @extern(lang: "rust", type: "::days::Day")
                type Query { read(file: File!): Int!  day: Day  mode: Mode  other: String }"#;
  for name in ["Nothing", "String", "Mode", "Day", "^::geo::File"] {
    let refused = build_upload("upload-wrong", "shop.graphql", text, name).expect_err(name);
    let told = format!("`with_upload({name:?})` names no scalar that can stand for a file");
    assert_eq!(refused.matches(&told).count(), 1, "{refused}");
  }
  // A mistake elsewhere is none of its.
  let text = "scalar File type Query { read(file: File!): Nothing }";
  let refused = build_upload("upload-right", "shop.graphql", text, "File").expect_err("Nothing");
  assert!(!refused.contains("with_upload(\""), "{refused}");
}

/// A build of `text`, whose scalars `uploads` are files.
fn build_uploads(name: &str, text: &str, uploads: &[&str]) -> Result<String, String> {
  let dir = std::env::temp_dir().join(format!("morandi-resolvers-{}-{name}", std::process::id()));
  let schema = dir.join("schema");
  std::fs::create_dir_all(&schema).expect("a directory for the test");
  std::fs::write(schema.join("shop.graphql"), text).expect("the schema is written");
  let build = graphql(&schema);
  let build = uploads
    .iter()
    .fold(build, |build, name| build.with_upload(*name));
  let built = build.write_into(&dir, "shop");
  let read = built.map(|files| std::fs::read_to_string(files.rust()).expect("the Rust file"));
  std::fs::remove_dir_all(&dir).expect("the directory is removed");
  read.map_err(|failed| failed.to_string())
}

/// A scalar under a second name is refused, and the help says which name to give.
#[test]
fn an_alias_is_no_name_of_an_upload() {
  let text = "scalar File type Photo = File\n\
              type Query { read(file: File, photo: Photo): Boolean }";
  for names in [&["Photo"][..], &["File", "Photo"]] {
    let refused = build_uploads("upload-alias", text, names).expect_err("an alias");
    assert_eq!(refused.matches("`with_upload(").count(), 1, "{refused}");
    for told in [
      r#"`with_upload("Photo")` names no scalar that can stand for a file"#,
      "name the scalar itself, not an alias or a `use` of it",
    ] {
      assert!(refused.contains(told), "{told} in {refused}");
    }
  }
}

/// A name of an upload is a path and no other text, which could take the names after it with it.
#[test]
fn a_name_of_an_upload_is_a_path() {
  let text = "scalar File scalar Image type Query { ok: Boolean }";
  for name in [
    "File #",
    "two words",
    "",
    "File\n",
    "a::",
    "::File",
    "^::~::File",
  ] {
    let refused = build_uploads("upload-path", text, &[name, "Image"]).expect_err(name);
    let told = format!("`with_upload({name:?})` is given no path of a scalar");
    assert!(refused.contains(&told), "{refused}");
    assert_eq!(refused.matches("error[").count(), 1, "{refused}");
    assert!(!refused.contains("Image"), "{refused}");
  }
}

/// Of several names the wrong one is told, and no other.
#[test]
fn one_wrong_name_among_uploads() {
  let text = "scalar File scalar Image type Query { read(file: File, image: Image): Boolean }";
  let refused = build_uploads("upload-one", text, &["File", "Nothing", "Image"]);
  let refused = refused.expect_err("there is no such scalar");
  let told = refused.matches("`with_upload(").count();
  assert_eq!(told, 1, "{refused}");
  assert!(refused.contains(r#"`with_upload("Nothing")`"#), "{refused}");
}

/// One scalar under several names is one file.
#[test]
fn an_upload_named_twice_is_one() {
  let text = "mod files { scalar Map } use files::Map as Photo scalar File\n\
              type Query { read(file: File, map: Photo): Boolean }";
  let names = [
    "File",
    "~::File",
    "Photo",
    "files::Map",
    "File",
    "~::files::Map",
  ];
  let file = build_uploads("upload-twice", text, &names).unwrap_or_else(|told| panic!("{told}"));
  let once = build_uploads("upload-once", text, &["File", "files::Map"]);
  assert_eq!(Ok(file), once);
  // What is wrong beside them is told as without them.
  let refused = build_uploads("upload-twice-wrong", text, &["File", "~::File", "Nothing"]);
  let refused = refused.expect_err("there is no such scalar");
  assert_eq!(refused.matches("`with_upload(").count(), 1, "{refused}");
  assert!(refused.contains(r#"`with_upload("Nothing")`"#), "{refused}");
}

/// A directive `@extern` of the schema's own takes no file away.
#[test]
fn an_upload_beside_a_directive_called_extern() {
  let schema = |repr: &str| {
    format!(
      "directive @extern(lang: String!, type: String!) on SCALAR\n\
       scalar File type Query {{ check(file: File! {repr}): Boolean }}"
    )
  };
  let file = build_uploads("upload-extern", &schema(""), &["File"]);
  let file = file.unwrap_or_else(|told| panic!("{told}"));
  let compact: String = file.split_whitespace().collect();
  assert!(compact.contains(r#"("file").of_scalar("File")"#), "{file}");
  let other = schema(r#"@repr(lang: "rust", type: "i32")"#);
  let refused = build_uploads("upload-extern-repr", &other, &["File"]).expect_err("another type");
  assert!(refused.contains("stands for a file"), "{refused}");
}

/// A run of one's own says which scalar is a file too: of its own package, of a module, and of another
/// package.
#[test]
fn an_upload_in_a_build_of_ones_own() {
  let run = |names: &[&str], text: &str| {
    let options = CodegenOptions::new();
    let handle = Scalar::new("Picture", "::morandi_reactor::UploadHandle", Tier::Std);
    let files = Downstream::new("files", &options).with_scalar(handle);
    let added = [&resolver::words(&options), &files];
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("app.graphqlx", text)]);
    let generator = Base::new(options);
    let schema = Schema::new(&generator, &root, &[]).with_downstreams(&added);
    let analysis = schema.analyze(&Limits::new(), &Options::new());
    let mut plugin = Resolvers::new(&schema, &analysis, added[0]);
    for name in names {
      plugin = plugin.with_upload(&analysis, name);
    }
    let run = Run::new(&generator).with_plan(plugin.plan(&analysis));
    let run = run.with_plugins(&[&plugin]);
    let output = generate_run(run, &analysis, &schema.bind(&analysis)).into_output();
    match output.file() {
      Some(file) => Ok(file.split_whitespace().collect::<String>()),
      None => {
        let told = output.diagnostics().iter().map(ToString::to_string);
        Err(told.collect::<Vec<_>>())
      }
    }
  };
  let handle = r#"@extern(lang: "rust", type: "::morandi_reactor::UploadHandle")"#;
  let text = format!(
    "scalar File {handle} mod geo {{ scalar Map {handle} }}\n\
     type Query {{ read(one: File!, two: [geo::Map!], three: ^::files::Picture): Int }}"
  );
  let names = ["File", "geo::Map", "^::files::Picture"];
  let file = run(&names, &text).unwrap_or_else(|told| panic!("{told:?}"));
  let scalars = file.match_indices(".of_scalar(").count();
  assert_eq!(scalars, 3, "{file}");
  for (member, scalar) in [("one", "File"), ("two", "Map"), ("three", "Picture")] {
    let read = format!(r#"("{member}").of_scalar("{scalar}")"#);
    assert!(file.contains(&read), "{read} in {file}");
  }
  // Without it they are read by the name that a handle has.
  let file = run(&[], &text).unwrap_or_else(|told| panic!("{told:?}"));
  assert!(!file.contains("of_scalar"), "{file}");

  for name in ["Nothing", "Query", "^::geo::Map"] {
    assert_eq!(
      run(&[name], &text).expect_err(name),
      [format!(
        "`with_upload({name:?})` names no scalar of the schema"
      )]
    );
  }
  // The same wrong name is told once, and a name from a `use` is none of a declaration.
  let told = run(&["Nothing", "Nothing", "~::Nothing"], &text).expect_err("no scalar");
  assert_eq!(told.len(), 1, "{told:?}");
  let text = format!(
    "mod geo {{ scalar File {handle} }} use geo::File as Photo\n\
     type Query {{ check(file: Photo): Boolean }}"
  );
  assert_eq!(
    run(&["Photo"], &text).expect_err("a name from a `use`"),
    ["`with_upload(\"Photo\")` names no scalar of the schema"]
  );
  let file = run(&["geo::File", "~::geo::File"], &text).unwrap_or_else(|told| panic!("{told:?}"));
  assert!(file.contains(r#"("file").of_scalar("File")"#), "{file}");

  let other = format!(
    "scalar File {handle}\n\
     type Query {{ read(one: File @repr(lang: \"rust\", type: \"::files::Mine\")): Int }}"
  );
  let told = run(&["File", "File"], &other).expect_err("another type");
  assert_eq!(told.len(), 1, "{told:?}");
  assert!(told[0].contains("stands for a file"), "{told:?}");
  // Its own type is the handle, by whichever spelling, and no other.
  let typed = |ty: &str| {
    format!(
      "scalar File @extern(lang: \"rust\", type: \"{ty}\") type Query {{ read(one: File): Int }}"
    )
  };
  let file = run(&["File"], &typed("morandi_reactor::UploadHandle"));
  assert!(file.is_ok(), "{file:?}");
  for ty in ["i32", "::files::Mine", "::morandi_reactor::Bytes"] {
    assert_eq!(
      run(&["File", "~::File"], &typed(ty)).expect_err(ty),
      ["`with_upload(\"File\")` names no scalar that can stand for a file"]
    );
  }
  let bare = run(&["File"], "scalar File type Query { read(one: File): Int }");
  let told = bare.expect_err("no type of Rust's");
  assert_eq!(told, ["custom scalar `File` has no Rust type"]);
}

/// What the build adds to a directory stands beside whatever that has.
#[test]
fn an_upload_in_a_file_of_any_name() {
  let text = "scalar Upload type Query { read(file: Upload!): Int }";
  for name in ["with_upload.graphql", "upload.graphql"] {
    let built = build_upload("upload-name", name, text, "Upload");
    assert!(built.is_ok(), "{name}: {built:?}");
  }
}

/// A schema can have a type of any name, also of one that a crate has. So each path to a crate begins
/// with `::`, in the macros' arguments too.
#[test]
fn each_path_to_a_crate_is_its_own() {
  const CRATES: [&str; 7] = [
    "alloc",
    "core",
    "packvec",
    "morandi_reactor",
    "morandi_resolver",
    "std",
    "vitrina",
  ];
  fn bare(tokens: proc_macro2::TokenStream, found: &mut Vec<String>) {
    let tokens: Vec<_> = tokens.into_iter().collect();
    let is_colon = |at: Option<usize>| {
      let token = at.and_then(|at| tokens.get(at));
      matches!(token, Some(proc_macro2::TokenTree::Punct(mark)) if mark.as_char() == ':')
    };
    for (at, token) in tokens.iter().enumerate() {
      match token {
        proc_macro2::TokenTree::Group(group) => bare(group.stream(), found),
        proc_macro2::TokenTree::Ident(name) if CRATES.contains(&name.to_string().as_str()) => {
          let begins = !is_colon(at.checked_sub(1)) || !is_colon(at.checked_sub(2));
          if begins && is_colon(Some(at + 1)) && is_colon(Some(at + 2)) {
            found.push(name.to_string());
          }
        }
        _ => {}
      }
    }
  }
  let types: String = CRATES
    .iter()
    .map(|name| format!("type {name} {{ id: ID! of(n: Int = 1): {name} }}\n"))
    .collect();
  let fields: String = CRATES
    .iter()
    .map(|name| format!(" a_{name}: {name}"))
    .collect();
  let text = format!(
    "{types} scalar File enum E {{ A }} interface I {{ id: ID! }} union U = One | core\n\
     type One implements I {{ id: ID! e: E }}\n\
     input In {{ s: String = \"x\" p: String @rust(presence: true) e: [E!] file: File }}\n\
     input Or @oneOf {{ id: ID file: File }}\n\
     type Query {{ i: I u: U f(in: In, or: Or, file: File): Int {fields} }}\n\
     type Mutation {{ put(file: File!): One }}\n\
     type Subscription {{ s(in: In): One n: Int @sync }}"
  );
  let file = build_upload("crates", "shop.graphql", &text, "File");
  let file = file.unwrap_or_else(|failed| panic!("{failed}"));
  let mut found = Vec::new();
  bare(file.parse().expect("it is Rust"), &mut found);
  assert_eq!(found, [""; 0]);
}

/// A text that may be absent is made of any text as well, and so is an id.
#[test]
fn a_text_that_may_be_absent_is_made_of_any() {
  let dir = std::env::temp_dir().join(format!("morandi-resolvers-{}-texts", std::process::id()));
  let schema = dir.join("schema");
  std::fs::create_dir_all(&schema).expect("a directory for the test");
  let text = "type Query { find(by: By): Int }\n\
              input By { name: String @rust(presence: true) id: ID @rust(presence: true) at: Int @rust(presence: true) }";
  std::fs::write(schema.join("shop.graphql"), text).expect("the schema is written");
  let options = CodegenOptions::new().with_accessors([morandi_codegen::Accessor::Set]);
  let built = graphql(&schema)
    .with_options(options)
    .write_into(&dir, "shop");
  let file = built.map(|files| std::fs::read_to_string(files.rust()).expect("the Rust file"));
  std::fs::remove_dir_all(&dir).expect("the directory is removed");
  let file = file.unwrap_or_else(|failed| panic!("{failed}"));
  let compact: String = file.split_whitespace().collect();
  for method in [
    "with_name(mutself",
    "set_name(&mutself",
    "with_id(mutself",
    "set_id(&mutself",
  ] {
    let (_, takes) = compact
      .split_once(method)
      .unwrap_or_else(|| panic!("{method} in {file}"));
    let takes = takes.split_once(')').expect("its end").0;
    assert!(
      takes.ends_with(":impl::morandi_resolver::IntoText"),
      "{method}: {takes}"
    );
  }
  assert!(
    compact.contains("with_at(mutself,__vitrina_value:::core::primitive::i32)"),
    "{file}"
  );
}

/// The trait of a text may have type arguments, and stands in a path all the same.
#[test]
fn a_text_s_trait_with_an_argument() {
  let options =
    CodegenOptions::new().with_text_params(Some(syn::parse_quote!(crate::IntoText<MyTag>)));
  let root: Package<&str> =
    Package::new("app", Layout::Flat, Tier::Std).with_files([SourceFile::new(
      "app.graphql",
      "type Query { name: String! }",
    )]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]);
  let analysis = schema.analyze(&Limits::new(), &Options::new());
  let output = generate_run(Run::new(&generator), &analysis, &schema.bind(&analysis)).into_output();
  let file = output
    .file()
    .unwrap_or_else(|| panic!("{:#?}", output.diagnostics()));
  let compact: String = file.split_whitespace().collect();
  assert!(
    compact.contains("name:implcrate::IntoText<MyTag>"),
    "{file}"
  );
  assert!(
    compact.contains("<_ascrate::IntoText<MyTag>>::into_text("),
    "{file}"
  );
}

/// A type that a printer cannot print is written as its tokens, in the docs of its trait too.
#[test]
fn an_event_that_no_printer_prints() {
  let text = "scalar Event @extern(lang: \"rust\", type: \"crate::Event<{ #[cfg(any())] macro_rules! m { x } 0 }>\")\n\
              type Query { ok: Boolean! }\n\
              type Subscription { tick: Event! }";
  let (file, _) = build("unprinted", text, Calls::Shared).expect("it is written");
  assert!(file.contains("fn tick("), "{file}");
}

/// What the file is made of is reached through `morandi-resolver` alone.
#[test]
fn whoever_includes_it_depends_on_one_crate() {
  let text = "type Query { a(in: In, text: String): A } type A { id: ID! s: String }\n\
              input In { a: String b: [ID!] = [\"x\"] }";
  let (file, _) = build("paths", text, Calls::Shared).expect("it is written");
  for name in ["::packvec::", "::vitrina::"] {
    let all = file.matches(name).count();
    let through = format!("::morandi_resolver::__private{name}");
    assert!(all > 0, "{name}");
    assert_eq!(all, file.matches(&through).count(), "{name} in {file}");
  }
}

/// A blocking resolver takes a level and is no future, and a root's is asked in the same way.
#[test]
fn blocking_in_a_shared_program() {
  let text = "type Query { a: A @blocking } type A { x: Int @blocking }";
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

/// A build of one's own: another name for the package, another plugin, and the base as a package,
/// where a schema's own `@sync` stands beside `^::resolver::sync` and is not read as ours.
#[test]
fn a_build_of_ones_own() {
  let options = CodegenOptions::new();
  let words = [&resolver::words(&options)];
  let text = "use ^::resolver::sync as asked\n\
              directive @sync on FIELD_DEFINITION\n\
              type Query { a: A }\n\
              type A { mine: Int @sync  theirs: Int @asked }\n";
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
    "lend(|__morandi_row:&Self|{&__morandi_row.mine}",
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

/// An object that no field gives (`implements Node` alone, since `Node` is never named at a field)
/// has no method, whatever word stands in it. So it takes no getter from the interface.
#[test]
fn an_unreached_object_takes_no_getter_away() {
  let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
  let words = [&resolver::words(&options)];
  let text = "type Query { product: Product }\n\
              interface Node { id: ID! }\n\
              type Product implements Node { id: ID! }\n\
              type Attic implements Node { id: ID! @async }\n";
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
  assert_eq!(codes, [""; 0]);
  let file: String = output
    .file()
    .into_iter()
    .flat_map(str::split_whitespace)
    .collect();
  assert_eq!(file.matches("structAttic{id:").count(), 1, "{file}");
}

/// A field leaves its struct where a method is written for it, and nowhere else. A word that the calls
/// forbid is refused on a field whether its object is reached or not, and any other place of it is
/// judged where it decides.
#[test]
fn a_field_with_a_word_is_a_method_or_stays_or_is_refused() {
  let text = |word: &str, is_reached: bool| {
    let reaches = if is_reached { "spare: Spare" } else { "" };
    format!(
      "type Query {{ x: String {reaches} }} type Spare {{ keep: String  stamp: String {word} }}"
    )
  };
  let mut at = 0;
  let mut name = || {
    at += 1;
    format!("a-word-{at}")
  };
  for (calls, forbidden) in [
    (Calls::Shared, None),
    (Calls::Local, Some("@blocking")),
    (Calls::Blocking, Some("@async")),
  ] {
    for is_reached in [true, false] {
      for word in ["@async", "@sync", "@blocking"] {
        let shown = format!("{calls:?}, {word}, reached: {is_reached}");
        let built = build(&name(), &text(word, is_reached), calls);
        if forbidden == Some(word) {
          let refused = built.expect_err(&shown);
          let told = format!("`{word}` stands on `Spare.stamp`");
          assert!(refused.contains(&told), "{shown}: {refused}");
          continue;
        }
        let (file, _) = built.unwrap_or_else(|refused| panic!("{shown}: {refused}"));
        let file: String = file.split_whitespace().collect();
        let held = file.split("structSpare{").nth(1).expect("a struct");
        let held = held.split('}').next().expect("its end");
        assert!(held.contains("keep:"), "{shown}: {held}");
        assert_eq!(held.contains("stamp:"), !is_reached, "{shown}: {held}");
        assert_eq!(file.contains("traitSpareResolver"), is_reached, "{shown}");
      }
    }
  }
  // On the type, where nothing reaches it, the same word decides nothing.
  for (calls, word) in [(Calls::Local, "@blocking"), (Calls::Blocking, "@async")] {
    let text = format!("type Query {{ x: String }} type Spare {word} {{ stamp(at: Int): String }}");
    let (file, _) = build(&name(), &text, calls).expect("it decides nothing");
    let file: String = file.split_whitespace().collect();
    assert!(file.contains("structSpare{stamp:"), "{file}");
  }
}

#[test]
fn schema_names_do_not_collide_with_generated_parameters_or_locals() {
  let text = "type R {\n\
                value: Int!\n\
                row: Int!\n\
                cx: Int!\n\
                args: Int!\n\
                live(args: Int): Int! @sync\n\
                batch: Int! @async\n\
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
  let text = "directive @sync on FIELD_DEFINITION\n\
              type Query { product: Product }\n\
              type Product {\n\
                stored: Int! @sync\n\
                live: Int! @^::resolver::sync\n\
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
              type Item { cost: Int @async }\n";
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
                  type Item { cost: Int @^::resolver::async }\n";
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
              type Item { price: Price @async }\n";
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
              type Item { price: Int! @async }\n";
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
      "directive @sync on FIELD_DEFINITION\n",
    )]);
  let text = "type Query { item: Item }\n\
              type Item { price: Int! @sync }\n";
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
  fn push_attrs(attrs: &[syn::Attribute], out: &mut Vec<String>) {
    for attr in attrs {
      match &attr.meta {
        syn::Meta::NameValue(nv) if nv.path.is_ident("doc") => {
          if let syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(s),
            ..
          }) = &nv.value
          {
            let text = s.value();
            out.push(text.strip_prefix(' ').unwrap_or(&text).to_owned());
          }
        }
        syn::Meta::List(list) if list.path.is_ident("cfg_attr") => {
          let Ok(args) = list.parse_args_with(
            syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
          ) else {
            continue;
          };
          if let Some(syn::Meta::NameValue(nv)) = args.iter().nth(1)
            && nv.path.is_ident("doc")
            && let syn::Expr::Lit(syn::ExprLit {
              lit: syn::Lit::Str(s),
              ..
            }) = &nv.value
          {
            out.push(s.value());
          }
        }
        _ => {}
      }
    }
  }
  fn walk_items(items: &[syn::Item], out: &mut Vec<String>) {
    for item in items {
      match item {
        syn::Item::Mod(m) => {
          push_attrs(&m.attrs, out);
          if let Some((_, inner)) = &m.content {
            walk_items(inner, out);
          }
        }
        syn::Item::Trait(t) => {
          push_attrs(&t.attrs, out);
          for member in &t.items {
            if let syn::TraitItem::Fn(f) = member {
              push_attrs(&f.attrs, out);
            }
          }
        }
        syn::Item::Struct(s) => {
          push_attrs(&s.attrs, out);
          for field in &s.fields {
            push_attrs(&field.attrs, out);
          }
        }
        syn::Item::Enum(e) => {
          push_attrs(&e.attrs, out);
          for variant in &e.variants {
            push_attrs(&variant.attrs, out);
          }
        }
        syn::Item::Impl(imp) => {
          push_attrs(&imp.attrs, out);
          for member in &imp.items {
            if let syn::ImplItem::Fn(f) = member {
              push_attrs(&f.attrs, out);
            }
          }
        }
        syn::Item::Fn(f) => push_attrs(&f.attrs, out),
        syn::Item::Type(t) => push_attrs(&t.attrs, out),
        syn::Item::Const(c) => push_attrs(&c.attrs, out),
        _ => {}
      }
    }
  }
  let parsed = syn::parse_file(file).expect("generated file parses");
  let mut out = Vec::new();
  walk_items(&parsed.items, &mut out);
  out.join("\n")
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

    // A registered downstream that does not define the resolver words is also refused.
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
      "{form:?}: downstream without resolver words must refuse generation"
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

#[test]
fn ladder_each_step_alone() {
  // 1. Own field alone.
  let (file, _) = build(
    "ladder-own-field",
    "type Query { a: A }\n\
     type A { s: Int @sync  b: Int @blocking  l: Int @async }\n",
    Calls::Shared,
  )
  .expect("own-field ladder builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(compact.contains("\"s\",::morandi_resolver::now("), "{file}");
  assert!(
    compact.contains("\"b\",::morandi_resolver::blocking("),
    "{file}"
  );
  assert!(
    compact.contains("\"l\",::morandi_resolver::level("),
    "{file}"
  );

  // 2. Own type alone (applies to methods on the type).
  let (file, _) = build(
    "ladder-own-type",
    "type Query { a: A  b: B }\n\
     type A @sync { x(n: Int): Int }\n\
     type B @blocking { y(n: Int): Int }\n",
    Calls::Shared,
  )
  .expect("own-type ladder builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(compact.contains("\"x\",::morandi_resolver::now("), "{file}");
  assert!(
    compact.contains("\"y\",::morandi_resolver::blocking("),
    "{file}"
  );

  // 3. Interface's field alone (gives object a method and chooses its form).
  let (file, _) = build(
    "ladder-iface-field",
    "type Query { a: A }\n\
     interface I { s: Int @sync  b: Int @blocking  l: Int @async }\n\
     type A implements I { s: Int  b: Int  l: Int }\n",
    Calls::Shared,
  )
  .expect("interface-field ladder builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(compact.contains("\"s\",::morandi_resolver::now("), "{file}");
  assert!(
    compact.contains("\"b\",::morandi_resolver::blocking("),
    "{file}"
  );
  assert!(
    compact.contains("\"l\",::morandi_resolver::level("),
    "{file}"
  );

  // 4. Interface alone (applies to methods of implementing objects).
  let (file, _) = build(
    "ladder-iface",
    "type Query { a: A  b: B }\n\
     interface S @sync { x(n: Int): Int }\n\
     interface Blk @blocking { y(n: Int): Int }\n\
     type A implements S { x(n: Int): Int }\n\
     type B implements Blk { y(n: Int): Int }\n",
    Calls::Shared,
  )
  .expect("interface ladder builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(compact.contains("\"x\",::morandi_resolver::now("), "{file}");
  assert!(
    compact.contains("\"y\",::morandi_resolver::blocking("),
    "{file}"
  );

  // 5. Schema alone (applies to methods across the schema).
  let (file, _) = build(
    "ladder-schema",
    "extend schema @sync\n\
     type Query { a: A }\n\
     type A { x(n: Int): Int }\n",
    Calls::Shared,
  )
  .expect("schema ladder builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(compact.contains("\"a\",::morandi_resolver::now("), "{file}");
  assert!(compact.contains("\"x\",::morandi_resolver::now("), "{file}");
  assert!(!compact.contains("Future"), "{file}");

  // 6. Default with no marks: `@async` under Shared, plain blocking under Blocking.
  let default_sdl = "type Query { a: A }\ntype A { x(n: Int): Int }\n";
  let (shared_file, _) =
    build("ladder-default-shared", default_sdl, Calls::Shared).expect("shared default builds");
  let shared_compact: String = resolvers(&shared_file).split_whitespace().collect();
  assert!(
    shared_compact.contains("\"a\",::morandi_resolver::root("),
    "{shared_file}"
  );
  assert!(
    shared_compact.contains("\"x\",::morandi_resolver::level("),
    "{shared_file}"
  );
  let (blocking_file, _) = build("ladder-default-blocking", default_sdl, Calls::Blocking)
    .expect("blocking default builds");
  let blocking_compact: String = resolvers(&blocking_file).split_whitespace().collect();
  assert!(
    blocking_compact.contains("\"a\",::morandi_resolver::blocking("),
    "{blocking_file}"
  );
  assert!(
    blocking_compact.contains("\"x\",::morandi_resolver::blocking("),
    "{blocking_file}"
  );
  assert!(!blocking_compact.contains("Future"), "{blocking_file}");
}

#[test]
fn ladder_each_step_overrides_the_next() {
  // Own field overrides own type.
  let (file, _) = build(
    "override-field-over-type",
    "type Query { a: A }\n\
     type A @blocking { x: Int @sync  y(n: Int): Int }\n",
    Calls::Shared,
  )
  .expect("field over type builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(compact.contains("\"x\",::morandi_resolver::now("), "{file}");
  assert!(
    compact.contains("\"y\",::morandi_resolver::blocking("),
    "{file}"
  );

  // Own type overrides interface's field, while the interface's field still gives the method.
  let (file, _) = build(
    "override-type-over-iface-field",
    "type Query { a: A }\n\
     interface I { x: Int @sync }\n\
     type A implements I @blocking { x: Int }\n",
    Calls::Shared,
  )
  .expect("type over interface field builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(
    compact.contains("\"x\",::morandi_resolver::blocking("),
    "{file}"
  );
  assert!(!compact.contains("::morandi_resolver::now("), "{file}");

  // Interface's field overrides interface.
  let (file, _) = build(
    "override-iface-field-over-iface",
    "type Query { a: A }\n\
     interface I @blocking { x: Int @sync  y(n: Int): Int }\n\
     type A implements I { x: Int  y(n: Int): Int }\n",
    Calls::Shared,
  )
  .expect("interface field over interface builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(compact.contains("\"x\",::morandi_resolver::now("), "{file}");
  assert!(
    compact.contains("\"y\",::morandi_resolver::blocking("),
    "{file}"
  );

  // Interface overrides schema.
  let (file, _) = build(
    "override-iface-over-schema",
    "extend schema @blocking\n\
     type Query { a: A }\n\
     interface I @sync { x(n: Int): Int }\n\
     type A implements I { x(n: Int): Int }\n",
    Calls::Shared,
  )
  .expect("interface over schema builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(
    compact.contains("\"a\",::morandi_resolver::blocking("),
    "{file}"
  );
  assert!(compact.contains("\"x\",::morandi_resolver::now("), "{file}");

  // Schema overrides default `@async`.
  let (file, _) = build(
    "override-schema-over-default",
    "extend schema @blocking\n\
     type Query { a: A }\n\
     type A { x(n: Int): Int }\n",
    Calls::Shared,
  )
  .expect("schema over default builds");
  let compact: String = resolvers(&file).split_whitespace().collect();
  assert!(
    compact.contains("\"a\",::morandi_resolver::blocking("),
    "{file}"
  );
  assert!(
    compact.contains("\"x\",::morandi_resolver::blocking("),
    "{file}"
  );
}

/// Method names declared in `pub trait <name>` inside `file`.
fn trait_methods(file: &str, trait_name: &str) -> Vec<String> {
  fn find(items: &[syn::Item], target: &str) -> Option<Vec<String>> {
    for item in items {
      match item {
        syn::Item::Trait(tr) if tr.ident == target => {
          return Some(
            tr.items
              .iter()
              .filter_map(|member| match member {
                syn::TraitItem::Fn(method) => Some(method.sig.ident.to_string()),
                _ => None,
              })
              .collect(),
          );
        }
        syn::Item::Mod(module) => {
          if let Some((_, inner)) = &module.content
            && let Some(found) = find(inner, target)
          {
            return Some(found);
          }
        }
        _ => {}
      }
    }
    None
  }
  let parsed = syn::parse_file(file).expect("generated file parses");
  find(&parsed.items, trait_name).unwrap_or_default()
}

#[test]
fn type_and_schema_words_leave_plain_fields_in_struct() {
  let text = "extend schema @sync\n\
              type Query { a: A  b: B }\n\
              interface I @blocking { kept: Int }\n\
              type A @blocking { plain: Int  title: String }\n\
              type B implements I { kept: Int }\n";
  let (file, _) = build("plain-fields-stay", text, Calls::Shared).expect("schema builds");
  let compact: String = file.split_whitespace().collect();
  assert!(!compact.contains("traitAResolver"), "{file}");
  assert!(!compact.contains("traitBResolver"), "{file}");
  assert!(
    compact.contains("lend(|__morandi_row:&Self|&__morandi_row.plain)"),
    "{file}"
  );
  assert!(
    compact.contains("lend(|__morandi_row:&Self|&__morandi_row.title)"),
    "{file}"
  );
  assert!(
    compact.contains("lend(|__morandi_row:&Self|&__morandi_row.kept)"),
    "{file}"
  );
  assert_eq!(trait_methods(&file, "I"), ["kept"], "{file}");
}

#[test]
fn interface_field_mark_gives_objects_method_and_removes_trait_getter() {
  let text = "type Query { n: N  a: A }\n\
              interface N { kept: Int  computed: Int @sync }\n\
              type A implements N { kept: Int  computed: Int }\n";
  let (file, _) = build("iface-field-method", text, Calls::Shared).expect("schema builds");
  let compact: String = file.split_whitespace().collect();
  assert_eq!(trait_methods(&file, "N"), ["kept"], "{file}");
  assert_eq!(trait_methods(&file, "AResolver"), ["computed"], "{file}");
  assert!(
    compact.contains("fncomputed(&self,parent:&A,cx:::morandi_resolver::Cx<'_,Self>)"),
    "{file}"
  );
  assert!(
    compact.contains("\"computed\",::morandi_resolver::now("),
    "{file}"
  );
  assert!(
    compact.contains("lend(|__morandi_row:&Self|&__morandi_row.kept)"),
    "{file}"
  );
}

#[test]
fn conflict_locations_labels_and_object_resolution() {
  let analyze = |text: &str| {
    let options = CodegenOptions::new().with_base_form(morandi_codegen::BaseForm::File);
    let words = [&resolver::words(&options)];
    let root: Package<&str> = Package::new("schema", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("shop.graphql", text)]);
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
    (analysis, output)
  };

  let bounds =
    |loc: morandi_codegen::diagnostic::Location| loc.span().map(|span| (span.start(), span.end()));

  // Two words at one place: error at the second, label at the first.
  let two_text = "type Query { a: A }\ntype A { x: Int @sync @blocking }\n";
  let (analysis, output) = analyze(two_text);
  assert!(output.file().is_none());
  let diag = output
    .diagnostics()
    .iter()
    .find(|d| d.code().as_str() == "morandi::codegen::resolve-misuse")
    .expect("resolve-misuse");
  assert_eq!(
    bounds(diag.primary()),
    Some((
      two_text.find("@blocking").unwrap(),
      two_text.find("@blocking").unwrap() + "@blocking".len()
    )),
    "primary should point at the second mark: {diag:#?}"
  );
  assert_eq!(diag.labels(), 1, "{diag:#?}");
  assert_eq!(
    bounds(diag.label(0).expect("first label").location()),
    Some((
      two_text.find("@sync").unwrap(),
      two_text.find("@sync").unwrap() + "@sync".len()
    )),
    "label should point at the first mark: {diag:#?}"
  );
  let _ = analysis;

  // Two interfaces disagree on one field: error at the object, label at each interface, help "say it on the object".
  let iface_field_text = "type Query { a: A }\n\
                          interface I1 { x: Int @sync }\n\
                          interface I2 { x: Int @async }\n\
                          type A implements I1 & I2 { x: Int }\n";
  let (_, output) = analyze(iface_field_text);
  assert!(output.file().is_none());
  let diag = output
    .diagnostics()
    .iter()
    .find(|d| d.code().as_str() == "morandi::codegen::resolve-misuse")
    .expect("interface field conflict");
  assert_eq!(diag.help(), Some("say it on the object"), "{diag:#?}");
  let a_start = iface_field_text.find("type A").unwrap() + "type ".len();
  assert_eq!(
    bounds(diag.primary()),
    Some((a_start, a_start + 1)),
    "primary should point at object `A`: {diag:#?}"
  );
  assert_eq!(diag.labels(), 2, "{diag:#?}");
  assert_eq!(
    bounds(diag.label(0).expect("first label").location()),
    Some((
      iface_field_text.find("@sync").unwrap(),
      iface_field_text.find("@sync").unwrap() + "@sync".len()
    ))
  );
  assert_eq!(
    bounds(diag.label(1).expect("second label").location()),
    Some((
      iface_field_text.find("@async").unwrap(),
      iface_field_text.find("@async").unwrap() + "@async".len()
    ))
  );

  // Two interfaces disagree on one type: error at the object, label at each interface, help "say it on the object".
  let iface_type_text = "type Query { a: A }\n\
                         interface I1 @sync { x(n: Int): Int }\n\
                         interface I2 @blocking { y(n: Int): Int }\n\
                         type A implements I1 & I2 { x(n: Int): Int  y(n: Int): Int }\n";
  let (_, output) = analyze(iface_type_text);
  assert!(output.file().is_none());
  let diag = output
    .diagnostics()
    .iter()
    .find(|d| d.code().as_str() == "morandi::codegen::resolve-misuse")
    .expect("interface type conflict");
  assert_eq!(diag.help(), Some("say it on the object"), "{diag:#?}");
  let a_start = iface_type_text.find("type A").unwrap() + "type ".len();
  assert_eq!(
    bounds(diag.primary()),
    Some((a_start, a_start + 1)),
    "primary should point at object `A`: {diag:#?}"
  );
  assert_eq!(diag.labels(), 2, "{diag:#?}");
  assert_eq!(
    bounds(diag.label(0).expect("first label").location()),
    Some((
      iface_type_text.find("@sync").unwrap(),
      iface_type_text.find("@sync").unwrap() + "@sync".len()
    ))
  );
  assert_eq!(
    bounds(diag.label(1).expect("second label").location()),
    Some((
      iface_type_text.find("@blocking").unwrap(),
      iface_type_text.find("@blocking").unwrap() + "@blocking".len()
    ))
  );

  // Resolved when the object says it nearer (on the object type or field).
  let resolved_field = "type Query { a: A }\n\
                        interface I1 { x: Int @sync }\n\
                        interface I2 { x: Int @async }\n\
                        type A implements I1 & I2 { x: Int @blocking }\n";
  let (file, _) =
    build("resolved-iface-field", resolved_field, Calls::Shared).expect("field resolves conflict");
  assert!(file.contains("::morandi_resolver::blocking("), "{file}");

  let resolved_type = "type Query { a: A }\n\
                       interface I1 @sync { x(n: Int): Int }\n\
                       interface I2 @blocking { y(n: Int): Int }\n\
                       type A implements I1 & I2 @sync { x(n: Int): Int  y(n: Int): Int }\n";
  let (file, _) =
    build("resolved-iface-type", resolved_type, Calls::Shared).expect("type resolves conflict");
  assert_eq!(
    file.matches("::morandi_resolver::now(").count(),
    2,
    "{file}"
  );
}

/// A word in an interface that nothing reaches decides nothing. On a field it is judged there all the
/// same, as on one of an object, and on the interface itself it is not.
#[test]
fn a_word_in_an_unreached_interface_is_judged_on_its_fields_alone() {
  let text = "type Query { ok: Int }\n\
              interface Unused @sync { a: Int @blocking  b: Int @async }\n\
              interface Spare @blocking { a: Int }\n\
              interface Other @async { a: Int }\n";
  for (calls, told) in [
    (Calls::Shared, None),
    (Calls::Local, Some("`@blocking` stands on `Unused.a`")),
    (Calls::Blocking, Some("`@async` stands on `Unused.b`")),
  ] {
    let built = build("unreached-interface", text, calls);
    match told {
      None => assert!(built.is_ok(), "{calls:?}: {built:?}"),
      Some(told) => {
        let refused = built.expect_err(told);
        assert!(refused.contains(told), "{calls:?}: {refused}");
        assert_eq!(refused.matches("resolve-misuse").count(), 1, "{refused}");
      }
    }
  }
}

#[test]
fn schema_local_selects_local_calls_and_agrees_with_explicit_local() {
  let text = "extend schema @local\n\
              type Query { a: A }\n\
              type A { x: Int @async }\n";
  let (from_schema, sdl) =
    build_with("schema-local-only", "shop.graphql", text, None).expect("extend schema @local");
  assert!(!sdl.contains('@'), "{sdl}");
  let shown = resolvers(&from_schema);
  assert!(shown.contains("::morandi_resolver::Local"), "{shown}");
  assert!(!shown.contains("::morandi_resolver::Shared"), "{shown}");
  assert!(!shown.contains("::core::marker::Send"), "{shown}");

  let (with_matching, _) = build("schema-local-matching", text, Calls::Local)
    .expect("matching with_calls(Calls::Local) succeeds");
  assert_eq!(resolvers(&with_matching), shown);

  let bad = "extend schema @local @blocking\ntype Query { a: Int }\n";
  let failed = build_with("schema-local-blocking", "shop.graphql", bad, None)
    .expect_err("blocking on a @local schema is refused");
  assert!(
    failed.contains("error[morandi::codegen::resolve-misuse]: `@blocking` stands on the schema in a program whose calls stay on one thread, and would stop it"),
    "{failed}"
  );
}

#[test]
fn sync_on_root_in_all_three_call_forms() {
  let text = "type Query { ping(n: Int): Int! @sync  bare: Int! @sync }\n";
  for (label, calls, kind_path) in [
    (
      "sync-root-shared",
      Calls::Shared,
      "::morandi_resolver::Shared",
    ),
    ("sync-root-local", Calls::Local, "::morandi_resolver::Local"),
    (
      "sync-root-blocking",
      Calls::Blocking,
      "::morandi_resolver::Local",
    ),
  ] {
    let (file, _) = build(label, text, calls).expect("sync root builds");
    let shown = resolvers(&file);
    let compact: String = shown.split_whitespace().collect();
    assert!(!shown.contains("Future"), "{label}: {shown}");
    assert!(shown.contains(kind_path), "{label}: {shown}");
    assert!(
      compact.contains(
        "fnping(&self,args:&QueryPingArgs,cx:::morandi_resolver::Cx<'_,Self>,)->::core::result::Result<::core::primitive::i32,Self::Error>;"
      ),
      "{label}: {shown}"
    );
    assert!(
      compact.contains(
        "fnbare(&self,cx:::morandi_resolver::Cx<'_,Self>,)->::core::result::Result<::core::primitive::i32,Self::Error>;"
      ),
      "{label}: {shown}"
    );
    assert_eq!(
      compact
        .matches(
          "::morandi_resolver::now(|__morandi_resolver:&__MorandiR,_:&::morandi_resolver::Root,"
        )
        .count(),
      2,
      "{label}: {shown}"
    );
  }
}

#[test]
fn unreached_object_keeps_its_fields_under_interface_marks() {
  for (label, text) in [
    (
      "unreached-iface-field",
      "type Query { ok: Boolean }\n\
       interface I { x: Int @sync }\n\
       type Unused implements I { x: Int }\n",
    ),
    (
      "unreached-iface-type",
      "type Query { ok: Boolean }\n\
       interface I @sync { x: Int }\n\
       type Unused implements I { x: Int }\n",
    ),
    (
      "mixed-reached-and-unreached-iface-field",
      "type Query { used: Used }\n\
       interface I { x: Int @sync }\n\
       type Used implements I { x: Int }\n\
       type Unused implements I { x: Int }\n",
    ),
  ] {
    let (file, _) = build(label, text, Calls::Shared).expect("builds without error");
    let parsed = syn::parse_file(&file).expect("generated file parses");
    let items: Vec<&syn::Item> = parsed
      .items
      .iter()
      .filter_map(|item| match item {
        syn::Item::Mod(m) => m.content.as_ref().map(|(_, items)| items.iter()),
        _ => None,
      })
      .flatten()
      .collect();
    let unused = items
      .iter()
      .find_map(|item| match item {
        syn::Item::Struct(s) if s.ident == "Unused" => Some(s),
        _ => None,
      })
      .unwrap_or_else(|| panic!("{label}: missing `struct Unused`"));
    assert!(
      unused
        .fields
        .iter()
        .any(|f| f.ident.as_ref().is_some_and(|id| id == "x")),
      "{label}: `Unused` lost its `x` field:\n{file}"
    );
    assert!(
      !items
        .iter()
        .any(|item| matches!(item, syn::Item::Trait(t) if t.ident == "UnusedResolver")),
      "{label}: unreached `Unused` should have no resolver trait:\n{file}"
    );
  }
}

#[test]
fn only_deciding_words_are_judged_against_calls_and_each_word_reports_once() {
  // `@blocking` on an interface, which a nearer word overrides, is not refused under `@local`. On a field
  // of it, it is.
  let overridden_blocking = "extend schema @local\n\
                             interface I @blocking { x(n: Int): Int }\n\
                             type A implements I @sync { x(n: Int): Int }\n\
                             type Query { a: A }\n";
  let (file, _) = build_with(
    "overridden-blocking",
    "shop.graphql",
    overridden_blocking,
    None,
  )
  .expect("overridden `@blocking` should not be refused under `@local`");
  assert!(file.contains("::morandi_resolver::now("), "{file}");

  // Overridden `@async` on the schema or on an object with no method is not refused under `Blocking`.
  let overridden_async = "extend schema @async\n\
                          type Query { ok: Boolean @sync  a: A @sync }\n\
                          type A @async { plain: Int }\n";
  let (file, _) = build("overridden-async", overridden_async, Calls::Blocking)
    .expect("`@async` that decides no method should not be refused under `Blocking`");
  assert!(!file.contains("Future"), "{file}");

  // One word deciding several methods produces a single report at that word.
  for (label, calls, text, expected) in [
    (
      "schema-async-many-methods",
      Calls::Blocking,
      "extend schema @async\ntype Query { a: Int  b: Int  c: Int }\n",
      "error[morandi::codegen::resolve-misuse]: `@async` stands on the schema in a program of `Calls::Blocking`, which has no futures",
    ),
    (
      "type-blocking-many-methods",
      Calls::Local,
      "type Query { a: A }\ntype A @blocking { x(n: Int): Int  y(n: Int): Int }\n",
      "error[morandi::codegen::resolve-misuse]: `@blocking` stands on `A` in a program whose calls stay on one thread, and would stop it",
    ),
    (
      "iface-blocking-many-implementors",
      Calls::Local,
      "type Query { a: A  b: B }\n\
       interface I { x: Int @blocking }\n\
       type A implements I { x: Int }\n\
       type B implements I { x: Int }\n",
      "error[morandi::codegen::resolve-misuse]: `@blocking` stands on `I.x` in a program whose calls stay on one thread, and would stop it",
    ),
  ] {
    let failed = build(label, text, calls).expect_err("expected refusal");
    let errors: Vec<&str> = failed
      .lines()
      .filter(|line| line.starts_with("error"))
      .collect();
    assert_eq!(errors, [expected], "{label}:\n{failed}");
  }
}
