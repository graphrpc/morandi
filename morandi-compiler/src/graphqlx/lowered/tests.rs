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
  let (small_n, large_n) = (32usize, 512usize);
  let (small_sdl, small) = lowered_work(&input_object_literal_schema(small_n));
  let (large_sdl, large) = lowered_work(&input_object_literal_schema(large_n));
  assert!(small_sdl.contains("f0000: 1"));
  assert!(large_sdl.contains("f0511: 1"));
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
  let (small_n, large_n) = (32usize, 512usize);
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
    lowered.sdl = written.sdl;
    lowered.marks = written.marks;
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
  let pad = " ".repeat(16 * 1024);
  let copies: Vec<&str> = core::iter::repeat_n("SEED", 64).collect();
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
  assert_eq!(sdl.matches(expected_entry).count(), 64, "{sdl}");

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
