//! Unit tests for GraphQLx lowering internals.

use std::{format, string::String, vec::Vec};

use morandi_lexer::limits::{MAX_NESTING_DEPTH, SyntacticLimits};
use morandi_parser::graphqlx::Syntactic;
use tokora::diagnostic::Diagnose;

use super::{
  Lowering, MAX_TEXT_BYTES, Side,
  names::Position,
  text::{self, Work},
  union_member_key, values,
  walk::{Held, Use},
};
use crate::graphqlx::{
  Analysis, DefId, DiagnosticKind, Diagnostics, Layout, Limits, Member, Model, Options, Package,
  SourceFile, Tier, TyId, analyze, analyze_with,
};

/// Analyzes `text` as the root package's one file, asserting that it is ok.
fn analyzed(text: &str) -> Analysis {
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("schema.graphqlx", text)]);
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
  assert!(analysis.is_ok(), "{text}: {:?}", analysis.diagnostics());
  analysis
}

/// Lowers `text` and returns the lowered SDL together with its search counts.
fn lowered_work(text: &str) -> (String, Work) {
  let analysis = analyzed(text);
  let (lowered, work) = Lowering::new()
    .lower_counted(&analysis)
    .unwrap_or_else(|refused: Diagnostics| panic!("{text}: {refused:?}"));
  (String::from(lowered.sdl()), work)
}

/// A schema where `In<T>` and `Sc<T>` each carry `apps` applications of `@a` before `@oneOf` or
/// `@specifiedBy`, and are reached at `2^depth` distinct type arguments without growth.
fn repeated_applications_schema(depth: usize, apps: usize) -> String {
  let mut text = String::from(
    "directive @a repeatable on INPUT_OBJECT | SCALAR\n\
     input L<T> { x: T }\n\
     input R<T> { x: T }\n",
  );
  let repeated = " @a".repeat(apps);
  text.push_str(&format!("input In<T>{repeated} @oneOf {{ v: T }}\n"));
  text.push_str(&format!(
    "scalar Sc<T>{repeated} @specifiedBy(url: \"https://example.com\")\n"
  ));
  for level in 0..depth {
    let next = level + 1;
    text.push_str(&format!(
      "input A{level}<T> {{ l: A{next}<L<T>> r: A{next}<R<T>> }}\n"
    ));
  }
  text.push_str(&format!(
    "input A{depth}<T> {{ i: In<T> s: Sc<T> }}\n\
     type Query {{ f(a: A0<Int>): Int }}\n"
  ));
  text
}

/// A schema where `Opts<U>` declares `count` fields and an open default sets every one of them
/// in scrambled order.
fn input_object_literal_schema(count: usize) -> String {
  let mut fields = String::new();
  let mut entries = String::new();
  // Walk a coprime stride so field names are not already sorted when indexed.
  let stride = 7;
  assert!(count.is_power_of_two());
  for step in 0..count {
    let index = (step * stride) % count;
    fields.push_str(&format!(" f{index:04}: U"));
    if step != 0 {
      entries.push_str(", ");
    }
    entries.push_str(&format!("f{index:04}: 1"));
  }
  format!(
    "input Opts<U> {{{fields} }}\n\
     input R<T = Int> {{ v: Opts<T> = {{ {entries} }} }}\n\
     type Query {{ q(r: R<Int>): Int }}\n"
  )
}

/// A schema where `E` declares `count` values and an open default names the last value `count`
/// times.
fn enum_literal_schema(count: usize) -> String {
  let mut values = String::new();
  let stride = 7;
  assert!(count.is_power_of_two());
  let mut last = String::new();
  for step in 0..count {
    let index = (step * stride) % count;
    let name = format!("V{index:04}");
    values.push(' ');
    values.push_str(&name);
    if step + 1 == count {
      last = name;
    }
  }
  let items: Vec<&str> = core::iter::repeat_n(last.as_str(), count).collect();
  format!(
    "enum E {{{values} }}\n\
     input R<T = E> {{ v: [T] = [{}] }}\n\
     type Query {{ q(r: R<E>): Int }}\n",
    items.join(", ")
  )
}

/// Searching `@oneOf` and `@specifiedBy` is memoized per definition rather than repeated for each
/// instantiation.
#[test]
fn directive_application_lookup_is_linear() {
  let (small_sdl, small) = lowered_work(&repeated_applications_schema(3, 32));
  let (large_sdl, large) = lowered_work(&repeated_applications_schema(6, 128));
  assert!(small_sdl.contains("@oneOf"));
  assert!(small_sdl.contains("@specifiedBy(url: \"https://example.com\")"));
  assert!(large_sdl.contains("@oneOf"));
  assert!(large_sdl.contains("@specifiedBy(url: \"https://example.com\")"));
  assert_eq!(small.applications, 2 * (32 + 1));
  assert_eq!(large.applications, 2 * (128 + 1));
}

/// Looking up fields of an input object literal under a type parameter scales sub-quadratically.
#[test]
fn open_input_object_field_lookup_is_not_quadratic() {
  let (small_n, large_n) = if cfg!(miri) {
    (16usize, 128usize)
  } else {
    (32usize, 512usize)
  };
  let (small_sdl, small) = lowered_work(&input_object_literal_schema(small_n));
  let (large_sdl, large) = lowered_work(&input_object_literal_schema(large_n));
  assert!(small_sdl.contains("f0000: 1"));
  assert!(large_sdl.contains(&format!("f{:04}: 1", large_n - 1)));
  assert!(small.member_comparisons > 0);
  // A quadratic scan performs n*(n+1)/2 = 131,328 comparisons at n=512 (~248x the n=32 count).
  let quadratic = (large_n as u64) * (large_n as u64 + 1) / 2;
  assert!(
    large.member_comparisons < quadratic / 3,
    "comparisons at n={large_n}: {} (quadratic: {quadratic})",
    large.member_comparisons
  );
  assert!(
    large.member_comparisons < small.member_comparisons * 80,
    "small={}, large={}",
    small.member_comparisons,
    large.member_comparisons
  );
}

/// Looking up enum values in a literal under a type parameter scales sub-quadratically.
#[test]
fn open_enum_value_lookup_is_not_quadratic() {
  let (small_n, large_n) = if cfg!(miri) {
    (16usize, 64usize)
  } else {
    (32usize, 512usize)
  };
  let (small_sdl, small) = lowered_work(&enum_literal_schema(small_n));
  let (large_sdl, large) = lowered_work(&enum_literal_schema(large_n));
  assert!(small_sdl.contains("v: [E] = ["));
  assert!(large_sdl.contains("v: [E] = ["));
  assert!(small.member_comparisons > 0);
  // A quadratic scan performs n*n = 262,144 comparisons at n=512 (256x the n=32 count).
  let quadratic = (large_n as u64) * (large_n as u64);
  assert!(
    large.member_comparisons < quadratic / 3,
    "comparisons at n={large_n}: {} (quadratic: {quadratic})",
    large.member_comparisons
  );
  assert!(
    large.member_comparisons < small.member_comparisons * 80,
    "small={}, large={}",
    small.member_comparisons,
    large.member_comparisons
  );
}

/// An unreported `Untold` default fails closed with `unsupported-in-graphql` and truncates the
/// partial default text, for both closed and open defaults.
#[test]
fn untold_default_arm_fails_closed() {
  for (source, closed) in [
    ("type Query { f(a: Int = 1): Int }", true),
    (
      "input R<T = Int> { v: T = 1 } type Query { f(r: R<Int>): Int }",
      false,
    ),
  ] {
    let analysis = analyzed(source);
    let lowered = Lowering::new().build_named(&analysis).expect("named");
    let (&held, _) = lowered
      .named
      .uses
      .iter()
      .find(|&(held, _): &(&Held, &Use)| analysis.model().member(held.member).default().is_some())
      .expect("one defaulted member");
    let reports =
      values::settle_untold_for_test(&lowered, held.member, held.ty, closed, analysis.ceiling())
        .expect_err("unreported untold fails closed");
    assert_eq!(reports.len(), 1, "{source}");
    assert_eq!(
      reports.iter().next().expect("one report").code(),
      DiagnosticKind::UnsupportedInGraphql.code(),
      "{source}"
    );
  }
}

