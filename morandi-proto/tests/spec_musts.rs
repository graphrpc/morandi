//! GraphQL September 2025 execution and coercion specification tests for `morandi-proto`.

#![cfg(any(feature = "std", feature = "alloc"))]

use std::{
  collections::BTreeMap,
  string::{String, ToString as _},
  vec::Vec,
};

use morandi_compiler::schema::{PackedType, Schema};
use morandi_parser::graphql::{
  ast::{ExecutableDocument, Selection},
  syntactic::{self, executable_document, type_system_document},
};
use morandi_proto::{
  ArgumentSource, Executor, Leaf, ResponseStream, SourceEventError, Values,
  coerce::{Build, Coerced, Input, Literal, Refusal, coerce_literal, coerce_variable_values},
  get_operation,
  json::{DEFAULT_MAX_DEPTH, Json, read as read_json, write_response_with},
};

const SDL: &str = r#"
  enum Size {
    SMALL
    LARGE
  }

  interface Node {
    id: ID!
  }

  type Item implements Node {
    id: ID!
    label: String
  }

  union Search = Item

  input Box {
    req: Int! = 7
    note: String
  }

  input Strict {
    req: Int!
  }

  input Choice @oneOf {
    a: Int
    b: String
  }

  type Query {
    ok: String
    flag(b: Boolean): Boolean
    echo(n: Int!): Int
    boxVal(b: Box!): Int
    strictVal(s: Strict!): Int
    pick(c: Choice!): String
    sized(s: Size): String
    item(id: ID!): Item
  }

  type Subscription {
    ticks: Int!
  }
"#;

fn build_schema(sdl: &str) -> Schema {
  let doc = syntactic::parse(type_system_document, sdl)
    .unwrap_or_else(|errors| panic!("SDL does not parse: {errors:?}"));
  Schema::build(&doc).unwrap_or_else(|errors| panic!("SDL does not build: {errors:?}"))
}

fn parse_exec(source: &str) -> ExecutableDocument<&str> {
  syntactic::parse(executable_document, source)
    .unwrap_or_else(|errors| panic!("query does not parse: {errors:?}\n{source}"))
}

#[derive(Clone, Debug, PartialEq)]
enum Val {
  Null,
  Int(i32),
  Float(f64),
  Str(String),
  Bool(bool),
  Enum(String),
  List(Vec<Val>),
  Obj(Vec<(String, Val)>),
  Root,
}

struct ValBuild;

impl Build for ValBuild {
  type Value = Val;

  fn null(&mut self) -> Val {
    Val::Null
  }

  fn int(&mut self, value: i32) -> Val {
    Val::Int(value)
  }

  fn float(&mut self, value: f64) -> Val {
    Val::Float(value)
  }

  fn string(&mut self, value: &str) -> Val {
    Val::Str(value.to_string())
  }

  fn boolean(&mut self, value: bool) -> Val {
    Val::Bool(value)
  }

  fn enum_value(&mut self, name: &str) -> Val {
    Val::Enum(name.to_string())
  }

  fn list(&mut self, items: Vec<Val>) -> Val {
    Val::List(items)
  }

  fn object(&mut self, fields: Vec<(&str, Val)>) -> Val {
    Val::Obj(
      fields
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect(),
    )
  }

  fn custom_scalar(&mut self, _name: &str, _input: &impl Input) -> Result<Val, Refusal> {
    Err(Refusal::new("unexpected custom scalar"))
  }

  fn custom_scalar_literal(
    &mut self,
    _name: &str,
    _literal: &impl Literal,
  ) -> Result<Val, Refusal> {
    Err(Refusal::new("unexpected custom scalar literal"))
  }
}

struct MapSpace {
  vars: BTreeMap<String, Val>,
}

impl MapSpace {
  fn new(vars: BTreeMap<String, Val>) -> Self {
    Self { vars }
  }
}

impl Values for MapSpace {
  type Value = Val;

  fn is_null(&self, value: &Val) -> bool {
    matches!(value, Val::Null)
  }

  fn as_bool(&self, value: &Val) -> Option<bool> {
    match value {
      Val::Bool(flag) => Some(*flag),
      _ => None,
    }
  }