/// A member whose lowered type entry is absent fails closed with `unsupported-in-graphql`.
#[test]
fn missing_member_type_arm_fails_closed() {
  let analysis = analyzed("type Query { x: Int }");
  let mut lowered = Lowering::new().build_named(&analysis).expect("named");
  lowered.named.uses.clear();
  let reports = text::write(
    &lowered,
    MAX_TEXT_BYTES,
    MAX_NESTING_DEPTH,
    analysis.ceiling(),
  )
  .err()
  .expect("missing member type fails closed");
  assert_eq!(reports.len(), 1);
  assert_eq!(
    reports.iter().next().expect("one report").code(),
    DiagnosticKind::UnsupportedInGraphql.code()
  );
}

/// A type with no lowered GraphQL name fails closed with `unsupported-in-graphql`.
#[test]
fn missing_type_name_arm_fails_closed() {
  let analysis = analyzed("type Query { x: Int }");
  let mut lowered = Lowering::new().build_named(&analysis).expect("named");
  let used = *lowered.named.uses.values().next().expect("one field use");
  lowered.named.called.remove(&Position {
    ty: used.ty,
    side: Side::Output,
  });
  let reports = text::write(
    &lowered,
    MAX_TEXT_BYTES,
    MAX_NESTING_DEPTH,
    analysis.ceiling(),
  )
  .err()
  .expect("missing type name fails closed");
  assert_eq!(reports.len(), 1);
  assert_eq!(
    reports.iter().next().expect("one report").code(),
    DiagnosticKind::UnsupportedInGraphql.code()
  );
}

/// A rootless lowering with no root-named type and no schema description omits the `schema` block
/// and writes a parseable type-system document.
#[test]
fn rootless_lowering_without_root_names_omits_schema_block() {
  let analysis = analyzed("type User { id: ID! } type Root { u: User } schema { query: Root }");
  let mut lowered = Lowering::new().build_named(&analysis).expect("named");
  lowered.named.roots = [None; 3];
  let written = text::write(
    &lowered,
    MAX_TEXT_BYTES,
    MAX_NESTING_DEPTH,
    analysis.ceiling(),
  )
  .expect("rootless lowering without root-named types writes valid SDL");
  assert!(!written.sdl.contains("schema {"));
  assert!(written.sdl.contains("type User {"));
  assert!(written.sdl.contains("type Root {"));
  #[cfg(feature = "graphql")]
  {
    lowered.apply_text(written);
    let reports = lowered
      .schema()
      .expect_err("GraphQL rejects a schema with no query root");
    assert_eq!(
      reports.iter().next().expect("one report").code(),
      crate::graphqlx::schema::MISSING_QUERY_ROOT_OPERATION_TYPE
    );
  }
}

/// A rootless lowering that reaches a type named `Query`, `Mutation` or `Subscription`, or carries
/// a schema description, refuses instead of writing an invalid empty `schema { }` block or
/// silently promoting a type to a root.
#[test]
fn rootless_lowering_refuses_empty_schema_block() {
  for source in [
    "mod m { type Query { x: Int } } type Root { q: ~::m::Query } schema { query: Root }",
    "\"App schema\" schema { query: Root } type Root { x: Int }",
  ] {
    let analysis = analyzed(source);
    let mut lowered = Lowering::new().build_named(&analysis).expect("named");
    lowered.named.roots = [None; 3];
    let reports = text::write(
      &lowered,
      MAX_TEXT_BYTES,
      MAX_NESTING_DEPTH,
      analysis.ceiling(),
    )
    .err()
    .expect("rootless schema block must fail closed");
    assert_eq!(reports.len(), 1, "{source}");
    assert_eq!(
      reports.iter().next().expect("one report").code(),
      DiagnosticKind::UnsupportedInGraphql.code(),
      "{source}"
    );
  }
}

/// Re-parsing a default literal honors `Lowering::with_max_nesting_depth`, and a literal deeper
/// than the configured ceiling is refused at its source with a resource-limit diagnostic naming
/// `with_max_nesting_depth`.
#[test]
fn literal_default_honors_max_nesting_depth() {
  let deep = format!("{}1{}", "[".repeat(26), "]".repeat(26));
  let parser = Syntactic::with_limits(SyntacticLimits::with_max_nesting_depth(32));
  for source in [
    format!("scalar Day input R<T = Day> {{ v: T = {deep} }} type Query {{ f(r: R<Day>): Int }}"),
    format!("scalar Day type Query {{ f(a: Day = {deep}): Int }}"),
  ] {
    let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
      .with_files([SourceFile::new("schema.graphqlx", source.as_str())]);
    let (analysis, _) = analyze_with(&parser, &root, &[], &Limits::new(), &Options::new());
    assert!(analysis.is_ok(), "{source}: {:?}", analysis.diagnostics());

    let reports = Lowering::new()
      .lower(&analysis)
      .expect_err("default nesting ceiling refuses deeper literal");
    assert_eq!(reports.len(), 1, "{source}");
    let report = reports.iter().next().expect("one report");
    assert_eq!(
      report.code(),
      DiagnosticKind::ResourceLimit.code(),
      "{source}"
    );
    let span = report.primary().span().expect("default has a span");
    assert_eq!(&source[span.start()..span.end()], deep.as_str(), "{source}");
    let message = format!("{report}");
    assert!(
      message.contains("with_max_nesting_depth"),
      "{source}: {message}"
    );
    assert!(
      report
        .help()
        .is_some_and(|help: &str| help.contains("with_max_nesting_depth")),
      "{source}: {:?}",
      report.help()
    );

    let lowered = Lowering::new()
      .with_max_nesting_depth(32)
      .lower(&analysis)
      .unwrap_or_else(|refused: Diagnostics| panic!("{source}: {refused:?}"));
    assert!(lowered.sdl().contains(deep.as_str()), "{source}");
  }

  // Lowering the ceiling below the parser default also refuses shallower defaults at their source.
  let source = "input R<T = Int> { v: [[T]] = [[1]] } type Query { f(r: R<Int>): Int }";
  let analysis = analyzed(source);
  let reports = Lowering::new()
    .with_max_nesting_depth(1)
    .lower(&analysis)
    .expect_err("nesting ceiling of 1 refuses `[[1]]`");
  assert_eq!(reports.len(), 1);
  let report = reports.iter().next().expect("one report");
  assert_eq!(report.code(), DiagnosticKind::ResourceLimit.code());
  let span = report.primary().span().expect("default has a span");
  assert_eq!(&source[span.start()..span.end()], "[[1]]");
  assert!(format!("{report}").contains("with_max_nesting_depth"));

  let lowered = Lowering::new()
    .with_max_nesting_depth(2)
    .lower(&analysis)
    .expect("nesting ceiling of 2 admits `[[1]]`");
  assert!(lowered.sdl().contains("v: [[Int]] = [[1]]"));
}

/// Repeated converted objects referencing a shared custom-scalar literal parse that literal once
/// per shared literal table row rather than once per emitted copy.
#[test]
fn converted_object_caches_shared_custom_scalar_literals() {
  let (pad_bytes, copy_count) = if cfg!(miri) {
    (256usize, 8usize)
  } else {
    (16 * 1024, 64)
  };
  let pad = " ".repeat(pad_bytes);
  let copies: Vec<&str> = core::iter::repeat_n("SEED", copy_count).collect();
  let source = format!(
    "scalar Json\n\
     input Cell<T = f32> {{\n\
       x: T = 16777217.0\n\
       raw: Json = [{pad}1{pad}]\n\
       tag: Int\n\
     }}\n\
     const SEED: Cell<f32> = {{ tag: 1 }}\n\
     type Query {{\n\
       many(items: [Cell<f64>!] = [{}]): Int\n\
     }}\n",
    copies.join(", ")
  );
  let (sdl, work) = lowered_work(&source);
  assert_eq!(work.literal_parses, 1, "{work:?}");
  let expected_entry = "{x: 16777216.0, raw: [1], tag: 1}";
  assert_eq!(sdl.matches(expected_entry).count(), copy_count, "{sdl}");

  // A shared unspellable custom-scalar literal is also refused cleanly across converted uses.
  let bad = "\
scalar Json
input Cell<T = f32> {
  x: T = 16777217.0
  raw: Json = 1_000
  tag: Int
}
const SEED: Cell<f32> = { tag: 1 }
type Query {
  first(a: Cell<f64> = SEED): Int
  second(b: Cell<f64> = SEED): Int
}
";
  let bad_analysis = analyzed(bad);
  let reports = Lowering::new()
    .lower(&bad_analysis)
    .expect_err("GraphQLx underscore integer literal is refused for custom scalar");
  assert!(reports.has_errors());
  assert_eq!(
    reports.iter().next().expect("one report").code(),
    DiagnosticKind::UnsupportedInGraphql.code()
  );

  // Tight `max_text_bytes` rejects a literal whose rendered form cannot fit in the output budget.
  let tight_analysis = analyzed(&source);
  let tight_reports = Lowering::new()
    .with_max_text_bytes(64)
    .lower(&tight_analysis)
    .expect_err("tight max_text_bytes refuses full schema");
  assert_eq!(
    tight_reports.iter().next().expect("one report").code(),
    DiagnosticKind::ResourceLimit.code()
  );
}