  fn as_str<'a>(&'a self, value: &'a Val) -> Option<&'a str> {
    match value {
      Val::Str(text) => Some(text),
      _ => None,
    }
  }

  fn list_len(&self, value: &Val) -> Option<usize> {
    match value {
      Val::List(items) => Some(items.len()),
      _ => None,
    }
  }

  fn list_item(&mut self, value: &Val, index: usize) -> Val {
    match value {
      Val::List(items) => items.get(index).cloned().unwrap_or(Val::Null),
      _ => Val::Null,
    }
  }

  fn type_name<'a>(&'a self, _value: &'a Val) -> Option<&'a str> {
    None
  }

  fn coerce_leaf(&mut self, value: Val, leaf: Leaf<'_>) -> Option<Val> {
    match (leaf, &value) {
      (Leaf::Float, Val::Float(v)) if !v.is_finite() => None,
      _ => Some(value),
    }
  }

  fn variable(&mut self, name: &str) -> Option<Val> {
    self.vars.get(name).cloned()
  }
}

fn write_val<W: core::fmt::Write>(
  value: &Val,
  json: &mut Json<W>,
) -> Result<(), morandi_proto::json::Error> {
  match value {
    Val::Null => json.null(),
    Val::Int(n) => json.int_leaf(i64::from(*n)),
    Val::Float(v) => json.double(*v),
    Val::Str(text) | Val::Enum(text) => json.string(text),
    Val::Bool(flag) => json.bool(*flag),
    Val::List(_) | Val::Obj(_) | Val::Root => json.null(),
  }
}

fn first_field_arg<'a>(
  doc: &'a ExecutableDocument<&'a str>,
  arg_name: &str,
) -> &'a morandi_parser::graphql::ast::InputValue<&'a str> {
  let op = get_operation(doc, None).expect("single operation");
  let sel_set = match op {
    morandi_parser::graphql::ast::OperationDefinition::Named(named) => named.selection_set(),
    morandi_parser::graphql::ast::OperationDefinition::Shorthand(set) => set,
  };
  for selection in sel_set.selections() {
    if let Selection::Field(field) = selection
      && let Some(args) = field.arguments()
    {
      for arg in args.arguments() {
        if *arg.name().source() == arg_name {
          return arg.value();
        }
      }
    }
  }
  panic!("argument `{arg_name}` not found in first field");
}

fn field_arg_type(schema: &Schema, field_name: &str, arg_name: &str) -> PackedType {
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .expect("Query root");
  let field_sym = schema.sym(field_name.as_bytes()).expect("field symbol");
  let (_, field_def) = schema.field_row(query_id, field_sym).expect("field row");
  let arg_sym = schema.sym(arg_name.as_bytes()).expect("arg symbol");
  schema
    .input(field_def.args(), arg_sym)
    .expect("argument definition")
    .ty()
}

fn run_simple_query(schema: &Schema, source: &str, vars_json: &str) -> String {
  let doc = parse_exec(source);
  let op = get_operation(&doc, Some("Run")).expect("Run operation");
  let tape = read_json(vars_json, DEFAULT_MAX_DEPTH).expect("valid variables JSON");
  let coerced =
    coerce_variable_values(schema, op, &tape.root(), &mut ValBuild).expect("variables coerce");

  let mut vars = BTreeMap::new();
  if let Some(val) = coerced.get("n") {
    vars.insert("n".to_string(), val.clone());
  }
  let mut space = MapSpace::new(vars);
  let mut executor = Executor::new(schema, &doc);
  executor
    .start(&mut space, Some("Run"), Val::Root)
    .expect("start succeeds");

  while let Some(request) = executor.poll_resolve(&mut space) {
    let id = request.id();
    let answer = match request.name() {
      "ok" => Val::Str("yes".to_string()),
      "echo" => {
        let arg = request
          .arguments()
          .iter()
          .find(|arg| arg.name() == "n")
          .expect("argument n");
        match arg.source() {
          ArgumentSource::Variable(var) => var.value().clone(),
          ArgumentSource::Literal(lit) => {
            let ty = field_arg_type(schema, "echo", "n");
            coerce_literal(schema, ty, lit, &coerced, &mut ValBuild).expect("literal coerces")
          }
          _ => Val::Null,
        }
      }
      other => panic!("unexpected field `{other}`"),
    };
    executor.handle_resolved(&mut space, id, answer);
  }

  let response = executor.poll_response().expect("response ready");
  let mut out = String::new();
  write_response_with(&mut out, &response, source, write_val).expect("JSON writes");
  out
}

/// §2.2 & §6: descriptions on executable operations, fragments, and variables do not affect
/// variable coercion, execution, or serialized response output.
#[test]
fn descriptions_on_operations_fragments_and_variables_do_not_change_execution() {
  let schema = build_schema(SDL);
  let plain = r#"
    query Run($n: Int! = 9) {
      ...Parts
    }
    fragment Parts on Query {
      ok
      echo(n: $n)
    }
  "#;
  let described = r#"
    "Operation description"
    query Run(
      "Variable description"
      $n: Int! = 9
    ) {
      ...Parts
    }
    """Fragment description"""
    fragment Parts on Query {
      ok
      echo(n: $n)
    }
  "#;

  for vars in ["{}", r#"{"n": 42}"#] {
    let plain_out = run_simple_query(&schema, plain, vars);
    let described_out = run_simple_query(&schema, described, vars);
    assert_eq!(plain_out, described_out, "vars={vars}");
  }
  assert_eq!(
    run_simple_query(&schema, described, "{}"),
    r#"{"data":{"ok":"yes","echo":9}}"#
  );
  assert_eq!(
    run_simple_query(&schema, described, r#"{"n": 42}"#),
    r#"{"data":{"ok":"yes","echo":42}}"#
  );
}

/// §3.5.2: JSON serialization of `Float` leaves rejects non-finite values (`NaN`, `+Infinity`,
/// `-Infinity`), and `CompleteValue` turns non-finite leaf rejections into field errors.
#[test]
fn float_writer_and_leaf_coercion_reject_non_finite_values() {
  for non_finite in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
    let mut out = String::new();
    let mut json = Json::new(&mut out);
    assert!(
      json.double(non_finite).is_err(),
      "Json::double must refuse {non_finite}"
    );
  }

  let schema = build_schema("type Query { f: Float, ok: String }");
  let source = "{ f ok }";
  let doc = parse_exec(source);

  for non_finite in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
    let mut space = MapSpace::new(BTreeMap::new());
    let mut executor = Executor::new(&schema, &doc);
    executor
      .start(&mut space, None, Val::Root)
      .expect("start succeeds");
    while let Some(request) = executor.poll_resolve(&mut space) {
      let id = request.id();
      let val = match request.name() {
        "f" => Val::Float(non_finite),
        "ok" => Val::Str("yes".to_string()),
        other => panic!("unexpected field `{other}`"),
      };
      executor.handle_resolved(&mut space, id, val);
    }
    let response = executor.poll_response().expect("response ready");
    assert_eq!(
      response.errors().len(),
      1,
      "expected field error for {non_finite}"
    );
    let mut out = String::new();
    write_response_with(&mut out, &response, source, write_val).expect("JSON writes");
    assert!(
      out.ends_with(r#""data":{"f":null,"ok":"yes"}}"#),
      "expected nulled leaf with sibling intact for {non_finite}: {out}"
    );
  }
}