/// Distinct nested input-union branches that close to the same union are refused, naming both
/// occurrences, regardless of whether the union is also reached on the output side first.
#[test]
fn nested_input_union_collapsing_choices_is_refused() {
  let source = "\
input Box<T> { v: T! }
union Inner<T> = Box<T>
union Pick = Inner<Int> | Inner<Int!>
type Query { f(x: Pick = Box<Int!> { v: 1 }): Int }
";
  let analysis = analyzed(source);
  let reports = Lowering::new()
    .lower(&analysis)
    .expect_err("collapsing nested input union choices must be refused");
  let report = reports.iter().next().expect("one report");
  assert_eq!(report.code(), DiagnosticKind::LoweredNameCollision.code());
  let primary = report.primary().span().expect("primary span");
  assert_eq!(&source[primary.start()..primary.end()], "Inner<Int!>");
  let secondary = report
    .label(0)
    .and_then(|label| label.location().span())
    .expect("secondary label span");
  assert_eq!(&source[secondary.start()..secondary.end()], "Inner<Int>");

  // Output-then-input visit order must still detect the input collision.
  let both_sides = "\
scalar Tag<T>
union Inner<T> = Tag<T>
union Pick = Inner<Int> | Inner<Int!>
type Query { out: Pick  f(x: Pick): Int }
";
  let both_analysis = analyzed(both_sides);
  let both_reports = Lowering::new()
    .lower(&both_analysis)
    .expect_err("output-first union must still refuse collapsing input choices");
  assert_eq!(
    both_reports.iter().next().expect("one report").code(),
    DiagnosticKind::LoweredNameCollision.code()
  );

  // Two distinct outer union instantiations reaching the same inner occurrence must name the two
  // distinct outer members rather than repeating the inner occurrence twice.
  let shared_inner = "\
input Box<T> { v: T! }
input Hold<T> { v: T }
union Inner<T> = Box<T>
union Wrap<T> = Inner<T> | Hold<T>
union Pick = Wrap<Int> | Wrap<Int!>
type Query { f(x: Pick): Int }
";
  let shared_analysis = analyzed(shared_inner);
  let shared_reports = Lowering::new()
    .lower(&shared_analysis)
    .expect_err("shared inner union across distinct outer instantiations must be refused");
  let shared_report = shared_reports.iter().next().expect("one report");
  assert_eq!(
    shared_report.code(),
    DiagnosticKind::LoweredNameCollision.code()
  );
  let shared_primary = shared_report.primary().span().expect("primary span");
  assert_eq!(
    &shared_inner[shared_primary.start()..shared_primary.end()],
    "Wrap<Int!>"
  );
  let shared_secondary = shared_report
    .label(0)
    .and_then(|label| label.location().span())
    .expect("secondary span");
  assert_eq!(
    &shared_inner[shared_secondary.start()..shared_secondary.end()],
    "Wrap<Int>"
  );
}

/// Introspection types cannot be union members and are refused at the member occurrence rather
/// than silently dropped.
#[test]
fn union_member_introspection_type_is_refused() {
  let source = "\
type User { id: ID }
union Result = User | __Type
type Query { result: Result }
";
  let analysis = analyzed(source);
  let reports = Lowering::new()
    .lower(&analysis)
    .expect_err("introspection object in union must be refused");
  let report = reports.iter().next().expect("one report");
  assert_eq!(report.code(), DiagnosticKind::UnsupportedInGraphql.code());
  let span = report.primary().span().expect("member span");
  assert_eq!(&source[span.start()..span.end()], "__Type");

  let input_source = "\
union Filter = Int | __TypeKind
type Query { f(x: Filter): Int }
";
  let input_analysis = analyzed(input_source);
  let input_reports = Lowering::new()
    .lower(&input_analysis)
    .expect_err("introspection enum in input union must be refused");
  let input_report = input_reports.iter().next().expect("one report");
  assert_eq!(
    input_report.code(),
    DiagnosticKind::UnsupportedInGraphql.code()
  );
  let input_span = input_report.primary().span().expect("member span");
  assert_eq!(
    &input_source[input_span.start()..input_span.end()],
    "__TypeKind"
  );
}

/// A converted input-object default refuses to silently drop an excluded filled field whose type
/// names a type parameter.
#[test]
fn converted_default_refuses_excluded_generic_filled_field() {
  let source = "\
input Options<T = f32> {
  visible: Int
  hidden: T = 0.1
}
const C: Options<f32> = { visible: 1 }
type Query { f(x: Options<f64> = C): Int }
";
  let analysis = analyzed(source);
  let reports = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower(&analysis)
    .expect_err("excluded generic filled entry on a converted default must be refused");
  assert_eq!(
    reports.iter().next().expect("one report").code(),
    DiagnosticKind::UnsupportedInGraphql.code()
  );
}

/// `f32` defaults emit the exact widened `f64` decimal so a GraphQL double reader observes the
/// same number.
#[test]
fn f32_default_emits_exact_widened_double_decimal() {
  let expected = format!("{:?}", f64::from(0.1_f32));
  assert_eq!(expected, "0.10000000149011612");
  for source in [
    "type Query { f(x: f32 = 0.1): Int }",
    "input R<T = f32> { x: T = 0.1 } type Query { f(r: R<f32>): Int }",
  ] {
    let analysis = analyzed(source);
    let lowered = Lowering::new().lower(&analysis).expect("lowering succeeds");
    assert!(
      lowered.sdl().contains(&expected),
      "{source} -> {}",
      lowered.sdl()
    );
  }
}