/// §3.5.4: Boolean input coercion accepts only booleans (and null for nullable positions) and raises
/// a request error for numbers, strings, lists, and objects.
#[test]
fn boolean_variable_input_coercion_accepts_only_booleans() {
  let schema = build_schema(SDL);
  let doc = parse_exec("query($b: Boolean) { flag(b: $b) }");
  let op = get_operation(&doc, None).expect("operation");

  for (raw, expected) in [
    (r#"{"b": true}"#, Some(Val::Bool(true))),
    (r#"{"b": false}"#, Some(Val::Bool(false))),
    (r#"{"b": null}"#, Some(Val::Null)),
    ("{}", None),
  ] {
    let tape = read_json(raw, DEFAULT_MAX_DEPTH).expect("valid JSON");
    let coerced =
      coerce_variable_values(&schema, op, &tape.root(), &mut ValBuild).expect("must accept");
    assert_eq!(coerced.get("b"), expected.as_ref(), "input={raw}");
  }

  for bad in [
    r#"{"b": 0}"#,
    r#"{"b": 1}"#,
    r#"{"b": 1.5}"#,
    r#"{"b": "true"}"#,
    r#"{"b": "false"}"#,
    r#"{"b": ""}"#,
    r#"{"b": [true]}"#,
    r#"{"b": {"v": true}}"#,
  ] {
    let tape = read_json(bad, DEFAULT_MAX_DEPTH).expect("valid JSON");
    let err = coerce_variable_values(&schema, op, &tape.root(), &mut ValBuild)
      .expect_err(&format!("Boolean coercion must refuse {bad}"));
    assert!(
      !err.is_empty(),
      "expected at least one variable error for {bad}"
    );
  }
}

/// §6.1.2: `CoerceVariableValues` requires every declared variable type to be an input type,
/// rejecting Object, Interface, Union, and wrapped output-only types.
#[test]
fn variable_declarations_refuse_output_only_types() {
  let schema = build_schema(SDL);
  let cases = [
    "query($v: Item) { ok }",
    "query($v: Item!) { ok }",
    "query($v: [Item]) { ok }",
    "query($v: [Item!]!) { ok }",
    "query($v: Node) { ok }",
    "query($v: Node!) { ok }",
    "query($v: [Node!]) { ok }",
    "query($v: Search) { ok }",
    "query($v: [Search!]!) { ok }",
  ];
  let tape = read_json("{}", DEFAULT_MAX_DEPTH).expect("valid JSON");
  for source in cases {
    let doc = parse_exec(source);
    let op = get_operation(&doc, None).expect("operation");
    let err = coerce_variable_values(&schema, op, &tape.root(), &mut ValBuild).expect_err(
      &format!("output-only variable type must be refused: {source}"),
    );
    assert!(
      err
        .errors()
        .iter()
        .any(|entry| entry.message().contains("non-input type")),
      "unexpected error for `{source}`: {err:?}"
    );
  }
}

/// §3.10: when a variable supplies an Input Object field value, runtime `null` for a non-null
/// field raises a coercion error even when defaults exist, while an absent variable takes the
/// variable default first and otherwise falls back to the input field default.
#[test]
fn input_object_literal_with_variable_handles_null_and_default_fallback() {
  let schema = build_schema(SDL);
  let box_ty = field_arg_type(&schema, "boxVal", "b");
  let strict_ty = field_arg_type(&schema, "strictVal", "s");

  // 1. Variable without default into defaulted non-null field `Box.req: Int! = 7`.
  let doc_box = parse_exec("query($v: Int) { boxVal(b: { req: $v }) }");
  let op_box = get_operation(&doc_box, None).expect("operation");
  let lit_box = first_field_arg(&doc_box, "b");

  // Runtime null -> coercion error.
  let tape_null = read_json(r#"{"v": null}"#, DEFAULT_MAX_DEPTH).expect("valid JSON");
  let vars_null =
    coerce_variable_values(&schema, op_box, &tape_null.root(), &mut ValBuild).expect("coerced");
  assert!(
    coerce_literal(&schema, box_ty, lit_box, &vars_null, &mut ValBuild).is_err(),
    "runtime null variable into non-null Input Object field must fail"
  );

  // Absent variable -> falls back to Input Object field default `7`.
  let tape_empty = read_json("{}", DEFAULT_MAX_DEPTH).expect("valid JSON");
  let vars_empty =
    coerce_variable_values(&schema, op_box, &tape_empty.root(), &mut ValBuild).expect("coerced");
  assert_eq!(
    coerce_literal(&schema, box_ty, lit_box, &vars_empty, &mut ValBuild).expect("fallback"),
    Val::Obj(vec![("req".to_string(), Val::Int(7))])
  );

  // 2. Variable WITH default `$v: Int = 5` into `Box.req: Int! = 7`.
  let doc_var_def = parse_exec("query($v: Int = 5) { boxVal(b: { req: $v }) }");
  let op_var_def = get_operation(&doc_var_def, None).expect("operation");
  let lit_var_def = first_field_arg(&doc_var_def, "b");

  // Absent variable -> variable default `5` wins over field default `7`.
  let vars_from_def =
    coerce_variable_values(&schema, op_var_def, &tape_empty.root(), &mut ValBuild)
      .expect("coerced");
  assert_eq!(
    coerce_literal(&schema, box_ty, lit_var_def, &vars_from_def, &mut ValBuild).expect("var def"),
    Val::Obj(vec![("req".to_string(), Val::Int(5))])
  );

  // Runtime explicit null overrides variable default -> coercion error on `Strict.req: Int!`.
  let doc_strict = parse_exec("query($v: Int = 5) { strictVal(s: { req: $v }) }");
  let op_strict = get_operation(&doc_strict, None).expect("operation");
  let lit_strict = first_field_arg(&doc_strict, "s");
  let vars_strict_null =
    coerce_variable_values(&schema, op_strict, &tape_null.root(), &mut ValBuild).expect("coerced");
  assert!(
    coerce_literal(
      &schema,
      strict_ty,
      lit_strict,
      &vars_strict_null,
      &mut ValBuild
    )
    .is_err(),
    "explicit null variable overriding variable default must fail for Strict.req"
  );
}

/// §3.10.1: after variable substitution, a `@oneOf` Input Object literal must contain exactly one
/// non-null entry or raise a coercion error.
#[test]
fn one_of_input_object_literal_requires_one_non_null_entry_after_variable_substitution() {
  let schema = build_schema(SDL);
  let choice_ty = field_arg_type(&schema, "pick", "c");
  let doc = parse_exec("query($v: Int) { pick(c: { a: $v }) }");
  let op = get_operation(&doc, None).expect("operation");
  let lit = first_field_arg(&doc, "c");

  // Non-null value -> accepted.
  let tape_ok = read_json(r#"{"v": 42}"#, DEFAULT_MAX_DEPTH).expect("valid JSON");
  let vars_ok =
    coerce_variable_values(&schema, op, &tape_ok.root(), &mut ValBuild).expect("coerced");
  assert_eq!(
    coerce_literal(&schema, choice_ty, lit, &vars_ok, &mut ValBuild).expect("valid oneOf"),
    Val::Obj(vec![("a".to_string(), Val::Int(42))])
  );

  // Runtime null -> rejected.
  let tape_null = read_json(r#"{"v": null}"#, DEFAULT_MAX_DEPTH).expect("valid JSON");
  let vars_null =
    coerce_variable_values(&schema, op, &tape_null.root(), &mut ValBuild).expect("coerced");
  assert!(
    coerce_literal(&schema, choice_ty, lit, &vars_null, &mut ValBuild).is_err(),
    "@oneOf literal with null variable must fail"
  );

  // Absent variable -> zero effective entries -> rejected.
  let tape_empty = read_json("{}", DEFAULT_MAX_DEPTH).expect("valid JSON");
  let vars_empty =
    coerce_variable_values(&schema, op, &tape_empty.root(), &mut ValBuild).expect("coerced");
  assert!(
    coerce_literal(&schema, choice_ty, lit, &vars_empty, &mut ValBuild).is_err(),
    "@oneOf literal with absent variable must fail"
  );
}

/// §6.4.1: `CoerceArgumentValues` refuses uncoercible literal arguments on regular user fields and
/// passes already-coerced variable values through without re-coercion.
#[test]
fn coerce_argument_values_refuses_uncoercible_literals_and_passes_coerced_variables() {
  let schema = build_schema(SDL);
  let empty_vars: Coerced<Val> = Coerced::new();

  // Uncoercible literal arguments on regular fields fail literal coercion.
  let bad_literals = [
    ("echo", "n", r#"{ echo(n: "not_an_int") }"#),
    ("echo", "n", "{ echo(n: 99999999999999) }"),
    ("flag", "b", "{ flag(b: 1) }"),
    ("sized", "s", "{ sized(s: UNKNOWN) }"),
    ("boxVal", "b", "{ boxVal(b: { unknown: 1 }) }"),
  ];
  for (field, arg, source) in bad_literals {
    let doc = parse_exec(source);
    let ty = field_arg_type(&schema, field, arg);
    let lit = first_field_arg(&doc, arg);
    assert!(
      coerce_literal(&schema, ty, lit, &empty_vars, &mut ValBuild).is_err(),
      "expected literal coercion error for `{source}`"
    );
  }

  // Executor raises a field error (not a request error) when a required user-field argument is
  // missing or null, while sibling fields still resolve.
  let doc_missing = parse_exec("{ echo(n: null) ok }");
  let mut space = MapSpace::new(BTreeMap::new());
  let mut executor = Executor::new(&schema, &doc_missing);
  executor
    .start(&mut space, None, Val::Root)
    .expect("start succeeds");
  let mut seen = Vec::new();
  while let Some(request) = executor.poll_resolve(&mut space) {
    seen.push(request.name().to_string());
    let id = request.id();
    executor.handle_resolved(&mut space, id, Val::Str("yes".to_string()));
  }
  assert_eq!(seen, ["ok"], "failed argument must not dispatch `echo`");
  let response = executor.poll_response().expect("response ready");
  assert_eq!(response.errors().len(), 1);
  let mut out = String::new();
  write_response_with(&mut out, &response, "{ echo(n: null) ok }", write_val).expect("JSON writes");
  assert!(
    out.ends_with(r#""data":{"echo":null,"ok":"yes"}}"#),
    "unexpected response: {out}"
  );

  // Already-coerced variable value passes straight through `ArgumentSource::Variable` unchanged.
  let doc_var = parse_exec("query($x: Int!) { echo(n: $x) }");
  let sentinel = Val::Str("already-coerced-sentinel".to_string());
  let mut var_map = BTreeMap::new();
  var_map.insert("x".to_string(), sentinel.clone());
  let mut space = MapSpace::new(var_map);
  let mut executor = Executor::new(&schema, &doc_var);
  executor
    .start(&mut space, None, Val::Root)
    .expect("start succeeds");
  let request = executor.poll_resolve(&mut space).expect("echo offered");
  let arg = request
    .arguments()
    .iter()
    .find(|a| a.name() == "n")
    .expect("n argument");
  match arg.source() {
    ArgumentSource::Variable(var) => {
      assert_eq!(var.name(), "x");
      assert_eq!(var.value(), &sentinel);
    }
    other => panic!("expected ArgumentSource::Variable, got {other:?}"),
  }
}

/// §6.2.3.2: cancelling via `unsubscribe` during an in-flight subscription event transitions the
/// response stream to `Cancelled`, discards the incomplete event, and rejects further source events.
#[test]
fn subscription_unsubscribe_mid_event_cancels_stream_and_refuses_further_events() {
  let schema = build_schema(SDL);
  let source = "subscription { ticks }";
  let doc = parse_exec(source);
  let mut space = MapSpace::new(BTreeMap::new());
  let mut executor = Executor::new(&schema, &doc);

  executor
    .start(&mut space, None, Val::Root)
    .expect("subscription starts");
  assert!(executor.source_field().is_some());
  assert!(executor.handle_source_stream());
  assert_eq!(executor.response_stream(), Some(ResponseStream::Streaming));

  // Event 1 completes normally.
  executor
    .handle_source_event(&mut space, Val::Root)
    .expect("event 1 accepted");
  let req1 = executor.poll_resolve(&mut space).expect("ticks offered");
  let id1 = req1.id();
  executor.handle_resolved(&mut space, id1, Val::Int(1));
  let resp1 = executor.poll_response().expect("event 1 response");
  let mut out1 = String::new();
  write_response_with(&mut out1, &resp1, source, write_val).expect("JSON writes");
  assert_eq!(out1, r#"{"data":{"ticks":1}}"#);

  // Event 2 begins, then the driver cancels mid-event.
  executor
    .handle_source_event(&mut space, Val::Root)
    .expect("event 2 accepted");
  let _req2 = executor
    .poll_resolve(&mut space)
    .expect("ticks offered for event 2");
  assert!(executor.unsubscribe());
  assert_eq!(executor.response_stream(), Some(ResponseStream::Cancelled));
  assert!(executor.poll_response().is_none());

  // Further source events after cancellation are refused.
  let err = executor
    .handle_source_event(&mut space, Val::Root)
    .expect_err("cancelled subscription must refuse events");
  assert!(matches!(err, SourceEventError::NotStreaming(_)));
}