/// Generic byte-list defaults lower to Base64 strings just like closed `bytes` defaults.
#[test]
fn open_byte_list_default_lowers_to_base64() {
  let source = "\
input Payload<T = bytes> {
  data: T = [65]
  empty: T = []
  pair: [T] = [[65, 66], []]
}
type Query { f(x: Payload<bytes>): Int }
";
  let analysis = analyzed(source);
  let lowered = Lowering::new().lower(&analysis).expect("lowering succeeds");
  let sdl = lowered.sdl();
  assert!(sdl.contains(r#"data: Bytes = "QQ==""#), "{sdl}");
  assert!(sdl.contains(r#"empty: Bytes = """#), "{sdl}");
  assert!(sdl.contains(r#"pair: [Bytes] = ["QUI=", ""]"#), "{sdl}");
}

/// `with_max_nesting_depth` measures only brackets inside the default literal, not the synthetic
/// enclosing input-object brace used to re-parse it.
#[test]
fn max_nesting_depth_excludes_synthetic_enclosing_brace() {
  let list_source = "scalar Json type Query { f(x: Json = [1]): Int }";
  let list_analysis = analyzed(list_source);
  let lowered = Lowering::new()
    .with_max_nesting_depth(1)
    .lower(&list_analysis)
    .expect("nesting depth 1 must admit `[1]`");
  assert!(lowered.sdl().contains("= [1]"), "{}", lowered.sdl());

  let zero_err = Lowering::new()
    .with_max_nesting_depth(0)
    .lower(&list_analysis)
    .expect_err("nesting depth 0 must refuse `[1]`");
  assert_eq!(
    zero_err.iter().next().expect("one report").code(),
    DiagnosticKind::ResourceLimit.code()
  );

  let scalar_source = "scalar Json type Query { f(x: Json = 1): Int }";
  let scalar_analysis = analyzed(scalar_source);
  let scalar_lowered = Lowering::new()
    .with_max_nesting_depth(0)
    .lower(&scalar_analysis)
    .expect("nesting depth 0 must admit a flat scalar literal");
  assert!(
    scalar_lowered.sdl().contains("= 1"),
    "{}",
    scalar_lowered.sdl()
  );
}

/// Finds a definition in `model` by its unqualified name.
fn def_by_name(model: &Model, name: &str) -> DefId {
  model
    .defs()
    .into_iter()
    .find(|&id: &DefId| model.def(id).name() == name)
    .unwrap_or_else(|| panic!("missing definition `{name}`"))
}

/// Finds the resolved type of `owner.field` in `model`.
fn field_ty_of(model: &Model, owner: &str, field: &str) -> TyId {
  let def = model.def(def_by_name(model, owner));
  let member = def
    .fields()
    .into_iter()
    .find(|&id| model.member(id).name() == field)
    .unwrap_or_else(|| panic!("missing field `{owner}.{field}`"));
  let written = model.member(member).ty().expect("field has a type");
  model.type_expr(written).ty()
}

/// Generated type names beginning with `__` (reserved for GraphQL introspection) are refused.
#[test]
fn generated_type_name_beginning_with_double_underscore_is_refused() {
  for source in [
    "scalar _Type  type _<T> { value: T }  type Query { x: _<_Type> }",
    "enum _ { V }  scalar _A  type Query { m: HashMap<_, _A> }",
  ] {
    let analysis = analyzed(source);
    let reports = Lowering::new()
      .lower(&analysis)
      .expect_err("generated name beginning with `__` must be refused");
    assert_eq!(
      reports.iter().next().expect("one report").code(),
      DiagnosticKind::InvalidGraphqlName.code(),
      "{source}"
    );
  }
}

/// `name_of` returns `None` for a `NonZero` type on a side where that `NonZero` was never reached,
/// even if its inner scalar was reached on that side.
#[test]
fn name_of_returns_none_for_unreached_nonzero_side() {
  let source = "type Query { n(x: Int): NonZero<i32> }";
  let analysis = analyzed(source);
  let lowered = Lowering::new().lower(&analysis).expect("lowering succeeds");
  let ret_ty = field_ty_of(analysis.model(), "Query", "n");
  let closed = lowered.closed(ret_ty).expect("return type is closed");
  assert_eq!(lowered.name_of(closed, Side::Output), Some("Int"));
  assert_eq!(lowered.name_of(closed, Side::Input), None);
}

/// `union_member_key` returns `None` for a member that resolves to a union (which flattens into
/// its own members), while still naming lists of unions and non-union members.
#[test]
fn union_member_key_returns_none_for_nested_union_member() {
  let source = "\
union Inner = Int | String
type Alias = Inner
union Outer = Inner | [Inner] | Boolean
union Aliased = Alias | Boolean
type Query { f(x: Outer, y: Aliased): Int }
";
  let analysis = analyzed(source);
  let model = analysis.model();
  let outer = model.def(def_by_name(model, "Outer")).union_members();
  assert_eq!(outer.len(), 3);
  assert_eq!(union_member_key(model, outer[0]), None);
  assert_eq!(
    union_member_key(model, outer[1]).as_deref(),
    Some("innerList")
  );
  assert_eq!(
    union_member_key(model, outer[2]).as_deref(),
    Some("boolean")
  );

  let aliased = model.def(def_by_name(model, "Aliased")).union_members();
  assert_eq!(aliased.len(), 2);
  assert_eq!(union_member_key(model, aliased[0]), None);
  assert_eq!(
    union_member_key(model, aliased[1]).as_deref(),
    Some("boolean")
  );
}

/// An input-union member key length check measures the generated key, not the raw alias spelling
/// before underscores are stripped.
#[test]
fn long_underscore_alias_short_member_key_is_accepted() {
  let alias = format!("A{}", "_".repeat(255));
  let source = format!(
    "type {alias} = Int\n\
     union Pick = {alias} | String\n\
     type Query {{ f(x: Pick): Int }}\n"
  );
  let analysis = analyzed(&source);
  let model = analysis.model();
  let member = model.def(def_by_name(model, "Pick")).union_members()[0];
  assert_eq!(union_member_key(model, member).as_deref(), Some("a"));
  let lowered = Lowering::new()
    .lower(&analysis)
    .expect("1-byte generated key must be accepted");
  assert!(lowered.sdl().contains("  a: Int\n"), "{}", lowered.sdl());

  // A generated key that actually exceeds 255 octets is still refused.
  let too_long = "A".repeat(256);
  let long_source = format!(
    "type {too_long} = Int\n\
     union Pick = {too_long} | String\n\
     type Query {{ f(x: Pick): Int }}\n"
  );
  let long_analysis = analyzed(&long_source);
  let long_err = Lowering::new()
    .lower(&long_analysis)
    .expect_err("256-byte generated key must be refused");
  assert_eq!(
    long_err.iter().next().expect("one report").code(),
    DiagnosticKind::InvalidGraphqlName.code()
  );
}

/// Extra roots added in opposite orders, and equal-name generic instantiations reached in opposite
/// traversal orders, produce the exact same lowered SDL.
#[test]
fn extra_root_order_does_not_change_lowered_sdl() {
  let source = "\
scalar A
scalar AB
scalar BC
scalar C
union U<T, V> = T | V
union Left = U<A, BC>
union Right = U<AB, C>
type Hold { left: Left  right: Right }
type Query { x: Int }
";
  let analysis = analyzed(source);
  let model = analysis.model();
  let left = field_ty_of(model, "Hold", "left");
  let right = field_ty_of(model, "Hold", "right");

  let lr = Lowering::new()
    .with_type(left)
    .with_type(right)
    .lower(&analysis)
    .expect("left-then-right lowers");
  let rl = Lowering::new()
    .with_type(right)
    .with_type(left)
    .lower(&analysis)
    .expect("right-then-left lowers");
  assert_eq!(lr.sdl(), rl.sdl());

  // Equal-name instantiations reached through Query fields in opposite orders must also order
  // their wrapper groups structurally rather than by traversal-assigned row numbers.
  let first = "\
scalar A
scalar AB
scalar BC
scalar C
union U<T, V> = T | V
union Left = U<A, BC>
union Right = U<AB, C>
type Query { a: Left  b: Right }
";
  let second = "\
scalar A
scalar AB
scalar BC
scalar C
union U<T, V> = T | V
union Left = U<A, BC>
union Right = U<AB, C>
type Query { b: Right  a: Left }
";
  let first_analysis = analyzed(first);
  let second_analysis = analyzed(second);
  let first_lowered = Lowering::new()
    .lower(&first_analysis)
    .expect("first order lowers");
  let second_lowered = Lowering::new()
    .lower(&second_analysis)
    .expect("second order lowers");
  let first_names: Vec<&str> = first_lowered.types().map(|ty| ty.name()).collect();
  let second_names: Vec<&str> = second_lowered.types().map(|ty| ty.name()).collect();
  assert_eq!(first_names, second_names);
}

#[test]
fn converted_default_refuses_excluded_closed_field_with_param_default() {
  let source = "\
union C = Int | u8
input Holder<T = Int> { h: C = T(1)  v: T }
const SEED: Holder<Int> = {}
type Query { f(x: Holder<u8> = SEED): Int }
";
  let analysis = analyzed(source);
  let reports = Lowering::new()
    .without(|m: Member<'_>| m.name() == "h")
    .lower(&analysis)
    .expect_err("excluded field whose default depends on `T` must be refused");
  assert_eq!(
    reports.iter().next().expect("one report").code(),
    DiagnosticKind::UnsupportedInGraphql.code()
  );
}

#[test]
fn converted_default_allows_excluded_unchanged_empty_list_field() {
  let source = "\
input H<T, U> { h: [T] = []  v: U }
const SEED: H<Int, Int> = {}
type Query { f(x: H<Int, String> = SEED): Int }
";
  let analysis = analyzed(source);
  let lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "h")
    .lower(&analysis)
    .expect("excluded field whose filled value matches the empty list default should lower");
  assert!(lowered.sdl().contains("= {}"), "{}", lowered.sdl());

  // An excluded scalar field whose concrete type and default value are unchanged across the
  // conversion is also safe to omit.
  let unchanged_scalar = "\
input Box<T = i32, U = i32> { hidden: T = 1  other: U }
const C: Box<i32, i32> = {}
type Query { q(b: Box<i32, i64> = C): i32 }
";
  let scalar_analysis = analyzed(unchanged_scalar);
  let scalar_lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower(&scalar_analysis)
    .expect("unchanged excluded scalar default should lower");
  assert!(
    scalar_lowered.sdl().contains("= {}"),
    "{}",
    scalar_lowered.sdl()
  );

  // An excluded non-empty list field whose filled elements match its open default is also safe to
  // omit across a conversion.
  let unchanged_list = "\
input B<T = i32> { keep: bool  h: [T] = [1] }
const C: B<i32> = {}
type Query { f(x: B<i16> = C): bool }
";
  let list_analysis = analyzed(unchanged_list);
  let list_lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "h")
    .lower(&list_analysis)
    .expect("unchanged excluded list default should lower");
  assert!(
    list_lowered.sdl().contains("x: BI16 = {}"),
    "{}",
    list_lowered.sdl()
  );

  // Repeated converted constants reuse the cached parsed open default instead of reparsing it.
  let repeated = format!(
    "input B<T = bytes> {{ keep: bool  h: T = [1] }}\n\
     const C: B<bytes> = {{}}\n\
     type Query {{ f(x: [B<bytes!>] = [{}]): bool }}\n",
    ["C"; 64].join(", ")
  );
  let repeated_analysis = analyzed(&repeated);
  let (repeated_lowered, work) = Lowering::new()
    .without(|m: Member<'_>| m.name() == "h")
    .lower_counted(&repeated_analysis)
    .expect("repeated converted constants should lower");
  assert_eq!(work.open_parses, 1, "{work:?}");
  assert_eq!(
    repeated_lowered.sdl().matches("{}").count(),
    64,
    "{}",
    repeated_lowered.sdl()
  );

  // Exceeding `with_max_nesting_depth` while comparing an excluded open default reports
  // `ResourceLimit`, not `UnsupportedInGraphql`.
  let deep_source = "\
input B<T = bytes> { keep: bool  h: T = [1] }
const C: B<bytes> = {}
type Query { f(x: B<bytes!> = C): bool }
";
  let deep_analysis = analyzed(deep_source);
  let deep_reports = Lowering::new()
    .without(|m: Member<'_>| m.name() == "h")
    .with_max_nesting_depth(0)
    .lower(&deep_analysis)
    .expect_err("nesting depth 0 must reject `[1]` with ResourceLimit");
  assert_eq!(
    deep_reports.iter().next().expect("one report").code(),
    DiagnosticKind::ResourceLimit.code()
  );
  let shallow_lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "h")
    .with_max_nesting_depth(1)
    .lower(&deep_analysis)
    .expect("nesting depth 1 accepts `[1]`");
  assert!(
    shallow_lowered.sdl().contains("= {}"),
    "{}",
    shallow_lowered.sdl()
  );
}

#[test]
fn open_bare_param_empty_map_default_lowers_to_empty_list() {
  let source = "\
input Box<T = HashMap<string, i32>> { v: T = map!{} }
input Bag<T = HashSet<i32>> { s: T = set!{} }
type Query { f(x: Box, y: Bag): Int }
";
  let analysis = analyzed(source);
  let lowered = Lowering::new()
    .lower(&analysis)
    .expect("empty map and set defaults through type parameters should lower to `[]`");
  assert!(
    lowered.sdl().contains("v: [StringIntEntryInput!] = []"),
    "{}",
    lowered.sdl()
  );
  assert!(
    lowered.sdl().contains("s: [Int!] = []"),
    "{}",
    lowered.sdl()
  );
}

/// Parameter-substituted long underscore identifiers are normalized once per row rather than
/// rescanned for every outer union that flattens them.
#[test]
fn param_substituted_member_key_normalization_is_linear() {
  let build = |unions: usize, underscores: usize| -> u64 {
    let name = format!("A{}", "_".repeat(underscores));
    let mut source = format!(
      "scalar {name}\n\
       type Erase<X> = Int\n\
       union U<T> = Erase<T>\n\
       union Inner = U<{name}>\n"
    );
    let mut fields = String::new();
    for i in 0..unions {
      source.push_str(&format!("union U{i} = Inner\n"));
      fields.push_str(&format!(" x{i}: U{i}"));
    }
    source.push_str(&format!(
      "input Args {{{fields} }}\n\
       type Query {{ f(x: Args): Int }}\n"
    ));
    let analysis = analyzed(&source);
    let lowered = Lowering::new().lower(&analysis).expect("lowering succeeds");
    assert!(lowered.sdl().contains("eraseA: Int"), "{}", lowered.sdl());
    lowered.named.key_scan_bytes
  };
  let small = build(8, 128);
  let large = build(64, 4096);
  // Each distinct identifier is scanned once: `large` scans O(L) bytes, not O(N * L) = 262,144+.
  assert!(small < 256, "small={small}");
  assert!(large < 4200, "large={large}");

  // A substituted list whose unnormalized name exceeds 255 bytes still yields its short key.
  let long_scalar = format!("A{}", "_".repeat(251));
  let list_source = format!(
    "scalar {long_scalar}\n\
     union Inner<T> = T | bool\n\
     union U = Inner<[{long_scalar}]> | i32\n\
     type Query {{ q(x: U): i32 }}\n"
  );
  let list_analysis = analyzed(&list_source);
  let list_lowered = Lowering::new()
    .lower(&list_analysis)
    .expect("substituted list with short normalized key must lower");
  assert!(
    list_lowered
      .sdl()
      .contains(&format!("  aList: [{long_scalar}]\n")),
    "{}",
    list_lowered.sdl()
  );
}

#[test]
fn deeply_nested_union_collision_names_diverging_members() {
  let source = "\
input V<T> { x: T! }
union Leaf<T> = V<T>
union Mid<T, S> = Leaf<T> | S
union Both = Mid<Int, Boolean> | Mid<Int!, String>
union Top = Both
type Query { f(x: Top): Int }
";
  let analysis = analyzed(source);
  let reports = Lowering::new()
    .lower(&analysis)
    .expect_err("deeply nested collapsing input union must be refused");
  let report = reports.iter().next().expect("one report");
  assert_eq!(report.code(), DiagnosticKind::LoweredNameCollision.code());
  let primary = report.primary().span().expect("primary span");
  let secondary = report
    .label(0)
    .and_then(|label| label.location().span())
    .expect("secondary span");
  assert_eq!(&source[primary.start()..primary.end()], "Mid<Int!, String>");
  assert_eq!(
    &source[secondary.start()..secondary.end()],
    "Mid<Int, Boolean>"
  );

  // Leaf collisions reached through distinct outer union instantiations also name the diverging
  // outer occurrences rather than repeating the inner leaf declaration.
  let leaf_source = "\
input Box<T> { v: T! }
union Inner<T> = Box<T> | [T]
union Outer = Inner<i32> | Inner<i32!>
type Query { f(x: Outer): i32 }
";
  let leaf_analysis = analyzed(leaf_source);
  let leaf_reports = Lowering::new()
    .lower(&leaf_analysis)
    .expect_err("collapsing leaf union member must be refused");
  let leaf_report = leaf_reports.iter().next().expect("one report");
  assert_eq!(
    leaf_report.code(),
    DiagnosticKind::LoweredNameCollision.code()
  );
  let leaf_primary = leaf_report.primary().span().expect("primary span");
  let leaf_secondary = leaf_report
    .label(0)
    .and_then(|label| label.location().span())
    .expect("secondary span");
  assert_eq!(
    &leaf_source[leaf_primary.start()..leaf_primary.end()],
    "Inner<i32!>"
  );
  assert_eq!(
    &leaf_source[leaf_secondary.start()..leaf_secondary.end()],
    "Inner<i32>"
  );

  // Distinct leaf rows whose normalized union field keys collide through a shared generic union
  // also report the diverging outer occurrences instead of pointing to `T` twice.
  let key_source = "\
scalar foo
scalar WrapFoo
input Wrap<T> { v: T }
union R<T> = T
union U = R<Wrap<foo>> | R<WrapFoo>
type Query { f(a: U): bool }
";
  let key_analysis = analyzed(key_source);
  let key_reports = Lowering::new()
    .lower(&key_analysis)
    .expect_err("colliding normalized union keys must be refused");
  let key_report = key_reports.iter().next().expect("one report");
  assert_eq!(
    key_report.code(),
    DiagnosticKind::LoweredNameCollision.code()
  );
  let key_primary = key_report.primary().span().expect("primary span");
  let key_secondary = key_report
    .label(0)
    .and_then(|label| label.location().span())
    .expect("secondary span");
  assert_eq!(
    &key_source[key_primary.start()..key_primary.end()],
    "R<WrapFoo>"
  );
  assert_eq!(
    &key_source[key_secondary.start()..key_secondary.end()],
    "R<Wrap<foo>>"
  );
}

#[test]
fn converted_default_allows_excluded_unchanged_object_field() {
  // Empty input object default matching an excluded field across conversion.
  let empty_rec = "\
input Rec { n: Int }
input Box<T = Rec> { visible: Int  hidden: T = {} }
const C: Box<Rec> = {}
type Query { q(x: Box<Rec!> = C): Int }
";
  let analysis = analyzed(empty_rec);
  let lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower(&analysis)
    .expect("unchanged excluded empty object default should lower");
  assert!(
    lowered.sdl().contains("q(x: BoxRecNonNull = {}): Int"),
    "{}",
    lowered.sdl()
  );

  // Nested object with explicit fields in reverse order and omitted defaulted fields matches
  // field by field.
  let nested_rec = "\
input Inner { k: Int = 7  m: Int = 9 }
input Outer { a: Int = 1  b: Inner = { k: 7 } }
input Box<T = Outer> { visible: Int  hidden: T = { b: { m: 9, k: 7 } } }
const C: Box<Outer> = {}
type Query { q(x: Box<Outer!> = C): Int }
";
  let nested_analysis = analyzed(nested_rec);
  let nested_lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower(&nested_analysis)
    .expect("unchanged nested object default with defaulted omitted fields should lower");
  assert!(
    nested_lowered
      .sdl()
      .contains("q(x: BoxOuterNonNull = {}): Int"),
    "{}",
    nested_lowered.sdl()
  );

  // Explicit null in an open object default matches an explicit null entry, and single-object
  // coercion into a list matches `{}` inside `[Rec]`.
  let null_and_list = "\
input Rec { a: Int }
input Box<T = Rec, L = [Rec]> { visible: Int  hidden: T = { a: null }  list: L = {} }
const C: Box<Rec, [Rec]> = {}
type Query { q(x: Box<Rec!, [Rec!]> = C): Int }
";
  let null_analysis = analyzed(null_and_list);
  let null_lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden" || m.name() == "list")
    .lower(&null_analysis)
    .expect("explicit null and single-object list coercion in open object defaults should match");
  assert!(
    null_lowered.sdl().contains("= {}"),
    "{}",
    null_lowered.sdl()
  );

  // Generic inner object whose omitted field default changes across conversion must still be
  // refused (fail closed).
  let changed_inner = "\
union Choice = Int | u8
input Inner<U = Int> { x: Choice = U(1) }
input Box<T = Inner<Int>> { visible: Int  hidden: T = {} }
const C: Box<Inner<Int>> = {}
type Query { q(x: Box<Inner<u8>> = C): Int }
";
  let changed_analysis = analyzed(changed_inner);
  let changed_reports = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower(&changed_analysis)
    .expect_err("excluded object field whose nested default depends on `U` must be refused");
  assert_eq!(
    changed_reports.iter().next().expect("one report").code(),
    DiagnosticKind::UnsupportedInGraphql.code()
  );
}

#[test]
fn repeated_converted_numeric_default_does_not_rescan_digits() {
  let zeroes = "0".repeat(4096);
  let copies = ["C"; 64].join(", ");

  let int_source = format!(
    "input Box<T = Int> {{ visible: Int  hidden: T = {zeroes} }}\n\
     const C: Box<Int> = {{}}\n\
     type Query {{ q(x: [Box<Int!>] = [{copies}]): Int }}\n"
  );
  let int_analysis = analyzed(&int_source);
  let (int_lowered, int_work) = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower_counted(&int_analysis)
    .expect("repeated converted integer default should lower");
  assert_eq!(int_work.open_parses, 1, "{int_work:?}");
  assert!(
    int_work.number_scan_bytes < 5000,
    "expected linear digit scan, got {int_work:?}"
  );
  assert_eq!(int_lowered.sdl().matches("{}").count(), 64);

  // Leading zeroes before non-zero digits are also normalized once.
  let nonzero_source = format!(
    "input Box<T = Int> {{ visible: Int  hidden: T = {zeroes}42 }}\n\
     const C: Box<Int> = {{}}\n\
     type Query {{ q(x: [Box<Int!>] = [{copies}]): Int }}\n"
  );
  let nonzero_analysis = analyzed(&nonzero_source);
  let (nonzero_lowered, nonzero_work) = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower_counted(&nonzero_analysis)
    .expect("repeated converted non-zero padded integer default should lower");
  assert_eq!(nonzero_work.open_parses, 1, "{nonzero_work:?}");
  assert!(
    nonzero_work.number_scan_bytes < 5000,
    "expected linear non-zero digit scan, got {nonzero_work:?}"
  );
  assert_eq!(nonzero_lowered.sdl().matches("{}").count(), 64);

  let float_source = format!(
    "input Box<T = Float> {{ visible: Int  hidden: T = {zeroes}.0 }}\n\
     const C: Box<Float> = {{}}\n\
     type Query {{ q(x: [Box<Float!>] = [{copies}]): Int }}\n"
  );
  let float_analysis = analyzed(&float_source);
  let (float_lowered, float_work) = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower_counted(&float_analysis)
    .expect("repeated converted float default should lower");
  assert_eq!(float_work.open_parses, 1, "{float_work:?}");
  assert!(
    float_work.number_scan_bytes < 5000,
    "expected linear float scan, got {float_work:?}"
  );
  assert_eq!(float_lowered.sdl().matches("{}").count(), 64);

  let bytes_source = format!(
    "input Box<T = bytes> {{ visible: Int  hidden: T = [{zeroes}] }}\n\
     const C: Box<bytes> = {{}}\n\
     type Query {{ q(x: [Box<bytes!>] = [{copies}]): Int }}\n"
  );
  let bytes_analysis = analyzed(&bytes_source);
  let (bytes_lowered, bytes_work) = Lowering::new()
    .without(|m: Member<'_>| m.name() == "hidden")
    .lower_counted(&bytes_analysis)
    .expect("repeated converted byte list default should lower");
  assert_eq!(bytes_work.open_parses, 1, "{bytes_work:?}");
  assert!(
    bytes_work.number_scan_bytes < 5000,
    "expected linear byte scan, got {bytes_work:?}"
  );
  assert_eq!(bytes_lowered.sdl().matches("{}").count(), 64);

  // Negative zero preserves `-0.0` in float positions while normalizing to `0` in integer positions.
  let neg_zero_source = "\
input Box<T = f64, I = Int> { visible: Int  f: T = -0  i: I = -0 }
const C: Box<f64, Int> = {}
type Query { q(x: Box<f64!, Int!> = C): Int }
";
  let neg_zero_analysis = analyzed(neg_zero_source);
  let neg_zero_lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "f" || m.name() == "i")
    .lower(&neg_zero_analysis)
    .expect("negative zero open defaults should preserve float sign and match int zero");
  assert!(
    neg_zero_lowered.sdl().contains("= {}"),
    "{}",
    neg_zero_lowered.sdl()
  );
}

#[test]
fn generic_definition_name_is_normalized_once_across_instantiations() {
  let scalar_name = format!("S{}", "_".repeat(4096));
  let mut source = format!(
    "scalar {scalar_name}<T> @set\n\
     union Leaf<T> = T\n\
     union Pick<T> = Leaf<{scalar_name}<T>>\n"
  );
  let mut fields = String::new();
  for i in 0..64 {
    source.push_str(&format!("enum K{i} {{ A }}\n"));
    fields.push_str(&format!(" q{i}(x: Pick<K{i}>): Int"));
  }
  source.push_str(&format!("type Query {{{fields} }}\n"));
  let analysis = analyzed(&source);
  let lowered = Lowering::new()
    .lower(&analysis)
    .expect("generic set instantiations should lower");
  assert!(
    lowered.named.key_scan_bytes < 5500,
    "expected generic definition name to be scanned once, got {}",
    lowered.named.key_scan_bytes
  );
}

#[cfg(feature = "graphql")]
#[test]
fn lowered_schema_accepts_default_at_admitted_max_nesting_depth() {
  let nested = |depth: usize| -> String { format!("{}0{}", "[".repeat(depth), "]".repeat(depth)) };

  // Default max_nesting_depth (24): emitted inside `type Query { q(x: Json = ...): Int }`
  // (26 simultaneously open brackets).
  let default_source = format!(
    "scalar Json\n\
     const C: Json = {}\n\
     type Query {{ q(x: Json = C): Int }}\n",
    nested(MAX_NESTING_DEPTH)
  );
  let default_analysis = analyzed(&default_source);
  let default_lowered = Lowering::new()
    .lower(&default_analysis)
    .expect("default max_nesting_depth should lower");
  default_lowered
    .schema()
    .expect("schema() should accept lowered default at default max_nesting_depth");

  // Raised max_nesting_depth: schema() honors the depth that lowering admitted.
  let raised_depth = MAX_NESTING_DEPTH + 4;
  let raised_source = format!(
    "scalar Json\n\
     const C: Json = {}\n\
     type Query {{ q(x: Json = C): Int }}\n",
    nested(raised_depth)
  );
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("schema.graphqlx", raised_source.as_str())]);
  let parser = Syntactic::with_limits(SyntacticLimits::with_max_nesting_depth(raised_depth + 2));
  let (raised_analysis, _) = analyze_with(&parser, &root, &[], &Limits::new(), &Options::new());
  assert!(
    raised_analysis.is_ok(),
    "{:?}",
    raised_analysis.diagnostics()
  );
  let raised_lowered = Lowering::new()
    .with_max_nesting_depth(raised_depth)
    .lower(&raised_analysis)
    .expect("raised max_nesting_depth should lower");
  raised_lowered
    .schema()
    .expect("schema() should accept lowered default at raised max_nesting_depth");

  // Tightened max_nesting_depth (0): non-default list types still parse in schema().
  let list_type_analysis = analyzed("type Query { q(x: [[[[Int]]]]): Int }");
  let list_type_lowered = Lowering::new()
    .with_max_nesting_depth(0)
    .lower(&list_type_analysis)
    .expect("list type with no default should lower at max_nesting_depth 0");
  assert_eq!(list_type_lowered.max_nesting_depth, 6);
  list_type_lowered
    .schema()
    .expect("schema() should still accept lowered list types at max_nesting_depth 0");

  // A 24-deep kept constant wrapped in a union variant (`{json: ...}`) writes 25 brackets inside
  // the default itself: refused at the default ceiling (24), and accepted at 25 with 27 total open
  // brackets (`{`, `(`, `{`, plus 24 `[`) that schema() parses using the tracked depth.
  let wrapped_source = format!(
    "scalar Json\n\
     const C: Json = {}\n\
     union U = Json | Int\n\
     type Query {{ q(x: U = C): Int }}\n",
    nested(MAX_NESTING_DEPTH)
  );
  let wrapped_analysis = analyzed(&wrapped_source);
  let wrapped_err = Lowering::new()
    .lower(&wrapped_analysis)
    .expect_err("25-bracket wrapped default must be refused at default ceiling 24");
  assert_eq!(
    wrapped_err.iter().next().expect("one report").code(),
    DiagnosticKind::ResourceLimit.code()
  );
  let wrapped_lowered = Lowering::new()
    .with_max_nesting_depth(MAX_NESTING_DEPTH + 1)
    .lower(&wrapped_analysis)
    .expect("24-deep constant wrapped in input union should lower at ceiling 25");
  assert_eq!(wrapped_lowered.max_nesting_depth, MAX_NESTING_DEPTH + 3);
  wrapped_lowered
    .schema()
    .expect("schema() should accept 27-bracket wrapped constant");

  // Reusing a cached closed default in a deeper enclosing context still enforces the depth limit
  // at default ceiling 24 and tracks the deeper total when admitted at ceiling 25.
  let reused_source = format!(
    "scalar Json\n\
     const C: Json = {}\n\
     input Box<T = Json> {{ a: Json = C  b: T }}\n\
     union U = Json | Int\n\
     type Query {{ f(i: Box<Int>): Int  q(x: U = C): Int }}\n",
    nested(MAX_NESTING_DEPTH)
  );
  let reused_analysis = analyzed(&reused_source);
  let reused_err = Lowering::new()
    .lower(&reused_analysis)
    .expect_err("cached 24-deep constant wrapped in union must be refused at ceiling 24");
  assert_eq!(
    reused_err.iter().next().expect("one report").code(),
    DiagnosticKind::ResourceLimit.code()
  );
  let reused_lowered = Lowering::new()
    .with_max_nesting_depth(MAX_NESTING_DEPTH + 1)
    .lower(&reused_analysis)
    .expect("reused 24-deep constant should lower at ceiling 25");
  assert_eq!(reused_lowered.max_nesting_depth, MAX_NESTING_DEPTH + 3);
  reused_lowered
    .schema()
    .expect("schema() should accept reused cached default at deeper nesting");

  // A 0-bracket lowered schema (`scalar Only` + empty `type Query`) tracks depth 0 and parses
  // cleanly (reaching `Schema::build` rather than failing the parser with `UnsupportedInGraphql`).
  let zero_analysis = analyzed("scalar Only\ntype Query { o: Only }");
  let only_ty = field_ty_of(zero_analysis.model(), "Query", "o");
  let zero_lowered = Lowering::new()
    .without(|m: Member<'_>| m.name() == "o")
    .with_type(only_ty)
    .lower(&zero_analysis)
    .expect("zero-bracket scalar schema should lower");
  assert_eq!(zero_lowered.max_nesting_depth, 0);
  let zero_reports = zero_lowered
    .schema()
    .expect_err("GraphQL schema builder rejects empty `type Query` after parsing succeeds");
  assert_ne!(
    zero_reports.iter().next().expect("one report").code(),
    DiagnosticKind::UnsupportedInGraphql.code()
  );

  // Brackets inside strings and descriptions do not inflate the tracked depth, and the tracked
  // depth matches the exact maximum simultaneously open bracket count observed by GraphQL's lexer.
  let mixed_source = "\
\"\"\"Description with {{{[[[((( brackets\"\"\"
scalar Tag @specifiedBy(url: \"https://example.com/((((\")
input Box<T = HashMap<string, i32>> {
  \"Field with {{([ brackets\"
  m: T = map!{} @deprecated(reason: \"[[[((\")
  s: string = \"{{{[[[((((\"
}
type Query {
  q(x: Box = {}  y: [[Int]]): Int @deprecated(reason: \"(((\")
}
";
  let mixed_analysis = analyzed(mixed_source);
  let mixed_lowered = Lowering::new()
    .lower(&mixed_analysis)
    .expect("mixed schema should lower");
  let mut cur: usize = 0;
  let mut lexed_max: usize = 0;
  for item in morandi_lexer::Tokens::<morandi_lexer::graphql::syntactic::SyntacticLexer<'_>>::new(
    mixed_lowered.sdl(),
  ) {
    match item.data.expect_token("lowered SDL lexes") {
      morandi_lexer::graphql::syntactic::SyntacticToken::LBrace
      | morandi_lexer::graphql::syntactic::SyntacticToken::LBracket
      | morandi_lexer::graphql::syntactic::SyntacticToken::LParen => {
        cur += 1;
        lexed_max = lexed_max.max(cur);
      }
      morandi_lexer::graphql::syntactic::SyntacticToken::RBrace
      | morandi_lexer::graphql::syntactic::SyntacticToken::RBracket
      | morandi_lexer::graphql::syntactic::SyntacticToken::RParen => {
        cur -= 1;
      }
      _ => {}
    }
  }
  assert_eq!(cur, 0);
  assert_eq!(mixed_lowered.max_nesting_depth, lexed_max);
  mixed_lowered
    .schema()
    .expect("schema() should accept mixed schema at exact tracked depth");
}

#[test]
fn substituted_and_written_non_null_list_members_share_key_and_collide() {
  let source = "\
union A = [Int!] | String
union B<T> = T | String
type Query { q(a: A  b: B<[Int!]>): Int }
";
  let analysis = analyzed(source);
  let lowered = Lowering::new()
    .lower(&analysis)
    .expect("written and substituted non-null list unions should lower");
  let a_keys: Vec<&str> = lowered
    .named("AInput")
    .expect("AInput")
    .choices()
    .map(|choice| choice.key())
    .collect();
  let b_keys: Vec<&str> = lowered
    .named("BIntNonNullListInput")
    .expect("BIntNonNullListInput")
    .choices()
    .map(|choice| choice.key())
    .collect();
  assert_eq!(a_keys, ["intList", "string"]);
  assert_eq!(b_keys, ["intList", "string"]);

  // Two members differing only in `!` collide and are refused.
  let colliding = "\
union C<T> = [Int] | T
type Query { q(c: C<[Int!]>): Int }
";
  let colliding_analysis = analyzed(colliding);
  let reports = Lowering::new()
    .lower(&colliding_analysis)
    .expect_err("members differing only in `!` must collide");
  let report = reports.iter().next().expect("one report");
  assert_eq!(report.code(), DiagnosticKind::LoweredNameCollision.code());

  // Generic non-null argument inside a substituted member also drops `NonNull` from its field
  // key, while type names keep `NonNull`.
  let generic_non_null = "\
input Box<T> { v: T }
union D = Box<Int!> | String
union E<T> = T | String
type Query { q(d: D  e: E<Box<Int!>>): Int }
";
  let generic_analysis = analyzed(generic_non_null);
  let generic_lowered = Lowering::new()
    .lower(&generic_analysis)
    .expect("generic non-null argument union should lower");
  assert!(generic_lowered.named("BoxIntNonNull").is_some());
  let d_keys: Vec<&str> = generic_lowered
    .named("D")
    .expect("D")
    .choices()
    .map(|choice| choice.key())
    .collect();
  let e_keys: Vec<&str> = generic_lowered
    .named("EBoxIntNonNull")
    .expect("EBoxIntNonNull")
    .choices()
    .map(|choice| choice.key())
    .collect();
  assert_eq!(d_keys, ["boxInt", "string"]);
  assert_eq!(e_keys, ["boxInt", "string"]);
}

/// `Lowering::with_max_nesting_depth` counts every bracket inside a default as it is written,
/// including defaults assembled from chained constants or lowering wrappers.
#[test]
fn chained_constant_defaults_honor_max_nesting_depth() {
  let chain_source = |a_depth: usize, b_depth: usize, c_depth: usize| -> String {
    let wrap = |levels: usize, inner: &str| -> String {
      format!(
        "{}{inner}{}",
        "{ next: ".repeat(levels),
        " }".repeat(levels)
      )
    };
    let a = wrap(a_depth - 1, "{}");
    let b = wrap(b_depth, "A");
    let c = wrap(c_depth, "B");
    format!(
      "input Node {{ next: Node }}\n\
       const A: Node = {a}\n\
       const B: Node = {b}\n\
       const C: Node = {c}\n\
       type Query {{ q(x: Node = C): Int  ok: Int }}\n"
    )
  };

  // Three constants nesting each other to 25 `{` inside the written default exceed the default
  // limit (24) even though each individual constant is only 9 levels deep in source.
  let over_source = chain_source(9, 8, 8);
  let over_analysis = analyzed(&over_source);
  let over_reports = Lowering::new()
    .lower(&over_analysis)
    .expect_err("25-deep chained constant default must be refused at default ceiling 24");
  assert_eq!(over_reports.len(), 1);
  let report = over_reports.iter().next().expect("one report");
  assert_eq!(report.code(), DiagnosticKind::ResourceLimit.code());
  assert!(
    format!("{report}").contains("with_max_nesting_depth"),
    "{report}"
  );

  // One level less (24 `{` inside the written default) passes at the default limit and is read
  // cleanly by `Lowered::schema()`.
  let at_source = chain_source(8, 8, 8);
  let at_analysis = analyzed(&at_source);
  let at_lowered = Lowering::new()
    .lower(&at_analysis)
    .expect("24-deep chained constant default must pass at default ceiling 24");
  assert!(
    at_lowered.sdl().contains("q(x: Node = "),
    "{}",
    at_lowered.sdl()
  );
  #[cfg(feature = "graphql")]
  {
    assert_eq!(at_lowered.max_nesting_depth, MAX_NESTING_DEPTH + 2);
    at_lowered
      .schema()
      .expect("schema() should read 24-deep chained constant default");
  }

  // Three chained constants combining objects and lists (`6` brackets inside the default).
  let mixed_chain = "\
input Wrap { items: [Wrap] }
const A: Wrap = { items: [] }
const B: Wrap = { items: [A] }
const C: Wrap = { items: [B] }
type Query { q(x: Wrap = C): Int }
";
  let mixed_analysis = analyzed(mixed_chain);
  let mixed_err = Lowering::new()
    .with_max_nesting_depth(5)
    .lower(&mixed_analysis)
    .expect_err("6-deep mixed chained constant default must be refused at ceiling 5");
  assert_eq!(
    mixed_err.iter().next().expect("one report").code(),
    DiagnosticKind::ResourceLimit.code()
  );
  let mixed_ok = Lowering::new()
    .with_max_nesting_depth(6)
    .lower(&mixed_analysis)
    .expect("6-deep mixed chained constant default must pass at ceiling 6");
  assert!(
    mixed_ok.sdl().contains("q(x: Wrap = "),
    "{}",
    mixed_ok.sdl()
  );
  #[cfg(feature = "graphql")]
  {
    assert_eq!(mixed_ok.max_nesting_depth, 8);
    mixed_ok
      .schema()
      .expect("schema() should read 6-deep mixed chained constant default");
  }

  // Open defaults whose emitted form adds list wrappers (`[[1]]`) or lowers `map!{}` to `[]`
  // are bounded by the brackets written in the lowered default.
  let wrapped_open = analyzed("input Box<T = [[Int]]> { x: T = 1 } type Query { q(b: Box): Int }");
  let wrapped_open_err = Lowering::new()
    .with_max_nesting_depth(1)
    .lower(&wrapped_open)
    .expect_err("auto-wrapped `[[1]]` uses 2 brackets and must be refused at ceiling 1");
  assert_eq!(
    wrapped_open_err.iter().next().expect("one report").code(),
    DiagnosticKind::ResourceLimit.code()
  );
  let wrapped_open_ok = Lowering::new()
    .with_max_nesting_depth(2)
    .lower(&wrapped_open)
    .expect("auto-wrapped `[[1]]` passes at ceiling 2");
  assert!(wrapped_open_ok.sdl().contains("x: [[Int]] = [[1]]"));

  let empty_map_open =
    analyzed("input Box<T = HashMap<string, i32>> { m: T = map!{} } type Query { q(b: Box): Int }");
  let empty_map_err = Lowering::new()
    .with_max_nesting_depth(0)
    .lower(&empty_map_open)
    .expect_err("empty map written as `[]` uses 1 bracket and must be refused at ceiling 0");
  assert_eq!(
    empty_map_err.iter().next().expect("one report").code(),
    DiagnosticKind::ResourceLimit.code()
  );
  let empty_map_ok = Lowering::new()
    .with_max_nesting_depth(1)
    .lower(&empty_map_open)
    .expect("empty map written as `[]` passes at ceiling 1");
  assert!(empty_map_ok.sdl().contains("= []"));
}
