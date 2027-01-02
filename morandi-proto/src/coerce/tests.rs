use std::{
  string::{String, ToString as _},
  sync::OnceLock,
  vec,
  vec::Vec,
};

use morandi_compiler::schema::Schema;
use morandi_parser::{
  graphql::{
    ast::{ExecutableDefinition, ExecutableDocument, Selection},
    syntactic::{self, executable_document, type_system_document},
  },
  lexer::limits::SyntacticLimits,
};

use super::{
  Build, Coerced, CoercionBudget, Input, InputKind, Literal, LiteralKind, MAX_COERCION_BYTES,
  MAX_COERCION_DEPTH, MAX_COERCION_WORK, Refusal, VariableErrors, coerce_literal,
  coerce_literal_with_budget, coerce_variable_values, coerce_variable_values_with_budget,
};
use crate::{
  Limits, RequestErrorResult,
  json::{DEFAULT_MAX_DEPTH, read as read_json},
  operation::get_operation,
};

const BASE_SDL: &str = r#"
  scalar Upload
  scalar Other
  scalar JSON

  enum Color {
    RED
    GREEN
    BLUE
  }

  input In {
    a: Int = 3
  }

  input NestedIn {
    inner: In = {}
    req: Int!
  }

  input Choice @oneOf {
    x: Int
    y: String
  }

  type Query {
    a: String
    f(
      v: In
      nums: [Int] = [1, 2]
      text: String = "hello\nworld"
      color: Color = RED
      other: Other = "hi"
    ): String
  }
"#;

fn build_schema(sdl: &str) -> Schema {
  let doc = syntactic::parse(type_system_document, sdl)
    .unwrap_or_else(|errors| panic!("fixture SDL does not parse: {errors:?}\n---\n{sdl}"));
  Schema::build(&doc).unwrap_or_else(|errors| panic!("fixture SDL does not build: {errors:?}"))
}

fn parse_doc(source: &str) -> ExecutableDocument<&str> {
  syntactic::parse(executable_document, source)
    .unwrap_or_else(|errors| panic!("fixture query does not parse: {errors:?}\n---\n{source}"))
}

fn parse_doc_with_depth(source: &str, max_depth: usize) -> ExecutableDocument<&str> {
  syntactic::parse_with(
    executable_document,
    source,
    SyntacticLimits::with_max_nesting_depth(max_depth),
  )
  .unwrap_or_else(|errors| panic!("fixture query does not parse: {errors:?}\n---\n{source}"))
}

/// Zero-allocation builder for high-work coercion budget tests.
struct UnitBuild;

impl Build for UnitBuild {
  type Value = ();
  fn null(&mut self) {}
  fn int(&mut self, _: i32) {}
  fn float(&mut self, _: f64) {}
  fn string(&mut self, _: &str) {}
  fn boolean(&mut self, _: bool) {}
  fn enum_value(&mut self, _: &str) {}
  fn list(&mut self, _: Vec<()>) {}
  fn object(&mut self, _: Vec<(&str, ())>) {}
  fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<(), Refusal> {
    Ok(())
  }
  fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<(), Refusal> {
    Ok(())
  }
}

#[derive(Debug, Clone, PartialEq)]
enum TestVal {
  Null,
  Int(i32),
  Float(f64),
  Str(String),
  Bool(bool),
  Enum(String),
  List(Vec<TestVal>),
  Obj(Vec<(String, TestVal)>),
  Upload(u32),
  Custom(String),
}

struct TestBuild {
  custom_calls: Vec<(String, InputKind)>,
  custom_literal_calls: Vec<(String, LiteralKind)>,
}

impl TestBuild {
  fn new() -> Self {
    Self {
      custom_calls: Vec::new(),
      custom_literal_calls: Vec::new(),
    }
  }
}

impl Build for TestBuild {
  type Value = TestVal;

  fn null(&mut self) -> Self::Value {
    TestVal::Null
  }

  fn int(&mut self, v: i32) -> Self::Value {
    TestVal::Int(v)
  }

  fn float(&mut self, v: f64) -> Self::Value {
    TestVal::Float(v)
  }

  fn string(&mut self, v: &str) -> Self::Value {
    TestVal::Str(v.to_string())
  }

  fn boolean(&mut self, v: bool) -> Self::Value {
    TestVal::Bool(v)
  }

  fn enum_value(&mut self, name: &str) -> Self::Value {
    TestVal::Enum(name.to_string())
  }

  fn list(&mut self, items: Vec<Self::Value>) -> Self::Value {
    TestVal::List(items)
  }

  fn object(&mut self, fields: Vec<(&str, Self::Value)>) -> Self::Value {
    TestVal::Obj(
      fields
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect(),
    )
  }

  fn custom_scalar(&mut self, name: &str, input: &impl Input) -> Result<Self::Value, Refusal> {
    let kind = input.kind();
    self.custom_calls.push((name.to_string(), kind));
    match (name, kind) {
      ("Upload", InputKind::Opaque(id)) => Ok(TestVal::Upload(id)),
      ("Upload", _) => Err(Refusal::new("expected an Upload")),
      (_, InputKind::Opaque(_)) => Err(Refusal::new("opaque value is not accepted by this scalar")),
      ("JSON", _) => Ok(TestVal::Custom(std::format!("json:{kind:?}"))),
      ("Other", InputKind::String) => Ok(TestVal::Custom(
        input.as_str().unwrap_or_default().to_string(),
      )),
      (s, _) if s.starts_with('S') => Ok(TestVal::Custom("big".into())),
      _ => Err(Refusal::new("unsupported custom scalar input")),
    }
  }

  fn custom_scalar_literal(
    &mut self,
    name: &str,
    literal: &impl Literal,
  ) -> Result<Self::Value, Refusal> {
    let kind = literal.kind();
    self.custom_literal_calls.push((name.to_string(), kind));
    match name {
      "JSON" | "Other" => Ok(TestVal::Custom(std::format!("lit:{kind:?}"))),
      s if s.starts_with('S') => Ok(TestVal::Custom("big".into())),
      _ => Err(Refusal::new("unsupported custom scalar literal")),
    }
  }
}

/// Owned synthetic `Input` for testing `Opaque` values at any nesting depth.
#[derive(Clone)]
enum SynInput {
  List(Vec<SynInput>),
  Obj(Vec<(String, SynInput)>),
  Opaque(u32),
}

impl Input for SynInput {
  fn kind(&self) -> InputKind {
    match self {
      Self::List(_) => InputKind::List,
      Self::Obj(_) => InputKind::Object,
      Self::Opaque(id) => InputKind::Opaque(*id),
    }
  }

  fn as_bool(&self) -> Option<bool> {
    None
  }

  fn as_number(&self) -> Option<&str> {
    None
  }

  fn as_str(&self) -> Option<&str> {
    None
  }

  fn elements(&self) -> Option<impl Iterator<Item = Self> + '_> {
    match self {
      Self::List(items) => Some(items.iter().cloned()),
      _ => None,
    }
  }

  fn members(&self) -> Option<impl Iterator<Item = (&str, Self)> + '_> {
    match self {
      Self::Obj(entries) => Some(entries.iter().map(|(k, v)| (k.as_str(), v.clone()))),
      _ => None,
    }
  }
}

const TEST_BYTE_BUDGET: usize = if cfg!(miri) {
  4_096
} else {
  MAX_COERCION_BYTES
};

const TEST_WORK_BUDGET: usize = if cfg!(miri) { 2_048 } else { MAX_COERCION_WORK };

const TEST_DEPTH_LIMIT: usize = if cfg!(miri) { 8 } else { MAX_COERCION_DEPTH };

const fn byte_budget() -> CoercionBudget {
  CoercionBudget::with_byte_limit(TEST_BYTE_BUDGET)
}

const fn work_budget() -> CoercionBudget {
  CoercionBudget::with_work_limit(TEST_WORK_BUDGET)
}

const fn depth_budget() -> CoercionBudget {
  CoercionBudget::with_depth_limit(TEST_DEPTH_LIMIT)
}

fn base_schema() -> &'static Schema {
  static SCHEMA: OnceLock<Schema> = OnceLock::new();
  SCHEMA.get_or_init(|| build_schema(BASE_SDL))
}

fn coerce_json(query: &str, vars_json: &str) -> Result<Coerced<TestVal>, VariableErrors> {
  let schema = base_schema();
  let doc = parse_doc(query);
  let op = get_operation(&doc, None).expect("fixture has one operation");
  let tape = read_json(vars_json, DEFAULT_MAX_DEPTH).expect("fixture JSON parses");
  let mut build = TestBuild::new();
  coerce_variable_values(schema, op, &tape.root(), &mut build)
}

fn int_of(vars_json: &str) -> Result<i32, VariableErrors> {
  static DOC: OnceLock<ExecutableDocument<&'static str>> = OnceLock::new();
  let doc = DOC.get_or_init(|| parse_doc("query ($n: Int) { a }"));
  let op = get_operation(doc, None).expect("fixture has one operation");
  let tape = read_json(vars_json, DEFAULT_MAX_DEPTH).expect("fixture JSON parses");
  let mut build = TestBuild::new();
  let coerced = coerce_variable_values(base_schema(), op, &tape.root(), &mut build)?;
  let Some(TestVal::Int(v)) = coerced.get("n") else {
    panic!("expected coerced Int value, got {:?}", coerced.get("n"));
  };
  assert_eq!(coerced.int("n"), Some(*v));
  Ok(*v)
}

fn float_of(vars_json: &str) -> Result<f64, VariableErrors> {
  static DOC: OnceLock<ExecutableDocument<&'static str>> = OnceLock::new();
  let doc = DOC.get_or_init(|| parse_doc("query ($f: Float) { a }"));
  let op = get_operation(doc, None).expect("fixture has one operation");
  let tape = read_json(vars_json, DEFAULT_MAX_DEPTH).expect("fixture JSON parses");
  let mut build = TestBuild::new();
  let coerced = coerce_variable_values(base_schema(), op, &tape.root(), &mut build)?;
  let Some(TestVal::Float(v)) = coerced.get("f") else {
    panic!("expected coerced Float value, got {:?}", coerced.get("f"));
  };
  Ok(*v)
}

fn coerced(query: &str, vars_json: &str) -> Coerced<TestVal> {
  coerce_json(query, vars_json).expect("variables should coerce")
}

fn coerced_object(query: &str, vars_json: &str) -> Vec<(String, i32)> {
  let vars = coerced(query, vars_json);
  let Some(TestVal::Obj(fields)) = vars.get("v") else {
    panic!("expected coerced object, got {:?}", vars.get("v"));
  };
  fields
    .iter()
    .map(|(k, v)| match v {
      TestVal::Int(n) => (k.clone(), *n),
      other => panic!("expected Int field {k}, got {other:?}"),
    })
    .collect()
}

#[test]
fn an_int_takes_any_integer_valued_number_in_range() {
  assert_eq!(int_of(r#"{"n":1.0}"#), Ok(1));
  assert_eq!(int_of(r#"{"n":1e2}"#), Ok(100));
  assert_eq!(int_of(r#"{"n":-0}"#), Ok(0));
  assert_eq!(int_of(r#"{"n":-0.0}"#), Ok(0));
  assert_eq!(int_of(r#"{"n":0e100}"#), Ok(0));
  assert_eq!(int_of(r#"{"n":1.5e1}"#), Ok(15));
  assert_eq!(int_of(r#"{"n":100e-2}"#), Ok(1));
  assert_eq!(int_of(r#"{"n":2147483647}"#), Ok(2_147_483_647));
  assert_eq!(int_of(r#"{"n":-2147483648}"#), Ok(-2_147_483_648));
  assert!(int_of(r#"{"n":2147483648}"#).is_err());
  assert!(int_of(r#"{"n":-2147483649}"#).is_err());
  assert!(int_of(r#"{"n":1.5}"#).is_err());
  assert!(int_of(r#"{"n":1e-400}"#).is_err());
  assert!(int_of(r#"{"n":2147483647.0000000000000001}"#).is_err());
  assert!(int_of(r#"{"n":"1"}"#).is_err());
  assert!(int_of(r#"{"n":true}"#).is_err());
}

#[test]
fn a_float_is_finite() {
  assert!(float_of(r#"{"f":1e400}"#).is_err());
  assert!(float_of(r#"{"f":-1e400}"#).is_err());
  assert_eq!(float_of(r#"{"f":1}"#), Ok(1.0));
  assert_eq!(float_of(r#"{"f":1.5}"#), Ok(1.5));
  assert!(float_of(r#"{"f":"1.5"}"#).is_err());
  assert!(float_of(r#"{"f":false}"#).is_err());
}

#[test]
fn an_absent_variable_takes_its_default() {
  assert_eq!(coerced("query ($n: Int = 7) { a }", "{}").int("n"), Some(7));
}

#[test]
fn null_for_a_non_null_variable_is_a_request_error() {
  let schema = base_schema();
  let doc = parse_doc("query ($n: Int!) { a }");
  let op = get_operation(&doc, None).expect("one operation");
  let var_span = *op
    .unwrap_named_ref()
    .variable_definitions()
    .expect("has variable definitions")
    .variable_definitions()[0]
    .node()
    .span();
  let tape = read_json(r#"{"n":null}"#, DEFAULT_MAX_DEPTH).expect("valid JSON");
  let mut build = TestBuild::new();
  let errs = coerce_variable_values(schema, op, &tape.root(), &mut build)
    .expect_err("null for non-null variable must fail");
  assert_eq!(errs.len(), 1);
  assert_eq!(errs.errors()[0].span(), var_span);

  let result: RequestErrorResult<()> = errs.to_request_error_result(&Limits::default());
  let mut entries = result.errors();
  assert_eq!(entries.len(), 1);
  let entry = entries.next().expect("one entry");
  assert_eq!(entry.locations(), &[var_span][..]);
}

#[test]
fn an_unknown_input_field_is_refused() {
  let errs = coerce_json("query ($v: In) { f(v: $v) }", r#"{"v":{"b":1}}"#)
    .expect_err("unknown field must fail");
  assert_eq!(errs.len(), 1);
}

#[test]
fn an_omitted_input_field_takes_its_default_value() {
  assert_eq!(
    coerced_object("query ($v: In) { f(v: $v) }", r#"{"v":{}}"#),
    vec![("a".to_string(), 3)]
  );
}

#[test]
fn opaque_is_refused_by_every_builtin_scalar() {
  let schema = base_schema();
  for scalar in ["Int", "Float", "String", "Boolean", "ID"] {
    let query = std::format!("query ($v: {scalar}) {{ a }}");
    let doc = parse_doc(&query);
    let op = get_operation(&doc, None).expect("one op");
    let input = SynInput::Obj(vec![("v".to_string(), SynInput::Opaque(0))]);
    let mut build = TestBuild::new();
    let res = coerce_variable_values(schema, op, &input, &mut build);
    assert!(res.is_err(), "built-in scalar {scalar} must refuse Opaque");
    assert!(build.custom_calls.is_empty());
  }
}

#[test]
fn opaque_is_refused_inside_another_custom_scalar() {
  let schema = base_schema();
  let doc = parse_doc("query ($j: JSON) { a }");
  let op = get_operation(&doc, None).expect("one op");

  // Opaque(0) two levels deep inside an object + list handed to `scalar JSON`.
  let deep = SynInput::Obj(vec![(
    "j".to_string(),
    SynInput::Obj(vec![(
      "nested".to_string(),
      SynInput::List(vec![SynInput::Opaque(0)]),
    )]),
  )]);
  let mut build = TestBuild::new();
  let errs = coerce_variable_values(schema, op, &deep, &mut build)
    .expect_err("nested Opaque inside custom scalar must fail");
  assert_eq!(errs.len(), 1);
  assert!(
    build.custom_calls.is_empty(),
    "builder must not be called when Opaque appears inside a custom scalar value"
  );

  // Also test Opaque inside a list directly handed to a custom scalar.
  let direct_list = SynInput::Obj(vec![(
    "j".to_string(),
    SynInput::List(vec![SynInput::Opaque(0)]),
  )]);
  let mut build2 = TestBuild::new();
  let errs2 = coerce_variable_values(schema, op, &direct_list, &mut build2)
    .expect_err("list holding Opaque handed to custom scalar must fail");
  assert_eq!(errs2.len(), 1);
  assert!(build2.custom_calls.is_empty());
}

#[test]
fn an_opaque_whole_value_reaches_custom_scalar_by_name() {
  let schema = base_schema();

  // `($f: Upload)` with `{"f": Opaque(0)}`: custom_scalar("Upload", Opaque(0)) is called once and succeeds.
  let doc_upload = parse_doc("query ($f: Upload) { a }");
  let op_upload = get_operation(&doc_upload, None).expect("one op");
  let input_upload = SynInput::Obj(vec![("f".to_string(), SynInput::Opaque(0))]);
  let mut build = TestBuild::new();
  let vars = coerce_variable_values(schema, op_upload, &input_upload, &mut build)
    .expect("Upload scalar accepts Opaque whole value");
  assert_eq!(
    build.custom_calls,
    vec![("Upload".to_string(), InputKind::Opaque(0))]
  );
  assert_eq!(vars.get("f"), Some(&TestVal::Upload(0)));

  // `($o: Other)` with `{"o": Opaque(0)}`: custom_scalar("Other", Opaque(0)) is called once and refuses.
  let doc_other = parse_doc("query ($o: Other) { a }");
  let op_other = get_operation(&doc_other, None).expect("one op");
  let var_span = *op_other
    .unwrap_named_ref()
    .variable_definitions()
    .expect("var defs")
    .variable_definitions()[0]
    .node()
    .span();
  let input_other = SynInput::Obj(vec![("o".to_string(), SynInput::Opaque(0))]);
  let mut build2 = TestBuild::new();
  let errs = coerce_variable_values(schema, op_other, &input_other, &mut build2)
    .expect_err("Other scalar refuses Opaque");
  assert_eq!(
    build2.custom_calls,
    vec![("Other".to_string(), InputKind::Opaque(0))]
  );
  assert_eq!(errs.len(), 1);
  assert_eq!(errs.errors()[0].span(), var_span);
}

#[test]
fn one_literal_reader_serves_ast_and_defaults() {
  let schema = base_schema();
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .expect("Query");
  let f_def = schema
    .field(query_id, schema.sym(b"f").expect("f"))
    .expect("Query.f");
  let args = schema.inputs(f_def.args());
  let nums_idx = args
    .iter()
    .position(|arg| schema.name(arg.name()) == "nums")
    .expect("nums arg");
  let nums_ty = args[nums_idx].ty();
  let nums_default = schema
    .input_default(f_def.args(), nums_idx)
    .expect("nums has default [1, 2]");

  let doc = parse_doc(r#"{ f(nums: [1, 2], text: "hello\nworld", color: RED, other: "hi") }"#);
  let ExecutableDefinition::Operation(op) = doc.definitions()[0].node() else {
    unreachable!();
  };
  let Selection::Field(field) = &op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let ast_args = field.arguments().expect("field arguments").arguments();
  let ast_nums = ast_args[0].value();

  let empty = Coerced::<TestVal>::new();
  let mut b1 = TestBuild::new();
  let from_ast =
    coerce_literal(schema, nums_ty, ast_nums, &empty, &mut b1).expect("AST [1, 2] coerces");
  let mut b2 = TestBuild::new();
  let from_default = coerce_literal(schema, nums_ty, &nums_default.root(), &empty, &mut b2)
    .expect("default [1, 2] coerces");
  assert_eq!(from_ast, from_default);
  assert_eq!(
    from_ast,
    TestVal::List(vec![TestVal::Int(1), TestVal::Int(2)])
  );

  // Also check cooked string and enum defaults against AST literals.
  let text_idx = args
    .iter()
    .position(|arg| schema.name(arg.name()) == "text")
    .expect("text arg");
  let text_default = schema
    .input_default(f_def.args(), text_idx)
    .expect("text default");
  let ast_text = ast_args[1].value();
  assert_eq!(
    coerce_literal(schema, args[text_idx].ty(), ast_text, &empty, &mut b1).unwrap(),
    coerce_literal(
      schema,
      args[text_idx].ty(),
      &text_default.root(),
      &empty,
      &mut b2
    )
    .unwrap()
  );
  assert_eq!(
    coerce_literal(schema, args[text_idx].ty(), ast_text, &empty, &mut b1).unwrap(),
    TestVal::Str("hello\nworld".to_string())
  );

  let color_idx = args
    .iter()
    .position(|arg| schema.name(arg.name()) == "color")
    .expect("color arg");
  let color_default = schema
    .input_default(f_def.args(), color_idx)
    .expect("color default");
  let ast_color = ast_args[2].value();
  assert_eq!(
    coerce_literal(schema, args[color_idx].ty(), ast_color, &empty, &mut b1).unwrap(),
    coerce_literal(
      schema,
      args[color_idx].ty(),
      &color_default.root(),
      &empty,
      &mut b2
    )
    .unwrap()
  );

  // Custom scalar literal goes through `custom_scalar_literal` identically for AST and default.
  let other_idx = args
    .iter()
    .position(|arg| schema.name(arg.name()) == "other")
    .expect("other arg");
  let other_default = schema
    .input_default(f_def.args(), other_idx)
    .expect("other default");
  let ast_other = ast_args[3].value();
  assert_eq!(
    coerce_literal(schema, args[other_idx].ty(), ast_other, &empty, &mut b1).unwrap(),
    coerce_literal(
      schema,
      args[other_idx].ty(),
      &other_default.root(),
      &empty,
      &mut b2
    )
    .unwrap()
  );
  assert_eq!(
    b1.custom_literal_calls,
    vec![("Other".to_string(), LiteralKind::String)]
  );
  assert_eq!(
    b2.custom_literal_calls,
    vec![("Other".to_string(), LiteralKind::String)]
  );
}

#[test]
fn the_json_view_maps_kinds() {
  let cases = [
    ("null", InputKind::Null),
    ("true", InputKind::Bool),
    ("1", InputKind::Number),
    (r#""s""#, InputKind::String),
    ("[]", InputKind::List),
    ("{}", InputKind::Object),
  ];
  for (text, expected) in cases {
    let tape = read_json(text, DEFAULT_MAX_DEPTH).expect("valid JSON");
    let view = tape.root();
    assert_eq!(view.kind(), expected, "kind mismatch for {text}");
  }

  let tape = read_json(r#"{"a": [true, 42, "hi"]}"#, DEFAULT_MAX_DEPTH).unwrap();
  let root = tape.root();
  let mut members = root.members().expect("object members");
  let (key, val) = members.next().expect("member a");
  assert_eq!(key, "a");
  assert!(members.next().is_none());
  let mut elems = val.elements().expect("array elements");
  assert_eq!(elems.next().unwrap().as_bool(), Some(true));
  assert_eq!(elems.next().unwrap().as_number(), Some("42"));
  assert_eq!(elems.next().unwrap().as_str(), Some("hi"));
  assert!(elems.next().is_none());
}

#[test]
fn one_of_input_object_rules() {
  assert!(coerce_json("query ($c: Choice) { a }", r#"{"c":{"x":1}}"#).is_ok());
  assert!(coerce_json("query ($c: Choice) { a }", r#"{"c":{}}"#).is_err());
  assert!(coerce_json("query ($c: Choice) { a }", r#"{"c":{"x":1,"y":"s"}}"#).is_err());
  assert!(coerce_json("query ($c: Choice) { a }", r#"{"c":{"x":null}}"#).is_err());
}

#[test]
fn single_value_to_list_and_enum_and_id_coercion() {
  // Single value coerces to a single-element list (and nested lists).
  let v = coerced("query ($xs: [[Int]]) { a }", r#"{"xs": 5}"#);
  assert_eq!(
    v.get("xs"),
    Some(&TestVal::List(vec![TestVal::List(vec![TestVal::Int(5)])]))
  );
  assert_eq!(v.int("xs"), None);

  // Enum accepts valid string in JSON, rejects unknown or non-string.
  let e = coerced("query ($c: Color) { a }", r#"{"c":"GREEN"}"#);
  assert_eq!(e.get("c"), Some(&TestVal::Enum("GREEN".to_string())));
  assert!(coerce_json("query ($c: Color) { a }", r#"{"c":"PURPLE"}"#).is_err());
  assert!(coerce_json("query ($c: Color) { a }", r#"{"c":1}"#).is_err());

  // ID accepts string or integer, rejects float or bool.
  let id_s = coerced("query ($id: ID) { a }", r#"{"id":"abc"}"#);
  assert_eq!(id_s.get("id"), Some(&TestVal::Str("abc".to_string())));
  let id_n = coerced("query ($id: ID) { a }", r#"{"id":42}"#);
  assert_eq!(id_n.get("id"), Some(&TestVal::Str("42".to_string())));
  assert!(coerce_json("query ($id: ID) { a }", r#"{"id":1.5}"#).is_err());
  assert!(coerce_json("query ($id: ID) { a }", r#"{"id":true}"#).is_err());

  // Absent variable without default is not in Coerced; explicit null is in Coerced.
  let absent = coerced("query ($n: Int) { a }", "{}");
  assert_eq!(absent.get("n"), None);
  assert_eq!(absent.int("n"), None);

  let explicit_null = coerced("query ($n: Int) { a }", r#"{"n":null}"#);
  assert_eq!(explicit_null.get("n"), Some(&TestVal::Null));
  assert_eq!(explicit_null.int("n"), None);

  // Nested input object default applies inner field defaults too.
  let nested = coerced("query ($n: NestedIn) { a }", r#"{"n":{"req":9}}"#);
  assert_eq!(
    nested.get("n"),
    Some(&TestVal::Obj(vec![
      (
        "inner".to_string(),
        TestVal::Obj(vec![("a".to_string(), TestVal::Int(3))])
      ),
      ("req".to_string(), TestVal::Int(9)),
    ]))
  );
}

#[test]
fn literal_variable_resolution_and_absent_field_default() {
  let schema = base_schema();
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .expect("Query");
  let f_def = schema
    .field(query_id, schema.sym(b"f").expect("f"))
    .expect("Query.f");
  let v_arg = schema
    .input(f_def.args(), schema.sym(b"v").expect("v"))
    .expect("v");

  // `{ a: $x }` where `$x` is absent takes `In.a`'s schema default (3).
  let doc = parse_doc("query ($x: Int) { f(v: { a: $x }) }");
  let op = get_operation(&doc, None).unwrap();
  let Selection::Field(field) = &op.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let lit = field.arguments().unwrap().arguments()[0].value();

  let empty = Coerced::<TestVal>::new();
  let mut build = TestBuild::new();
  let val = coerce_literal(schema, v_arg.ty(), lit, &empty, &mut build).unwrap();
  assert_eq!(val, TestVal::Obj(vec![("a".to_string(), TestVal::Int(3))]));

  // When `$x` is explicitly null, `a` is null (not the default 3).
  let null_vars = coerced("query ($x: Int) { f(v: { a: $x }) }", r#"{"x":null}"#);
  let val_null = coerce_literal(schema, v_arg.ty(), lit, &null_vars, &mut build).unwrap();
  assert_eq!(
    val_null,
    TestVal::Obj(vec![("a".to_string(), TestVal::Null)])
  );

  // When `$x` is provided as 99, `a` is 99.
  let provided_vars = coerced("query ($x: Int) { f(v: { a: $x }) }", r#"{"x":99}"#);
  let val_99 = coerce_literal(schema, v_arg.ty(), lit, &provided_vars, &mut build).unwrap();
  assert_eq!(
    val_99,
    TestVal::Obj(vec![("a".to_string(), TestVal::Int(99))])
  );
}

#[test]
fn non_object_provided_input_rules() {
  // Null `variables` is treated as `{}` (GraphQL over HTTP).
  let v = coerced("query ($n: Int = 5) { a }", "null");
  assert_eq!(v.int("n"), Some(5));

  assert!(coerce_json("query ($n: Int) { a }", "[1, 2]").is_err());

  let errs = coerce_json("query ($a: Int!, $b: Int!) { a }", "{}").unwrap_err();
  assert_eq!(errs.len(), 2);
  let res: RequestErrorResult<()> = errs.into();
  assert_eq!(res.errors().len(), 2);
}

#[test]
fn deep_schema_default_chain_is_bounded() {
  let depth = if cfg!(miri) { 10usize } else { 200usize };
  let mut sdl = String::from("type Query { f(v: T0): String }\n");
  for i in 0..depth {
    let next = i + 1;
    sdl.push_str(&std::format!("input T{i} {{ next: T{next} = {{}} }}\n"));
  }
  sdl.push_str(&std::format!("input T{depth} {{ leaf: Int = 1 }}\n"));

  let schema = build_schema(&sdl);
  let doc = parse_doc("query ($v: T0) { f(v: $v) }");
  let op = get_operation(&doc, None).unwrap();
  let tape = read_json(r#"{"v":{}}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut build = TestBuild::new();
  let err =
    coerce_variable_values_with_budget(&schema, op, &tape.root(), &mut build, depth_budget())
      .expect_err("deep default chain must be refused rather than overflowing the stack");
  assert!(
    err.errors()[0].message().contains("depth"),
    "unexpected error: {}",
    err.errors()[0]
  );

  // Literal coercion enforces the same depth ceiling on `{}` with deep schema defaults.
  let doc_lit = parse_doc("{ f(v: {}) }");
  let op_lit = get_operation(&doc_lit, None).unwrap();
  let Selection::Field(field) = &op_lit.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let lit = field.arguments().unwrap().arguments()[0].value();
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let v_arg = schema
    .input(f_def.args(), schema.sym(b"v").unwrap())
    .unwrap();
  let empty = Coerced::<TestVal>::new();
  let lit_err =
    coerce_literal_with_budget(&schema, v_arg.ty(), lit, &empty, &mut build, depth_budget())
      .expect_err("deep default chain in literal coercion must be refused");
  assert!(
    lit_err.message().contains("depth"),
    "unexpected error: {lit_err}"
  );
}

#[test]
fn branching_schema_defaults_hit_work_budget() {
  let depth = if cfg!(miri) { 4usize } else { 25usize };
  let mut sdl = String::from("type Query { f(v: B0): String }\n");
  for i in 0..depth {
    let next = i + 1;
    sdl.push_str(&std::format!(
      "input B{i} {{ a: B{next} = {{}}, b: B{next} = {{}} }}\n"
    ));
  }
  sdl.push_str(&std::format!("input B{depth} {{ leaf: Int = 1 }}\n"));

  let schema = build_schema(&sdl);
  let doc = parse_doc("query ($v: B0) { f(v: $v) }");
  let op = get_operation(&doc, None).unwrap();
  let tape = read_json(r#"{"v":{}}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut build = UnitBuild;
  let res = coerce_variable_values(&schema, op, &tape.root(), &mut build);

  // Literal coercion enforces the same shared work budget.
  let doc_lit = parse_doc("{ f(v: {}) }");
  let op_lit = get_operation(&doc_lit, None).unwrap();
  let Selection::Field(field) = &op_lit.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let lit = field.arguments().unwrap().arguments()[0].value();
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let v_arg = schema
    .input(f_def.args(), schema.sym(b"v").unwrap())
    .unwrap();
  let empty = Coerced::<()>::new();
  let lit_res = coerce_literal(&schema, v_arg.ty(), lit, &empty, &mut build);

  if cfg!(miri) {
    assert!(res.is_ok(), "shallow branching defaults must succeed");
    assert!(
      lit_res.is_ok(),
      "shallow branching literal defaults must succeed"
    );
  } else {
    let err = res.expect_err("branching schema defaults must hit the coercion work budget");
    assert!(
      err.errors()[0].message().contains("work budget"),
      "unexpected error: {}",
      err.errors()[0]
    );
    let lit_err =
      lit_res.expect_err("branching schema defaults in literal coercion must hit the work budget");
    assert!(
      lit_err.message().contains("work budget"),
      "unexpected error: {lit_err}"
    );
  }
}

#[test]
fn mismatched_packed_type_does_not_panic_coerce_literal() {
  use morandi_compiler::schema::{PackedType, Sym, TypeId};

  let schema = base_schema();
  let doc = parse_doc("{ f(nums: 1) }");
  let op = get_operation(&doc, None).unwrap();
  let Selection::Field(field) = &op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let int_lit = field.arguments().unwrap().arguments()[0].value();
  let empty = Coerced::<TestVal>::new();
  let mut build = TestBuild::new();

  // Out-of-range symbol and type id.
  let bogus = PackedType::named(Sym::new(999_999), TypeId::new(999_999));
  assert!(coerce_literal(schema, bogus, int_lit, &empty, &mut build).is_err());

  // Valid symbol paired with out-of-range type id, wrapped non-null.
  let int_sym = schema.sym(b"Int").unwrap();
  let int_id = schema.type_of_sym(int_sym).unwrap();
  let bad_id = PackedType::named(int_sym, TypeId::new(999_999))
    .push_non_null()
    .unwrap();
  assert!(coerce_literal(schema, bad_id, int_lit, &empty, &mut build).is_err());

  // Malformed wrapper bits (0b11 and adjacent non-null 0b0101).
  let bad_code = PackedType::from_parts(int_sym, int_id, 0b11);
  assert!(coerce_literal(schema, bad_code, int_lit, &empty, &mut build).is_err());
  let double_non_null = PackedType::from_parts(int_sym, int_id, 0b0101);
  assert!(coerce_literal(schema, double_non_null, int_lit, &empty, &mut build).is_err());
}

#[test]
fn repeated_large_string_id_and_default_payloads_hit_byte_budget() {
  let payload_len = if cfg!(miri) { 256 } else { 65_536 };
  let rep_count = if cfg!(miri) { 20 } else { 100 };
  let big = "a".repeat(payload_len);
  let sdl = std::format!(
    r#"
    input BigDefault {{
      s: String = "{big}"
    }}
    type Query {{
      f(xs: [String], ids: [ID], bs: [BigDefault]): String
    }}
    "#
  );
  let schema = build_schema(&sdl);
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let xs_arg = schema
    .input(f_def.args(), schema.sym(b"xs").unwrap())
    .unwrap();
  let ids_arg = schema
    .input(f_def.args(), schema.sym(b"ids").unwrap())
    .unwrap();
  let bs_arg = schema
    .input(f_def.args(), schema.sym(b"bs").unwrap())
    .unwrap();

  let refs = vec!["$s"; rep_count].join(", ");
  let doc_str_src = std::format!("query ($s: String) {{ f(xs: [{refs}]) }}");
  let doc_str = parse_doc(&doc_str_src);
  let op_str = get_operation(&doc_str, None).unwrap();
  let json_str = std::format!(r#"{{"s":"{big}"}}"#);
  let tape_str = read_json(&json_str, DEFAULT_MAX_DEPTH).unwrap();
  let mut build = TestBuild::new();
  let vars_str = coerce_variable_values(&schema, op_str, &tape_str.root(), &mut build).unwrap();

  let Selection::Field(field_str) = &op_str.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let lit_str = field_str.arguments().unwrap().arguments()[0].value();
  let err_str = coerce_literal_with_budget(
    &schema,
    xs_arg.ty(),
    lit_str,
    &vars_str,
    &mut build,
    byte_budget(),
  )
  .expect_err("cloning a large String variable past the byte budget must fail");
  assert!(
    err_str.message().contains("byte budget"),
    "unexpected error: {err_str}"
  );

  // A small number of references stays well within the byte budget.
  let doc_small = parse_doc("query ($s: String) { f(xs: [$s, $s, $s, $s]) }");
  let op_small = get_operation(&doc_small, None).unwrap();
  let Selection::Field(field_small) = &op_small.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let lit_small = field_small.arguments().unwrap().arguments()[0].value();
  assert!(
    coerce_literal_with_budget(
      &schema,
      xs_arg.ty(),
      lit_small,
      &vars_str,
      &mut build,
      byte_budget()
    )
    .is_ok()
  );

  // String-valued ID variables enforce the same byte budget on clone.
  let doc_id_src = std::format!("query ($s: ID) {{ f(ids: [{refs}]) }}");
  let doc_id = parse_doc(&doc_id_src);
  let op_id = get_operation(&doc_id, None).unwrap();
  let vars_id = coerce_variable_values(&schema, op_id, &tape_str.root(), &mut build).unwrap();
  let Selection::Field(field_id) = &op_id.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let lit_id = field_id.arguments().unwrap().arguments()[0].value();
  let err_id = coerce_literal_with_budget(
    &schema,
    ids_arg.ty(),
    lit_id,
    &vars_id,
    &mut build,
    byte_budget(),
  )
  .expect_err("cloning a large ID variable past the byte budget must fail");
  assert!(
    err_id.message().contains("byte budget"),
    "unexpected error: {err_id}"
  );

  // Repeated cooked schema defaults enforce the same byte budget in both variable and literal
  // coercion.
  let objs = vec!["{}"; rep_count].join(", ");
  let doc_def_var = parse_doc("query ($bs: [BigDefault]) { f(bs: $bs) }");
  let op_def_var = get_operation(&doc_def_var, None).unwrap();
  let json_objs = std::format!(r#"{{"bs":[{objs}]}}"#);
  let tape_objs = read_json(&json_objs, DEFAULT_MAX_DEPTH).unwrap();
  let err_def_var = coerce_variable_values_with_budget(
    &schema,
    op_def_var,
    &tape_objs.root(),
    &mut build,
    byte_budget(),
  )
  .expect_err("expanding a large schema default string past the byte budget must fail");
  assert!(
    err_def_var.errors()[0].message().contains("byte budget"),
    "unexpected error: {}",
    err_def_var.errors()[0]
  );

  let doc_def_lit_src = std::format!("{{ f(bs: [{objs}]) }}");
  let doc_def_lit = parse_doc(&doc_def_lit_src);
  let op_def_lit = get_operation(&doc_def_lit, None).unwrap();
  let Selection::Field(field_def_lit) = &op_def_lit.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let lit_def = field_def_lit.arguments().unwrap().arguments()[0].value();
  let empty = Coerced::<TestVal>::new();
  let err_def_lit = coerce_literal_with_budget(
    &schema,
    bs_arg.ty(),
    lit_def,
    &empty,
    &mut build,
    byte_budget(),
  )
  .expect_err("expanding a large schema default string in literal past the byte budget must fail");
  assert!(
    err_def_lit.message().contains("byte budget"),
    "unexpected error: {err_def_lit}"
  );
}

/// Minimal synthetic `Literal` representing `depth` nested single-element lists.
struct DeepListLit(usize);

impl Literal for DeepListLit {
  type Child<'a> = Self;

  fn kind(&self) -> LiteralKind {
    LiteralKind::List
  }

  fn as_bool(&self) -> Option<bool> {
    None
  }

  fn as_int(&self) -> Option<&str> {
    None
  }

  fn as_float(&self) -> Option<&str> {
    None
  }

  fn as_str(&self) -> Option<std::borrow::Cow<'_, str>> {
    None
  }

  fn as_enum(&self) -> Option<&str> {
    None
  }

  fn as_variable(&self) -> Option<&str> {
    None
  }

  fn elements(&self) -> Option<impl Iterator<Item = Self::Child<'_>> + '_> {
    Some((self.0 > 0).then(|| Self(self.0 - 1)).into_iter())
  }

  fn fields(&self) -> Option<impl Iterator<Item = (&str, Self::Child<'_>)> + '_> {
    None::<core::iter::Empty<(&str, Self)>>
  }
}

#[test]
fn custom_scalar_literal_and_input_subtrees_share_work_byte_and_depth_budgets() {
  let null_count = if cfg!(miri) { 16 } else { 4_096 };
  let work_refs = if cfg!(miri) { 20 } else { 260 };
  let custom_work = || {
    if cfg!(miri) {
      CoercionBudget::with_work_limit(256)
    } else {
      work_budget()
    }
  };
  let byte_len = if cfg!(miri) { 256 } else { 65_536 };
  let byte_refs = if cfg!(miri) { 20 } else { 100 };

  let nulls = vec!["null"; null_count].join(", ");
  let sdl = std::format!(
    r#"
    scalar JSON
    input JBox {{
      j: JSON = [{nulls}]
    }}
    type Query {{
      f(js: [JSON], boxes: [JBox]): String
    }}
    "#
  );
  let schema = build_schema(&sdl);
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let js_arg = schema
    .input(f_def.args(), schema.sym(b"js").unwrap())
    .unwrap();
  let boxes_arg = schema
    .input(f_def.args(), schema.sym(b"boxes").unwrap())
    .unwrap();

  let refs_work = vec!["$j"; work_refs].join(", ");
  let refs_byte = vec!["$j"; byte_refs].join(", ");
  let mut build = TestBuild::new();

  // Variable default literal `[null; null_count]` accounts for all `null_count + 1` nodes so
  // cloning it `work_refs` times hits the work budget identically to a provided JSON input, with
  // negligible payload bytes.
  let doc_default_src = std::format!("query ($j: JSON = [{nulls}]) {{ f(js: [{refs_work}]) }}");
  let doc_default = parse_doc(&doc_default_src);
  let op_default = get_operation(&doc_default, None).unwrap();
  let empty_json = read_json("{}", DEFAULT_MAX_DEPTH).unwrap();
  let vars_default =
    coerce_variable_values(&schema, op_default, &empty_json.root(), &mut build).unwrap();
  let Selection::Field(field_default) =
    &op_default.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let lit_default = field_default.arguments().unwrap().arguments()[0].value();
  let err_default = coerce_literal_with_budget(
    &schema,
    js_arg.ty(),
    lit_default,
    &vars_default,
    &mut build,
    custom_work(),
  )
  .expect_err("cloning a custom scalar list default past the work budget must fail");
  assert!(
    err_default.message().contains("work budget"),
    "unexpected error: {err_default}"
  );

  // Equivalent provided JSON input hits the same work budget.
  let doc_input_src = std::format!("query ($j: JSON) {{ f(js: [{refs_work}]) }}");
  let doc_input = parse_doc(&doc_input_src);
  let op_input = get_operation(&doc_input, None).unwrap();
  let json_input = std::format!(r#"{{"j":[{nulls}]}}"#);
  let tape_input = read_json(&json_input, DEFAULT_MAX_DEPTH).unwrap();
  let vars_input =
    coerce_variable_values(&schema, op_input, &tape_input.root(), &mut build).unwrap();
  let Selection::Field(field_input) = &op_input.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let lit_input = field_input.arguments().unwrap().arguments()[0].value();
  let err_input = coerce_literal_with_budget(
    &schema,
    js_arg.ty(),
    lit_input,
    &vars_input,
    &mut build,
    custom_work(),
  )
  .expect_err("cloning a custom scalar list input past the work budget must fail");
  assert!(
    err_input.message().contains("work budget"),
    "unexpected error: {err_input}"
  );

  // Schema default custom scalar list expanded `work_refs` times hits the work budget.
  let objs = vec!["{}"; work_refs].join(", ");
  let doc_boxes_src = std::format!("{{ f(boxes: [{objs}]) }}");
  let doc_boxes = parse_doc(&doc_boxes_src);
  let op_boxes = get_operation(&doc_boxes, None).unwrap();
  let Selection::Field(field_boxes) = &op_boxes.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let lit_boxes = field_boxes.arguments().unwrap().arguments()[0].value();
  let empty = Coerced::<()>::new();
  let mut unit_build = UnitBuild;
  let err_boxes = coerce_literal_with_budget(
    &schema,
    boxes_arg.ty(),
    lit_boxes,
    &empty,
    &mut unit_build,
    custom_work(),
  )
  .expect_err("expanding a custom scalar schema default past the work budget must fail");
  assert!(
    err_boxes.message().contains("work budget"),
    "unexpected error: {err_boxes}"
  );

  // Custom scalar root string payload bytes are charged identically for inputs and defaults.
  let big = "z".repeat(byte_len);
  let doc_big_lit_src = std::format!(r#"query ($j: JSON = "{big}") {{ f(js: [{refs_byte}]) }}"#);
  let doc_big_lit = parse_doc(&doc_big_lit_src);
  let op_big_lit = get_operation(&doc_big_lit, None).unwrap();
  let vars_big_lit =
    coerce_variable_values(&schema, op_big_lit, &empty_json.root(), &mut build).unwrap();
  let Selection::Field(field_big_lit) =
    &op_big_lit.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let lit_big = field_big_lit.arguments().unwrap().arguments()[0].value();
  let err_big_lit = coerce_literal_with_budget(
    &schema,
    js_arg.ty(),
    lit_big,
    &vars_big_lit,
    &mut build,
    byte_budget(),
  )
  .expect_err("cloning a custom scalar string default past the byte budget must fail");
  assert!(
    err_big_lit.message().contains("byte budget"),
    "unexpected error: {err_big_lit}"
  );

  let json_big = std::format!(r#"{{"j":"{big}"}}"#);
  let tape_big = read_json(&json_big, DEFAULT_MAX_DEPTH).unwrap();
  let vars_big_in =
    coerce_variable_values(&schema, op_input, &tape_big.root(), &mut build).unwrap();
  let err_big_in = coerce_literal_with_budget(
    &schema,
    js_arg.ty(),
    lit_input,
    &vars_big_in,
    &mut build,
    byte_budget(),
  )
  .expect_err("cloning a custom scalar string input past the byte budget must fail");
  assert!(
    err_big_in.message().contains("byte budget"),
    "unexpected error: {err_big_in}"
  );

  // Custom scalar input nesting enforces the depth limit.
  let deep_levels = if cfg!(miri) { 12 } else { 140 };
  let mut deep = SynInput::List(Vec::new());
  for _ in 0..deep_levels {
    deep = SynInput::List(vec![deep]);
  }
  let deep_vars = SynInput::Obj(vec![("j".to_string(), deep)]);
  let err_deep =
    coerce_variable_values_with_budget(&schema, op_input, &deep_vars, &mut build, depth_budget())
      .expect_err("deeply nested custom scalar input must hit depth limit");
  assert!(
    err_deep.errors()[0].message().contains("depth"),
    "unexpected error: {}",
    err_deep.errors()[0]
  );

  // Custom scalar literal nesting enforces the depth limit as well.
  let json_sym = schema.sym(b"JSON").unwrap();
  let json_id = schema.type_of_sym(json_sym).unwrap();
  let json_ty = morandi_compiler::schema::PackedType::named(json_sym, json_id);
  let empty = Coerced::<TestVal>::new();
  let err_deep_lit = coerce_literal_with_budget(
    &schema,
    json_ty,
    &DeepListLit(deep_levels),
    &empty,
    &mut build,
    depth_budget(),
  )
  .expect_err("deeply nested custom scalar literal must hit depth limit");
  assert!(
    err_deep_lit.message().contains("depth"),
    "unexpected error: {err_deep_lit}"
  );
}

#[test]
fn coercion_errors_are_bounded_in_count_and_message_length() {
  // Many failing variables stop at the variable-error cap before response limits apply.
  let var_count = if cfg!(miri) { 129 } else { 300 };
  let decls = (0..var_count)
    .map(|i| std::format!("$v{i}: Int!"))
    .collect::<Vec<_>>()
    .join(", ");
  let query = std::format!("query ({decls}) {{ a }}");
  let errs = coerce_json(&query, "{}").expect_err("missing required variables must fail");
  assert_eq!(errs.len(), 128);

  // Oversized invalid enum values and variable names are truncated in diagnostic messages.
  let enum_reps = if cfg!(miri) { 40 } else { 5_000 };
  let long_enum = "BAD_".repeat(enum_reps);
  let json_bad = std::format!(r#"{{"c":"{long_enum}"}}"#);
  let enum_errs = coerce_json("query ($c: Color) { a }", &json_bad).unwrap_err();
  assert!(
    enum_errs.errors()[0].message().len() <= 512,
    "message should stay bounded, got {} bytes",
    enum_errs.errors()[0].message().len()
  );
  assert!(enum_errs.errors()[0].message().contains("..."));

  let var_len = if cfg!(miri) { 160 } else { 10_000 };
  let long_var = "v".repeat(var_len);
  let long_var_query = std::format!("query (${long_var}: Int!) {{ a }}");
  let var_errs = coerce_json(&long_var_query, "{}").unwrap_err();
  assert!(
    var_errs.errors()[0].message().len() <= 512,
    "message should stay bounded, got {} bytes",
    var_errs.errors()[0].message().len()
  );
  assert!(var_errs.errors()[0].message().contains("..."));
}

#[test]
fn depth_composition_variable_name_bytes_and_null_field_depth_are_exact() {
  let sdl = r#"
    input N {
      next: [[N]]
      tail: N
    }
    input N3 {
      next: [[[N3]]]
    }
    type Query {
      f(x: N, x3: N3, xs3: [[[N3]]], xs: [String], ns: [N]): String
    }
  "#;
  let schema = build_schema(sdl);
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let x_arg = schema
    .input(f_def.args(), schema.sym(b"x").unwrap())
    .unwrap();
  let x3_arg = schema
    .input(f_def.args(), schema.sym(b"x3").unwrap())
    .unwrap();
  let xs3_arg = schema
    .input(f_def.args(), schema.sym(b"xs3").unwrap())
    .unwrap();
  let xs_arg = schema
    .input(f_def.args(), schema.sym(b"xs").unwrap())
    .unwrap();
  let ns_arg = schema
    .input(f_def.args(), schema.sym(b"ns").unwrap())
    .unwrap();

  let make_chain = |next_links: usize, tail_links: usize, leaf: &str| -> String {
    let mut s = leaf.to_string();
    for _ in 0..tail_links {
      s = std::format!(r#"{{"tail":{s}}}"#);
    }
    for _ in 0..next_links {
      s = std::format!(r#"{{"next":{s}}}"#);
    }
    s
  };

  let mut build = TestBuild::new();

  // Every container (object or list, including empty `{}`) counts 1 nesting level.
  // Under `depth_budget()` (`8` under Miri, `128` natively):
  //   `n_links` `next` links (3 levels each) + 1 `tail` link (1) + terminal `{}` (1) = exact limit;
  //   adding one more `tail` link reaches `limit + 1` for both `{}` and `{"tail":null}`.
  let n_links = if cfg!(miri) { 2usize } else { 42usize };
  let n3_over = if cfg!(miri) { 2usize } else { 32usize };
  let n3_ok = if cfg!(miri) { 1usize } else { 31usize };
  let n_wrap_ok = if cfg!(miri) { 1usize } else { 41usize };

  let doc_var = parse_doc("query ($v: N) { f(x: $v) }");
  let op_var = get_operation(&doc_var, None).unwrap();

  let json_128 = std::format!(r#"{{"v":{}}}"#, make_chain(n_links, 1, "{}"));
  let tape_128 = read_json(&json_128, DEFAULT_MAX_DEPTH).unwrap();
  let vars_128 = coerce_variable_values_with_budget(
    &schema,
    op_var,
    &tape_128.root(),
    &mut build,
    depth_budget(),
  )
  .unwrap();

  let json_128_null = std::format!(r#"{{"v":{}}}"#, make_chain(n_links, 1, r#"{"tail":null}"#));
  let tape_128_null = read_json(&json_128_null, DEFAULT_MAX_DEPTH).unwrap();
  assert!(
    coerce_variable_values_with_budget(
      &schema,
      op_var,
      &tape_128_null.root(),
      &mut build,
      depth_budget()
    )
    .is_ok()
  );

  let json_129_empty = std::format!(r#"{{"v":{}}}"#, make_chain(n_links, 2, "{}"));
  let tape_129_empty = read_json(&json_129_empty, DEFAULT_MAX_DEPTH).unwrap();
  let err_empty = coerce_variable_values_with_budget(
    &schema,
    op_var,
    &tape_129_empty.root(),
    &mut build,
    depth_budget(),
  )
  .expect_err("terminal empty object past depth limit must be refused");
  assert!(
    err_empty.errors()[0].message().contains("depth"),
    "unexpected error: {}",
    err_empty.errors()[0]
  );

  let json_129_null = std::format!(r#"{{"v":{}}}"#, make_chain(n_links, 2, r#"{"tail":null}"#));
  let tape_129_null = read_json(&json_129_null, DEFAULT_MAX_DEPTH).unwrap();
  let err_null = coerce_variable_values_with_budget(
    &schema,
    op_var,
    &tape_129_null.root(),
    &mut build,
    depth_budget(),
  )
  .expect_err("explicit null field past depth limit must be refused");
  assert!(
    err_null.errors()[0].message().contains("depth"),
    "unexpected error: {}",
    err_null.errors()[0]
  );

  // `input N3 { next: [[[N3]]] }`: `n3_over` `next` links around `{}` reaches `limit + 1`
  // (refused); `$n: [[[N3]]]` with `n3_ok` links reaches exact `limit` (passes at depth 0,
  // refused inside `{ next: $n }` at depth 1).
  let doc_n3 = parse_doc("query ($n: N3) { f(x3: $n) }");
  let op_n3 = get_operation(&doc_n3, None).unwrap();
  let json_n3_129 = std::format!(r#"{{"n":{}}}"#, make_chain(n3_over, 0, "{}"));
  let tape_n3_129 = read_json(&json_n3_129, DEFAULT_MAX_DEPTH).unwrap();
  let err_n3_129 = coerce_variable_values_with_budget(
    &schema,
    op_n3,
    &tape_n3_129.root(),
    &mut build,
    depth_budget(),
  )
  .expect_err("`next: [[[N3]]]` chain past depth limit must be refused");
  assert!(
    err_n3_129.errors()[0].message().contains("depth"),
    "unexpected error: {}",
    err_n3_129.errors()[0]
  );

  let doc_xs3 = parse_doc("query ($n: [[[N3]]]) { f(xs3: $n) }");
  let op_xs3 = get_operation(&doc_xs3, None).unwrap();
  let json_xs3_128 = std::format!(r#"{{"n":{}}}"#, make_chain(n3_ok, 0, "{}"));
  let tape_xs3_128 = read_json(&json_xs3_128, DEFAULT_MAX_DEPTH).unwrap();
  let vars_xs3_128 = coerce_variable_values_with_budget(
    &schema,
    op_xs3,
    &tape_xs3_128.root(),
    &mut build,
    depth_budget(),
  )
  .unwrap();

  let Selection::Field(f_xs3) = &op_xs3.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  assert!(
    coerce_literal_with_budget(
      &schema,
      xs3_arg.ty(),
      f_xs3.arguments().unwrap().arguments()[0].value(),
      &vars_xs3_128,
      &mut build,
      depth_budget(),
    )
    .is_ok()
  );

  let doc_sub_n3 = parse_doc("query ($n: [[[N3]]]) { f(x3: { next: $n }) }");
  let op_sub_n3 = get_operation(&doc_sub_n3, None).unwrap();
  let Selection::Field(f_sub_n3) = &op_sub_n3.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let err_sub_n3 = coerce_literal_with_budget(
    &schema,
    x3_arg.ty(),
    f_sub_n3.arguments().unwrap().arguments()[0].value(),
    &vars_xs3_128,
    &mut build,
    depth_budget(),
  )
  .expect_err("limit-depth `[[[N3]]]` variable inside `{ next: $n }` must exceed depth limit");
  assert!(
    err_sub_n3.message().contains("depth"),
    "unexpected error: {err_sub_n3}"
  );

  // Substituting a limit-depth variable at depth 0 succeeds, while at depth 1 (`{ tail: $v }`)
  // exceeds the depth limit and is refused.
  let doc_sub_0 = parse_doc("query ($v: N) { f(x: $v) }");
  let op_sub_0 = get_operation(&doc_sub_0, None).unwrap();
  let Selection::Field(f0) = &op_sub_0.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  assert!(
    coerce_literal_with_budget(
      &schema,
      x_arg.ty(),
      f0.arguments().unwrap().arguments()[0].value(),
      &vars_128,
      &mut build,
      depth_budget(),
    )
    .is_ok()
  );

  let doc_sub_1 = parse_doc("query ($v: N) { f(x: { tail: $v }) }");
  let op_sub_1 = get_operation(&doc_sub_1, None).unwrap();
  let Selection::Field(f1) = &op_sub_1.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let err_sub_1 = coerce_literal_with_budget(
    &schema,
    x_arg.ty(),
    f1.arguments().unwrap().arguments()[0].value(),
    &vars_128,
    &mut build,
    depth_budget(),
  )
  .expect_err("limit-depth variable at depth 1 must exceed depth limit");
  assert!(
    err_sub_1.message().contains("depth"),
    "unexpected error: {err_sub_1}"
  );

  // `(limit - 1)`-depth variable (`n_links` `next` links + terminal `{}`) substituted into
  // `{ next: [[$v]] }` (depth 3) reaches combined depth `limit + 2` and is refused; `n_wrap_ok`
  // `next` links reaches `limit - 1` and succeeds.
  let json_127 = std::format!(r#"{{"v":{}}}"#, make_chain(n_links, 0, "{}"));
  let tape_127 = read_json(&json_127, DEFAULT_MAX_DEPTH).unwrap();
  let vars_127 = coerce_variable_values_with_budget(
    &schema,
    op_var,
    &tape_127.root(),
    &mut build,
    depth_budget(),
  )
  .unwrap();

  let json_124 = std::format!(r#"{{"v":{}}}"#, make_chain(n_wrap_ok, 0, "{}"));
  let tape_124 = read_json(&json_124, DEFAULT_MAX_DEPTH).unwrap();
  let vars_124 = coerce_variable_values_with_budget(
    &schema,
    op_var,
    &tape_124.root(),
    &mut build,
    depth_budget(),
  )
  .unwrap();

  let doc_wrap = parse_doc("query ($v: N) { f(x: { next: [[$v]] }) }");
  let op_wrap = get_operation(&doc_wrap, None).unwrap();
  let Selection::Field(fw) = &op_wrap.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let lit_wrap = fw.arguments().unwrap().arguments()[0].value();
  assert!(
    coerce_literal_with_budget(
      &schema,
      x_arg.ty(),
      lit_wrap,
      &vars_124,
      &mut build,
      depth_budget()
    )
    .is_ok()
  );
  let err_wrap = coerce_literal_with_budget(
    &schema,
    x_arg.ty(),
    lit_wrap,
    &vars_127,
    &mut build,
    depth_budget(),
  )
  .expect_err("(limit - 1)-depth variable inside `{ next: [[$v]] }` must exceed depth limit");
  assert!(
    err_wrap.message().contains("depth"),
    "unexpected error: {err_wrap}"
  );

  // Five references to a String variable plus five 1-byte variable names exceed the byte budget;
  // four references succeed.
  let payload_len = if cfg!(miri) { 819 } else { 838_860 };
  let payload = "x".repeat(payload_len);
  let doc_str_var = parse_doc("query ($s: String) { f(xs: [$s, $s, $s, $s, $s]) }");
  let op_str_var = get_operation(&doc_str_var, None).unwrap();
  let json_payload = std::format!(r#"{{"s":"{payload}"}}"#);
  let tape_payload = read_json(&json_payload, DEFAULT_MAX_DEPTH).unwrap();
  let vars_payload =
    coerce_variable_values(&schema, op_str_var, &tape_payload.root(), &mut build).unwrap();
  let Selection::Field(f5) = &op_str_var.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let err_5 = coerce_literal_with_budget(
    &schema,
    xs_arg.ty(),
    f5.arguments().unwrap().arguments()[0].value(),
    &vars_payload,
    &mut build,
    byte_budget(),
  )
  .expect_err("5 references plus variable name bytes must exceed byte budget");
  assert!(
    err_5.message().contains("byte budget"),
    "unexpected error: {err_5}"
  );

  let doc_4 = parse_doc("query ($s: String) { f(xs: [$s, $s, $s, $s]) }");
  let op_4 = get_operation(&doc_4, None).unwrap();
  let Selection::Field(f4) = &op_4.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  assert!(
    coerce_literal_with_budget(
      &schema,
      xs_arg.ty(),
      f4.arguments().unwrap().arguments()[0].value(),
      &vars_payload,
      &mut build,
      byte_budget(),
    )
    .is_ok()
  );

  // Repeated absent input-object variable references with long names charge name bytes.
  let absent_len = if cfg!(miri) { 256 } else { 65_536 };
  let absent_count = if cfg!(miri) { 20 } else { 70 };
  let long_absent = "v".repeat(absent_len);
  let elems = vec![std::format!("{{ tail: ${long_absent} }}"); absent_count].join(", ");
  let doc_absent_src = std::format!("query (${long_absent}: N) {{ f(ns: [{elems}]) }}");
  let doc_absent = parse_doc(&doc_absent_src);
  let op_absent = get_operation(&doc_absent, None).unwrap();
  let Selection::Field(fa) = &op_absent.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let empty = Coerced::<TestVal>::new();
  let err_absent = coerce_literal_with_budget(
    &schema,
    ns_arg.ty(),
    fa.arguments().unwrap().arguments()[0].value(),
    &empty,
    &mut build,
    byte_budget(),
  )
  .expect_err("repeated absent variable reference names must hit byte budget");
  assert!(
    err_absent.message().contains("byte budget"),
    "unexpected error: {err_absent}"
  );
}

#[test]
fn long_schema_names_defer_decoding_charge_defaults_and_truncate_errors() {
  let name_pad = if cfg!(miri) { 511 } else { 65_535 };
  let empty_count = if cfg!(miri) { 20 } else { 1_000 };
  let over_count = if cfg!(miri) { 10 } else { 70 };

  let big_type = std::format!("T{}", "a".repeat(name_pad));
  let big_opt_field = std::format!("f{}", "b".repeat(name_pad));
  let big_def_field = std::format!("d{}", "c".repeat(name_pad));
  let big_req_field = std::format!("r{}", "e".repeat(name_pad));
  let big_scalar = std::format!("S{}", "s".repeat(name_pad));
  let sdl = std::format!(
    "scalar {big_scalar}\n\
     input {big_type} {{ {big_opt_field}: Int }}\n\
     input DefRow {{ {big_def_field}: Int = 1 }}\n\
     input ReqRow {{ {big_req_field}: Int! }}\n\
     type Query {{\n\
       f(opt: [{big_type}], def: [DefRow], req: ReqRow, sc: [{big_scalar}]): String\n\
     }}\n"
  );
  let schema = build_schema(&sdl);
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let opt_arg = schema
    .input(f_def.args(), schema.sym(b"opt").unwrap())
    .unwrap();
  let def_arg = schema
    .input(f_def.args(), schema.sym(b"def").unwrap())
    .unwrap();
  let sc_arg = schema
    .input(f_def.args(), schema.sym(b"sc").unwrap())
    .unwrap();

  let mut build = TestBuild::new();
  let empty = Coerced::<TestVal>::new();

  // Many empty objects with an omitted long optional field succeed without scanning its name.
  let empty_objs = vec!["{}"; empty_count].join(", ");
  let doc_opt_src = std::format!("query ($v: [{big_type}]) {{ f(opt: $v) }}");
  let doc_opt = parse_doc(&doc_opt_src);
  let op_opt = get_operation(&doc_opt, None).unwrap();
  let tape_opt = read_json(
    &std::format!(r#"{{"v":[{empty_objs}]}}"#),
    DEFAULT_MAX_DEPTH,
  )
  .unwrap();
  assert!(
    coerce_variable_values_with_budget(
      &schema,
      op_opt,
      &tape_opt.root(),
      &mut build,
      byte_budget()
    )
    .is_ok()
  );

  let doc_opt_lit_src = std::format!("{{ f(opt: [{empty_objs}]) }}");
  let doc_opt_lit = parse_doc(&doc_opt_lit_src);
  let op_opt_lit = get_operation(&doc_opt_lit, None).unwrap();
  let Selection::Field(f_opt) = &op_opt_lit.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  assert!(
    coerce_literal_with_budget(
      &schema,
      opt_arg.ty(),
      f_opt.arguments().unwrap().arguments()[0].value(),
      &empty,
      &mut build,
      byte_budget(),
    )
    .is_ok()
  );

  // Repeated empty objects with a long defaulted field name charge name bytes before coercion.
  let empty_over = vec!["{}"; over_count].join(", ");
  let doc_def = parse_doc("query ($v: [DefRow]) { f(def: $v) }");
  let op_def = get_operation(&doc_def, None).unwrap();
  let tape_def = read_json(
    &std::format!(r#"{{"v":[{empty_over}]}}"#),
    DEFAULT_MAX_DEPTH,
  )
  .unwrap();
  let err_def = coerce_variable_values_with_budget(
    &schema,
    op_def,
    &tape_def.root(),
    &mut build,
    byte_budget(),
  )
  .expect_err("repeated long defaulted field names must exceed byte budget");
  assert!(
    err_def.errors()[0].message().contains("byte budget"),
    "unexpected error: {}",
    err_def.errors()[0]
  );

  let doc_def_lit_src = std::format!("{{ f(def: [{empty_over}]) }}");
  let doc_def_lit = parse_doc(&doc_def_lit_src);
  let op_def_lit = get_operation(&doc_def_lit, None).unwrap();
  let Selection::Field(f_def_lit) = &op_def_lit.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let err_def_lit = coerce_literal_with_budget(
    &schema,
    def_arg.ty(),
    f_def_lit.arguments().unwrap().arguments()[0].value(),
    &empty,
    &mut build,
    byte_budget(),
  )
  .expect_err("repeated long defaulted field names in literal coercion must exceed byte budget");
  assert!(
    err_def_lit.message().contains("byte budget"),
    "unexpected error: {err_def_lit}"
  );

  // Repeated items of a long custom scalar name charge the scalar type name bytes.
  let ones_over = vec!["1"; over_count].join(", ");
  let doc_sc_src = std::format!("query ($v: [{big_scalar}]) {{ f(sc: $v) }}");
  let doc_sc = parse_doc(&doc_sc_src);
  let op_sc = get_operation(&doc_sc, None).unwrap();
  let tape_sc = read_json(&std::format!(r#"{{"v":[{ones_over}]}}"#), DEFAULT_MAX_DEPTH).unwrap();
  let err_sc =
    coerce_variable_values_with_budget(&schema, op_sc, &tape_sc.root(), &mut build, byte_budget())
      .expect_err("repeated long custom scalar type names must exceed byte budget");
  assert!(
    err_sc.errors()[0].message().contains("byte budget"),
    "unexpected error: {}",
    err_sc.errors()[0]
  );

  let doc_sc_lit_src = std::format!("{{ f(sc: [{ones_over}]) }}");
  let doc_sc_lit = parse_doc(&doc_sc_lit_src);
  let op_sc_lit = get_operation(&doc_sc_lit, None).unwrap();
  let Selection::Field(f_sc_lit) = &op_sc_lit.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let err_sc_lit = coerce_literal_with_budget(
    &schema,
    sc_arg.ty(),
    f_sc_lit.arguments().unwrap().arguments()[0].value(),
    &empty,
    &mut build,
    byte_budget(),
  )
  .expect_err("repeated long custom scalar type names in literal coercion must exceed byte budget");
  assert!(
    err_sc_lit.message().contains("byte budget"),
    "unexpected error: {err_sc_lit}"
  );

  // Missing required field error truncates oversized schema field names.
  let doc_req = parse_doc("query ($v: ReqRow) { f(req: $v) }");
  let op_req = get_operation(&doc_req, None).unwrap();
  let tape_req = read_json(r#"{"v":{}}"#, DEFAULT_MAX_DEPTH).unwrap();
  let err_req = coerce_variable_values(&schema, op_req, &tape_req.root(), &mut build)
    .expect_err("missing required field must fail");
  let msg = err_req.errors()[0].message();
  assert!(
    msg.len() < 512,
    "error message must be bounded: len={}",
    msg.len()
  );
  assert!(
    msg.contains("..."),
    "long schema field name must truncate: {msg}"
  );
}

#[test]
fn escaped_and_block_string_literals_charge_budget_before_decoding() {
  use std::borrow::Cow;

  let sdl = r#"
    scalar JSON
    type Query {
      f(s: String, id: ID, j: JSON, xs: [String], ids: [ID], js: [JSON]): String
    }
  "#;
  let schema = build_schema(sdl);
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let s_arg = schema
    .input(f_def.args(), schema.sym(b"s").unwrap())
    .unwrap();
  let id_arg = schema
    .input(f_def.args(), schema.sym(b"id").unwrap())
    .unwrap();
  let j_arg = schema
    .input(f_def.args(), schema.sym(b"j").unwrap())
    .unwrap();
  let xs_arg = schema
    .input(f_def.args(), schema.sym(b"xs").unwrap())
    .unwrap();
  let ids_arg = schema
    .input(f_def.args(), schema.sym(b"ids").unwrap())
    .unwrap();
  let js_arg = schema
    .input(f_def.args(), schema.sym(b"js").unwrap())
    .unwrap();

  struct OversizedStrLit(usize);

  impl Literal for OversizedStrLit {
    type Child<'a> = Self;

    fn kind(&self) -> LiteralKind {
      LiteralKind::String
    }
    fn as_bool(&self) -> Option<bool> {
      None
    }
    fn as_int(&self) -> Option<&str> {
      None
    }
    fn as_float(&self) -> Option<&str> {
      None
    }
    fn as_str(&self) -> Option<Cow<'_, str>> {
      panic!("as_str must not be invoked when str_len exceeds byte budget");
    }
    fn str_len(&self) -> Option<usize> {
      Some(self.0)
    }
    fn as_enum(&self) -> Option<&str> {
      None
    }
    fn as_variable(&self) -> Option<&str> {
      None
    }
    fn elements(&self) -> Option<impl Iterator<Item = Self::Child<'_>> + '_> {
      None::<core::iter::Empty<Self>>
    }
    fn fields(&self) -> Option<impl Iterator<Item = (&str, Self::Child<'_>)> + '_> {
      None::<core::iter::Empty<(&str, Self)>>
    }
  }

  let empty = Coerced::<TestVal>::new();
  let mut build = TestBuild::new();
  let huge = OversizedStrLit(5 * 1024 * 1024);

  for (label, ty) in [
    ("String", s_arg.ty()),
    ("ID", id_arg.ty()),
    ("custom scalar", j_arg.ty()),
  ] {
    let err = coerce_literal(&schema, ty, &huge, &empty, &mut build)
      .expect_err("oversized string literal must fail before decoding");
    assert!(
      err.message().contains("byte budget"),
      "{label}: unexpected error: {err}"
    );
  }

  // Real AST escaped string and block string literals crossing the remaining byte budget are
  // measured via `str_len` and refused before decoding.
  let chunk_len = if cfg!(miri) { 256 } else { 65_536 };
  let fill_count = if cfg!(miri) { 15 } else { 63 };
  let tail_len = if cfg!(miri) { 300 } else { 66_000 };
  let chunk = "a".repeat(chunk_len);
  let fill_json = std::format!(r#"{{"v":"{chunk}"}}"#);
  let fill_tape = read_json(&fill_json, DEFAULT_MAX_DEPTH).unwrap();
  let refs_fill = vec!["$v"; fill_count].join(", ");

  let escaped_tail = "\\n".repeat(tail_len);
  let doc_esc_src =
    std::format!("query ($v: String) {{ f(xs: [{refs_fill}, \"{escaped_tail}\"]) }}");
  let doc_esc = parse_doc(&doc_esc_src);
  let op_esc = get_operation(&doc_esc, None).unwrap();
  let vars_s = coerce_variable_values(&schema, op_esc, &fill_tape.root(), &mut build).unwrap();
  let doc_id_var = parse_doc("query ($v: ID) { f(ids: [$v]) }");
  let vars_id = coerce_variable_values(
    &schema,
    get_operation(&doc_id_var, None).unwrap(),
    &fill_tape.root(),
    &mut build,
  )
  .unwrap();
  let doc_j_var = parse_doc("query ($v: JSON) { f(js: [$v]) }");
  let vars_j = coerce_variable_values(
    &schema,
    get_operation(&doc_j_var, None).unwrap(),
    &fill_tape.root(),
    &mut build,
  )
  .unwrap();
  let Selection::Field(f_esc) = &op_esc.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let list_esc = f_esc.arguments().unwrap().arguments()[0].value();
  assert_eq!(
    list_esc.elements().unwrap().last().unwrap().str_len(),
    Some(tail_len)
  );
  for (ty, vars) in [
    (xs_arg.ty(), &vars_s),
    (ids_arg.ty(), &vars_id),
    (js_arg.ty(), &vars_j),
  ] {
    let err = coerce_literal_with_budget(&schema, ty, list_esc, vars, &mut build, byte_budget())
      .expect_err("escaped string literal exceeding remaining byte budget must fail");
    assert!(
      err.message().contains("byte budget"),
      "unexpected error: {err}"
    );
  }

  let block_tail = "b".repeat(tail_len);
  let doc_blk_src =
    std::format!("query ($v: String) {{ f(xs: [{refs_fill}, \"\"\"\n  {block_tail}\n\"\"\"]) }}");
  let doc_blk = parse_doc(&doc_blk_src);
  let op_blk = get_operation(&doc_blk, None).unwrap();
  let Selection::Field(f_blk) = &op_blk.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let list_blk = f_blk.arguments().unwrap().arguments()[0].value();
  assert_eq!(
    list_blk.elements().unwrap().last().unwrap().str_len(),
    Some(tail_len)
  );
  let err_blk = coerce_literal_with_budget(
    &schema,
    xs_arg.ty(),
    list_blk,
    &vars_s,
    &mut build,
    byte_budget(),
  )
  .expect_err("block string literal exceeding remaining byte budget must fail");
  assert!(
    err_blk.message().contains("byte budget"),
    "unexpected error: {err_blk}"
  );

  // Under-budget escaped and block strings still decode identically.
  let ok_doc = parse_doc("{ f(s: \"a\\nb\", id: \"\"\"\n  hello\n  world\n\"\"\") }");
  let ok_op = get_operation(&ok_doc, None).unwrap();
  let Selection::Field(ok_f) = &ok_op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let args = ok_f.arguments().unwrap().arguments();
  assert_eq!(
    coerce_literal(&schema, s_arg.ty(), args[0].value(), &empty, &mut build).unwrap(),
    TestVal::Str("a\nb".into())
  );
  assert_eq!(
    coerce_literal(&schema, id_arg.ty(), args[1].value(), &empty, &mut build).unwrap(),
    TestVal::Str("hello\nworld".into())
  );
}

#[test]
fn sparse_wide_optional_input_objects_do_not_exhaust_work_budget() {
  let fields = if cfg!(miri) { 32usize } else { 1_024usize };
  let count = if cfg!(miri) { 33usize } else { 1_025usize };
  let sparse_budget = || {
    if cfg!(miri) {
      CoercionBudget::with_work_limit(1_024)
    } else {
      CoercionBudget::new()
    }
  };
  let mut sdl = String::from("input Wide {\n");
  for i in 0..fields {
    sdl.push_str(&std::format!("  f{i}: Int\n"));
  }
  sdl.push_str("}\ntype Query { ok(xs: [Wide]): Int }\n");
  let schema = build_schema(&sdl);

  // `count` empty objects against a `fields`-field all-optional input object would exceed the work
  // limit if coercion scanned every declared field per object.
  let empties = vec!["{}"; count].join(", ");
  let json = std::format!(r#"{{"xs":[{empties}]}}"#);
  let doc = parse_doc("query ($xs: [Wide]) { ok(xs: $xs) }");
  let op = get_operation(&doc, None).unwrap();
  let tape = read_json(&json, DEFAULT_MAX_DEPTH).unwrap();
  let mut build = TestBuild::new();
  let vars =
    coerce_variable_values_with_budget(&schema, op, &tape.root(), &mut build, sparse_budget())
      .expect("sparse empty objects must succeed under work limit");
  assert_eq!(
    vars.get("xs"),
    Some(&TestVal::List(vec![TestVal::Obj(vec![]); count]))
  );

  // Same check through literal coercion, plus reverse-order sparse fields preserve declaration order.
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let ok_def = schema.field(query_id, schema.sym(b"ok").unwrap()).unwrap();
  let xs_arg = schema
    .input(ok_def.args(), schema.sym(b"xs").unwrap())
    .unwrap();
  let last = fields - 1;
  let lit_doc_src = std::format!("{{ ok(xs: [{empties}, {{ f{last}: 2, f0: 1 }}]) }}");
  let lit_doc = parse_doc(&lit_doc_src);
  let lit_op = get_operation(&lit_doc, None).unwrap();
  let Selection::Field(ok_f) = &lit_op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let lit_val = ok_f.arguments().unwrap().arguments()[0].value();
  let empty = Coerced::<TestVal>::new();
  let coerced = coerce_literal_with_budget(
    &schema,
    xs_arg.ty(),
    lit_val,
    &empty,
    &mut build,
    sparse_budget(),
  )
  .expect("sparse literal objects must succeed under work limit");
  let mut expected = vec![TestVal::Obj(vec![]); count];
  expected.push(TestVal::Obj(vec![
    ("f0".into(), TestVal::Int(1)),
    (std::format!("f{last}"), TestVal::Int(2)),
  ]));
  assert_eq!(coerced, TestVal::List(expected));
}

#[test]
fn sparse_input_object_merge_order_defaults_required_and_absent_vars() {
  // `Seed` interns the names in reverse of `Mix`'s declaration order so symbol order != rank order.
  let schema = build_schema(
    r#"
    type Seed { c_opt: Int b_def: Int y_opt: Int a_req: Int m_null_def: Int z_opt: Int }
    input Mix {
      z_opt: Int
      m_null_def: Int = null
      a_req: Int!
      y_opt: String
      b_def: Int = 42
      c_opt: Boolean
    }
    input Choice @oneOf {
      z: Int
      a: String
    }
    type Query {
      go(m: Mix, c: Choice): Int
    }
  "#,
  );

  let expected_merged = TestVal::Obj(vec![
    ("z_opt".into(), TestVal::Int(1)),
    ("m_null_def".into(), TestVal::Null),
    ("a_req".into(), TestVal::Int(7)),
    ("b_def".into(), TestVal::Int(42)),
    ("c_opt".into(), TestVal::Bool(true)),
  ]);

  // JSON variable path: reverse-order supplied fields merge with defaults in declaration order.
  let var_doc = parse_doc("query ($m: Mix) { go(m: $m) }");
  let var_op = get_operation(&var_doc, None).unwrap();
  let mut build = TestBuild::new();
  let tape = read_json(
    r#"{"m":{"c_opt":true,"a_req":7,"z_opt":1}}"#,
    DEFAULT_MAX_DEPTH,
  )
  .unwrap();
  let vars = coerce_variable_values(&schema, var_op, &tape.root(), &mut build).unwrap();
  assert_eq!(vars.get("m"), Some(&expected_merged));

  // Request-input path: duplicate field and missing required field still fail.
  // (`read_json` rejects duplicate JSON keys at read time, so pass a custom `Input` directly.)
  #[derive(Clone)]
  enum DupInput<'a> {
    Obj(&'a [(&'a str, DupInput<'a>)]),
    Num(&'a str),
  }

  impl Input for DupInput<'_> {
    fn kind(&self) -> InputKind {
      match self {
        Self::Obj(_) => InputKind::Object,
        Self::Num(_) => InputKind::Number,
      }
    }
    fn as_bool(&self) -> Option<bool> {
      None
    }
    fn as_number(&self) -> Option<&str> {
      match self {
        Self::Num(n) => Some(n),
        Self::Obj(_) => None,
      }
    }
    fn as_str(&self) -> Option<&str> {
      None
    }
    fn elements(&self) -> Option<impl Iterator<Item = Self> + '_> {
      None::<core::iter::Empty<Self>>
    }
    fn members(&self) -> Option<impl Iterator<Item = (&str, Self)> + '_> {
      match self {
        Self::Obj(entries) => Some(entries.iter().map(|(k, v)| (*k, v.clone()))),
        Self::Num(_) => None,
      }
    }
  }

  let dup_inner = [("a_req", DupInput::Num("1")), ("a_req", DupInput::Num("2"))];
  let dup_root = [("m", DupInput::Obj(&dup_inner))];
  let dup_input = DupInput::Obj(&dup_root);
  let dup_err = coerce_variable_values(&schema, var_op, &dup_input, &mut build).unwrap_err();
  assert!(
    dup_err
      .errors()
      .iter()
      .any(|e| e.message().contains("Duplicate"))
  );

  let missing_req_tape = read_json(r#"{"m":{"z_opt":1}}"#, DEFAULT_MAX_DEPTH).unwrap();
  let missing_err =
    coerce_variable_values(&schema, var_op, &missing_req_tape.root(), &mut build).unwrap_err();
  assert!(
    missing_err
      .errors()
      .iter()
      .any(|e| e.message().contains("required type"))
  );

  // Literal path: same merge order, duplicate check, absent-variable default/required/@oneOf.
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let go_def = schema.field(query_id, schema.sym(b"go").unwrap()).unwrap();
  let m_arg = schema
    .input(go_def.args(), schema.sym(b"m").unwrap())
    .unwrap();
  let c_arg = schema
    .input(go_def.args(), schema.sym(b"c").unwrap())
    .unwrap();
  let empty = Coerced::<TestVal>::new();

  let lit_doc = parse_doc("{ go(m: { c_opt: true, a_req: 7, z_opt: 1 }) }");
  let lit_op = get_operation(&lit_doc, None).unwrap();
  let Selection::Field(go_f) = &lit_op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let lit_merged = coerce_literal(
    &schema,
    m_arg.ty(),
    go_f.arguments().unwrap().arguments()[0].value(),
    &empty,
    &mut build,
  )
  .unwrap();
  assert_eq!(lit_merged, expected_merged);

  let dup_lit_doc = parse_doc("{ go(m: { a_req: 1, a_req: 2 }) }");
  let dup_lit_op = get_operation(&dup_lit_doc, None).unwrap();
  let Selection::Field(dup_f) = &dup_lit_op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let dup_lit_err = coerce_literal(
    &schema,
    m_arg.ty(),
    dup_f.arguments().unwrap().arguments()[0].value(),
    &empty,
    &mut build,
  )
  .unwrap_err();
  assert!(dup_lit_err.message().contains("Duplicate"));

  let absent_doc = parse_doc(
    "query ($missing: Int) { go(m: { a_req: 7, b_def: $missing, z_opt: $missing }, c: { z: $missing }) }",
  );
  let absent_op = get_operation(&absent_doc, None).unwrap();
  let Selection::Field(absent_f) = &absent_op.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let absent_args = absent_f.arguments().unwrap().arguments();
  let absent_m = coerce_literal(
    &schema,
    m_arg.ty(),
    absent_args[0].value(),
    &empty,
    &mut build,
  )
  .unwrap();
  assert_eq!(
    absent_m,
    TestVal::Obj(vec![
      ("m_null_def".into(), TestVal::Null),
      ("a_req".into(), TestVal::Int(7)),
      ("b_def".into(), TestVal::Int(42)),
    ])
  );
  let absent_one_of = coerce_literal(
    &schema,
    c_arg.ty(),
    absent_args[1].value(),
    &empty,
    &mut build,
  )
  .unwrap_err();
  assert!(absent_one_of.message().contains("OneOf"));

  let missing_req_lit = parse_doc("query ($missing: Int) { go(m: { a_req: $missing }) }");
  let missing_req_op = get_operation(&missing_req_lit, None).unwrap();
  let Selection::Field(mr_f) = &missing_req_op
    .unwrap_named_ref()
    .selection_set()
    .selections()[0]
  else {
    unreachable!();
  };
  let mr_err = coerce_literal(
    &schema,
    m_arg.ty(),
    mr_f.arguments().unwrap().arguments()[0].value(),
    &empty,
    &mut build,
  )
  .unwrap_err();
  assert!(mr_err.message().contains("required type"));
}

#[test]
fn one_of_literal_checks_written_cardinality_before_variable_substitution() {
  let schema = build_schema(
    r#"
    input Choice @oneOf {
      a: Int
      b: Int
    }
    type Query {
      pick(c: Choice): Int
    }
  "#,
  );
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let pick_def = schema
    .field(query_id, schema.sym(b"pick").unwrap())
    .unwrap();
  let c_arg = schema
    .input(pick_def.args(), schema.sym(b"c").unwrap())
    .unwrap();
  let empty = Coerced::<TestVal>::new();
  let mut build = TestBuild::new();

  // Both field orders with an absent variable alongside a concrete field must be rejected.
  for query in [
    "query ($missing: Int) { pick(c: { a: $missing, b: 1 }) }",
    "query ($missing: Int) { pick(c: { b: 1, a: $missing }) }",
    "query ($x: Int, $y: Int) { pick(c: { a: $x, b: $y }) }",
    "query { pick(c: {}) }",
    "query ($missing: Int) { pick(c: { a: $missing }) }",
  ] {
    let doc = parse_doc(query);
    let op = get_operation(&doc, None).unwrap();
    let Selection::Field(f) = &op.unwrap_named_ref().selection_set().selections()[0] else {
      unreachable!();
    };
    let err = coerce_literal(
      &schema,
      c_arg.ty(),
      f.arguments().unwrap().arguments()[0].value(),
      &empty,
      &mut build,
    )
    .expect_err("invalid @oneOf literal must fail");
    assert!(
      err.message().contains("OneOf"),
      "{query}: unexpected error: {err}"
    );
  }

  // Sole variable present and null must still fail; sole variable present and non-null succeeds.
  let sole_doc = parse_doc("query ($v: Int) { pick(c: { a: $v }) }");
  let sole_op = get_operation(&sole_doc, None).unwrap();
  let Selection::Field(sole_f) = &sole_op.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let sole_lit = sole_f.arguments().unwrap().arguments()[0].value();

  let null_tape = read_json(r#"{"v":null}"#, DEFAULT_MAX_DEPTH).unwrap();
  let null_vars = coerce_variable_values(&schema, sole_op, &null_tape.root(), &mut build).unwrap();
  let null_err = coerce_literal(&schema, c_arg.ty(), sole_lit, &null_vars, &mut build).unwrap_err();
  assert!(null_err.message().contains("OneOf"));

  let ok_tape = read_json(r#"{"v":9}"#, DEFAULT_MAX_DEPTH).unwrap();
  let ok_vars = coerce_variable_values(&schema, sole_op, &ok_tape.root(), &mut build).unwrap();
  assert_eq!(
    coerce_literal(&schema, c_arg.ty(), sole_lit, &ok_vars, &mut build).unwrap(),
    TestVal::Obj(vec![("a".into(), TestVal::Int(9))])
  );
}

#[test]
fn coerce_literal_rejects_output_only_types_before_shortcuts() {
  let schema = build_schema(
    r#"
    interface Node { id: ID! }
    type Item implements Node { id: ID! }
    union Any = Item
    type Query {
      item: Item
      node: Node
      any: Any
      items: [Item]
      nodes: [Node]
      anys: [Any]
      probe(x: Int, xs: [Int]): Int
    }
  "#,
  );
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let output_types: Vec<_> = ["item", "node", "any", "items", "nodes", "anys"]
    .into_iter()
    .map(|name| {
      schema
        .field(query_id, schema.sym(name.as_bytes()).unwrap())
        .unwrap()
        .ty()
    })
    .collect();

  let var_doc = parse_doc("query ($v: Int) { probe(x: $v) }");
  let var_op = get_operation(&var_doc, None).unwrap();
  let mut build = TestBuild::new();
  let tape = read_json(r#"{"v":1}"#, DEFAULT_MAX_DEPTH).unwrap();
  let vars_with_v = coerce_variable_values(&schema, var_op, &tape.root(), &mut build).unwrap();
  let empty = Coerced::<TestVal>::new();

  let lit_doc = parse_doc("query ($v: Int, $missing: Int) { probe(x: null, xs: []) }");
  let lit_op = get_operation(&lit_doc, None).unwrap();
  let Selection::Field(probe_f) = &lit_op.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let lit_args = probe_f.arguments().unwrap().arguments();
  let null_lit = lit_args[0].value();
  let empty_list_lit = lit_args[1].value();

  let var_lit_doc = parse_doc("query ($v: Int, $missing: Int) { probe(x: $v, xs: $missing) }");
  let var_lit_op = get_operation(&var_lit_doc, None).unwrap();
  let Selection::Field(var_f) = &var_lit_op.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let var_args = var_f.arguments().unwrap().arguments();
  let present_var_lit = var_args[0].value();
  let absent_var_lit = var_args[1].value();

  struct PanicBuild;

  impl Build for PanicBuild {
    type Value = TestVal;
    fn null(&mut self) -> Self::Value {
      panic!("builder must not be invoked for output-only target type")
    }
    fn int(&mut self, _: i32) -> Self::Value {
      panic!("builder must not be invoked for output-only target type")
    }
    fn float(&mut self, _: f64) -> Self::Value {
      panic!("builder must not be invoked for output-only target type")
    }
    fn string(&mut self, _: &str) -> Self::Value {
      panic!("builder must not be invoked for output-only target type")
    }
    fn boolean(&mut self, _: bool) -> Self::Value {
      panic!("builder must not be invoked for output-only target type")
    }
    fn enum_value(&mut self, _: &str) -> Self::Value {
      panic!("builder must not be invoked for output-only target type")
    }
    fn list(&mut self, _: Vec<Self::Value>) -> Self::Value {
      panic!("builder must not be invoked for output-only target type")
    }
    fn object(&mut self, _: Vec<(&str, Self::Value)>) -> Self::Value {
      panic!("builder must not be invoked for output-only target type")
    }
    fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<Self::Value, Refusal> {
      panic!("builder must not be invoked for output-only target type")
    }
    fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<Self::Value, Refusal> {
      panic!("builder must not be invoked for output-only target type")
    }
  }

  let mut panic_build = PanicBuild;
  for ty in output_types {
    for (lit, vars) in [
      (null_lit, &empty),
      (empty_list_lit, &empty),
      (present_var_lit, &vars_with_v),
      (absent_var_lit, &empty),
    ] {
      let err = coerce_literal(&schema, ty, lit, vars, &mut panic_build)
        .expect_err("output-only target type must be rejected before shortcuts");
      assert!(
        err.message().contains("not a valid GraphQL input type"),
        "unexpected error: {err}"
      );
    }
  }
}

#[test]
fn variable_substitution_rejects_incompatible_input_types_and_preserves_valid_defaults() {
  let schema = build_schema(
    r#"
    input Pair { a: Int b: Int }
    input Choice @oneOf { a: Int b: Int }
    input Wrap { choice: Choice nums: [Int!] req: Int! = 5 }
    type Query {
      go(choice: Choice, nums: [Int!], req: Int!, wrap: Wrap): Int
    }
  "#,
  );
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let go_def = schema.field(query_id, schema.sym(b"go").unwrap()).unwrap();
  let choice_arg = schema
    .input(go_def.args(), schema.sym(b"choice").unwrap())
    .unwrap();
  let nums_arg = schema
    .input(go_def.args(), schema.sym(b"nums").unwrap())
    .unwrap();
  let req_arg = schema
    .input(go_def.args(), schema.sym(b"req").unwrap())
    .unwrap();
  let wrap_arg = schema
    .input(go_def.args(), schema.sym(b"wrap").unwrap())
    .unwrap();

  let mut build = TestBuild::new();
  let var_doc = parse_doc("query ($p: Pair, $ns: [Int], $x: Int = 7, $y: Int) { go }");
  let var_op = get_operation(&var_doc, None).unwrap();
  let tape = read_json(
    r#"{"p":{"a":1,"b":2},"ns":[1,null],"y":9}"#,
    DEFAULT_MAX_DEPTH,
  )
  .unwrap();
  let vars = coerce_variable_values(&schema, var_op, &tape.root(), &mut build).unwrap();

  // Direct substitution: Pair -> Choice (@oneOf) and [Int] -> [Int!] must be rejected.
  let bad_direct_doc = parse_doc("query ($p: Pair, $ns: [Int]) { go(choice: $p, nums: $ns) }");
  let bad_direct_op = get_operation(&bad_direct_doc, None).unwrap();
  let Selection::Field(bd_f) = &bad_direct_op
    .unwrap_named_ref()
    .selection_set()
    .selections()[0]
  else {
    unreachable!();
  };
  let bd_args = bd_f.arguments().unwrap().arguments();
  let pair_err = coerce_literal(
    &schema,
    choice_arg.ty(),
    bd_args[0].value(),
    &vars,
    &mut build,
  )
  .unwrap_err();
  assert!(
    pair_err.message().contains("cannot be used where type"),
    "unexpected error: {pair_err}"
  );
  let list_err = coerce_literal(
    &schema,
    nums_arg.ty(),
    bd_args[1].value(),
    &vars,
    &mut build,
  )
  .unwrap_err();
  assert!(
    list_err.message().contains("cannot be used where type"),
    "unexpected error: {list_err}"
  );

  // Input-object field substitution enforces the exact same compatibility check.
  for bad_q in [
    "query ($p: Pair) { go(wrap: { choice: $p }) }",
    "query ($ns: [Int]) { go(wrap: { nums: $ns }) }",
  ] {
    let doc = parse_doc(bad_q);
    let op = get_operation(&doc, None).unwrap();
    let Selection::Field(f) = &op.unwrap_named_ref().selection_set().selections()[0] else {
      unreachable!();
    };
    let err = coerce_literal(
      &schema,
      wrap_arg.ty(),
      f.arguments().unwrap().arguments()[0].value(),
      &vars,
      &mut build,
    )
    .unwrap_err();
    assert!(
      err.message().contains("cannot be used where type"),
      "{bad_q}: unexpected error: {err}"
    );
  }

  // Valid nullability/default exceptions continue to work:
  // `$x: Int = 7` at `Int!` and `$y: Int` (provided 9) at `Wrap.req: Int! = 5`.
  let ok_doc = parse_doc("query ($x: Int = 7, $y: Int) { go(req: $x, wrap: { req: $y }) }");
  let ok_op = get_operation(&ok_doc, None).unwrap();
  let Selection::Field(ok_f) = &ok_op.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let ok_args = ok_f.arguments().unwrap().arguments();
  assert_eq!(
    coerce_literal(&schema, req_arg.ty(), ok_args[0].value(), &vars, &mut build).unwrap(),
    TestVal::Int(7)
  );
  assert_eq!(
    coerce_literal(
      &schema,
      wrap_arg.ty(),
      ok_args[1].value(),
      &vars,
      &mut build
    )
    .unwrap(),
    TestVal::Obj(vec![("req".into(), TestVal::Int(9))])
  );
}

#[test]
fn repeated_long_variable_type_and_var_names_hit_byte_budget() {
  let name_pad = if cfg!(miri) { 255 } else { 65_535 };
  let count = if cfg!(miri) { 20 } else { 70 };
  let big_type = std::format!("T{}", "a".repeat(name_pad));
  let sdl = std::format!("scalar {big_type}\ntype Query {{ ok: Int }}\n");
  let schema = build_schema(&sdl);
  let mut build = TestBuild::new();
  let empty_json = read_json("{}", DEFAULT_MAX_DEPTH).unwrap();

  // Repeated variable definitions referencing a long type name must exhaust the coercion byte
  // budget rather than hashing unbounded type-name bytes.
  let defs_big_type = (0..count)
    .map(|i| std::format!("$v{i}: {big_type}"))
    .collect::<Vec<_>>()
    .join(", ");
  let doc_type_src = std::format!("query ({defs_big_type}) {{ ok }}");
  let doc_type = parse_doc(&doc_type_src);
  let op_type = get_operation(&doc_type, None).unwrap();
  let err_type = coerce_variable_values_with_budget(
    &schema,
    op_type,
    &empty_json.root(),
    &mut build,
    byte_budget(),
  )
  .expect_err("repeated long variable type names must hit byte budget");
  assert!(
    err_type.errors()[0].message().contains("byte budget"),
    "unexpected error: {}",
    err_type.errors()[0]
  );

  // Repeated variable definitions with long variable names also hit the byte budget before scanning.
  let big_var = "v".repeat(name_pad);
  let defs_big_var = (0..count)
    .map(|i| std::format!("${big_var}{i}: Int"))
    .collect::<Vec<_>>()
    .join(", ");
  let doc_var_src = std::format!("query ({defs_big_var}) {{ ok }}");
  let doc_var = parse_doc(&doc_var_src);
  let op_var = get_operation(&doc_var, None).unwrap();
  let err_var = coerce_variable_values_with_budget(
    &schema,
    op_var,
    &empty_json.root(),
    &mut build,
    byte_budget(),
  )
  .expect_err("repeated long variable names must hit byte budget");
  assert!(
    err_var.errors()[0].message().contains("byte budget"),
    "unexpected error: {}",
    err_var.errors()[0]
  );
}

#[test]
fn blank_block_string_literals_meter_raw_source_bytes_before_scanning() {
  let space_len = if cfg!(miri) { 256 } else { 65_536 };
  let count = if cfg!(miri) { 20 } else { 70 };
  let schema = build_schema(
    "scalar JSON\n\
     type Query { f(xs: [String], ids: [ID], js: [JSON]): String }",
  );
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let xs_arg = schema
    .input(f_def.args(), schema.sym(b"xs").unwrap())
    .unwrap();
  let ids_arg = schema
    .input(f_def.args(), schema.sym(b"ids").unwrap())
    .unwrap();
  let js_arg = schema
    .input(f_def.args(), schema.sym(b"js").unwrap())
    .unwrap();

  // An all-space block string cooks to "" (0 bytes), but its raw spelling includes every space and
  // delimiter; repeating it past the coercion byte budget must fail across String, ID, and custom
  // scalar targets.
  let spaces = " ".repeat(space_len);
  let one_blank = std::format!("\"\"\"{spaces}\"\"\"");
  let list = vec![one_blank.as_str(); count].join(", ");
  let doc_src = std::format!("{{ f(xs: [{list}]) }}");
  let doc = parse_doc(&doc_src);
  let op = get_operation(&doc, None).unwrap();
  let Selection::Field(f) = &op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let lit = f.arguments().unwrap().arguments()[0].value();
  let first = lit.elements().unwrap().next().unwrap();
  assert_eq!(first.raw_source_len(), Some(space_len + 6));
  assert_eq!(first.str_len(), Some(0));

  let empty = Coerced::<TestVal>::new();
  let mut build = TestBuild::new();
  for (label, ty) in [
    ("String", xs_arg.ty()),
    ("ID", ids_arg.ty()),
    ("JSON", js_arg.ty()),
  ] {
    let err = coerce_literal_with_budget(&schema, ty, lit, &empty, &mut build, byte_budget())
      .expect_err("repeated blank block strings must hit byte budget");
    assert!(
      err.message().contains("byte budget"),
      "{label}: unexpected error: {err}"
    );
  }
}

#[test]
fn ast_object_keys_meter_raw_bytes_and_reject_invalid_utf8_before_decoding() {
  use morandi_parser::{
    graphql::ast::{
      ConstInputValue, ConstList, ConstObject, ConstObjectField, InputValue, List, Name, Nested,
      Object, ObjectField,
    },
    lexer::tokora::SimpleSpan,
  };

  let schema = build_schema(
    "scalar JSON\n\
     input Box { a: Int }\n\
     type Query { f(b: Box, j: JSON): Int }",
  );
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let b_arg = schema
    .input(f_def.args(), schema.sym(b"b").unwrap())
    .unwrap();
  let j_arg = schema
    .input(f_def.args(), schema.sym(b"j").unwrap())
    .unwrap();

  let empty = Coerced::<TestVal>::new();
  let mut build = TestBuild::new();
  let span = SimpleSpan::default();

  // 1. Oversized raw key on both InputValue and ConstInputValue hits byte budget before UTF-8
  // decoding in both input-object and custom-scalar coercion.
  let huge_key = vec![b'a'; TEST_BYTE_BUDGET + 16];
  let huge_iv = InputValue::Object(Object::new(
    span,
    Nested::new(vec![ObjectField::new(
      span,
      Name::new(span, huge_key.as_slice()),
      InputValue::List(List::new(span, Nested::new(vec![]))),
    )]),
  ));
  let huge_civ = ConstInputValue::Object(ConstObject::new(
    span,
    Nested::new(vec![ConstObjectField::new(
      span,
      Name::new(span, huge_key.as_slice()),
      ConstInputValue::List(ConstList::new(span, Nested::new(vec![]))),
    )]),
  ));
  for (label, ty) in [("Box", b_arg.ty()), ("JSON", j_arg.ty())] {
    let err_iv =
      coerce_literal_with_budget(&schema, ty, &huge_iv, &empty, &mut build, byte_budget())
        .expect_err("oversized AST object key must hit byte budget");
    assert!(
      err_iv.message().contains("byte budget"),
      "{label} InputValue: unexpected error: {err_iv}"
    );
    let err_civ =
      coerce_literal_with_budget(&schema, ty, &huge_civ, &empty, &mut build, byte_budget())
        .expect_err("oversized ConstInputValue object key must hit byte budget");
    assert!(
      err_civ.message().contains("byte budget"),
      "{label} ConstInputValue: unexpected error: {err_civ}"
    );
  }

  // 2. Byte-backed AST key containing invalid UTF-8 is charged and explicitly rejected on both
  // InputObject and custom-scalar object traversals, for both InputValue and ConstInputValue.
  let bad_len = if cfg!(miri) { 128 } else { 1_024 };
  let mut bad_utf8_key = vec![b'a'; bad_len];
  bad_utf8_key.push(0xFF);
  let bad_iv = InputValue::Object(Object::new(
    span,
    Nested::new(vec![ObjectField::new(
      span,
      Name::new(span, bad_utf8_key.as_slice()),
      InputValue::List(List::new(span, Nested::new(vec![]))),
    )]),
  ));
  let bad_civ = ConstInputValue::Object(ConstObject::new(
    span,
    Nested::new(vec![ConstObjectField::new(
      span,
      Name::new(span, bad_utf8_key.as_slice()),
      ConstInputValue::List(ConstList::new(span, Nested::new(vec![]))),
    )]),
  ));
  for (label, ty) in [("Box", b_arg.ty()), ("JSON", j_arg.ty())] {
    let err_iv = coerce_literal(&schema, ty, &bad_iv, &empty, &mut build)
      .expect_err("invalid UTF-8 InputValue object key must be rejected");
    assert!(
      err_iv.message().contains("Invalid UTF-8"),
      "{label} InputValue: unexpected error: {err_iv}"
    );
    let err_civ = coerce_literal(&schema, ty, &bad_civ, &empty, &mut build)
      .expect_err("invalid UTF-8 ConstInputValue object key must be rejected");
    assert!(
      err_civ.message().contains("Invalid UTF-8"),
      "{label} ConstInputValue: unexpected error: {err_civ}"
    );
  }
}

#[test]
fn blank_block_string_variable_default_clones_charge_zero_retained_bytes() {
  let schema = build_schema(
    "input Box { s: String id: ID }\n\
     type Query { f(xs: [String], ids: [ID], bs: [Box]): Int }",
  );
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let xs_arg = schema
    .input(f_def.args(), schema.sym(b"xs").unwrap())
    .unwrap();
  let ids_arg = schema
    .input(f_def.args(), schema.sym(b"ids").unwrap())
    .unwrap();
  let bs_arg = schema
    .input(f_def.args(), schema.sym(b"bs").unwrap())
    .unwrap();

  let len = if cfg!(miri) { 256 } else { 65_536 };
  let clones = if cfg!(miri) { 20 } else { 100 };
  let spaces = " ".repeat(len);
  let refs = vec!["$v"; clones].join(", ");
  let empty_json = read_json("{}", DEFAULT_MAX_DEPTH).unwrap();
  let mut build = TestBuild::new();

  // Repeated substitutions of a String variable whose default is an all-space block string succeed
  // because the retained cooked value is "" (0 payload bytes), matching JSON "".
  let doc_s_src = std::format!("query ($v: String = \"\"\"{spaces}\"\"\") {{ f(xs: [{refs}]) }}");
  let doc_s = parse_doc(&doc_s_src);
  let op_s = get_operation(&doc_s, None).unwrap();
  let vars_s = coerce_variable_values(&schema, op_s, &empty_json.root(), &mut build).unwrap();
  let Selection::Field(fs) = &op_s.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let coerced_s = coerce_literal_with_budget(
    &schema,
    xs_arg.ty(),
    fs.arguments().unwrap().arguments()[0].value(),
    &vars_s,
    &mut build,
    byte_budget(),
  )
  .expect("clones of blank block-string String default must succeed");
  assert_eq!(
    coerced_s,
    TestVal::List(vec![TestVal::Str(String::new()); clones])
  );

  // Same for ID defaults.
  let doc_id_src = std::format!("query ($v: ID = \"\"\"{spaces}\"\"\") {{ f(ids: [{refs}]) }}");
  let doc_id = parse_doc(&doc_id_src);
  let op_id = get_operation(&doc_id, None).unwrap();
  let vars_id = coerce_variable_values(&schema, op_id, &empty_json.root(), &mut build).unwrap();
  let Selection::Field(fid) = &op_id.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let coerced_id = coerce_literal_with_budget(
    &schema,
    ids_arg.ty(),
    fid.arguments().unwrap().arguments()[0].value(),
    &vars_id,
    &mut build,
    byte_budget(),
  )
  .expect("clones of blank block-string ID default must succeed");
  assert_eq!(
    coerced_id,
    TestVal::List(vec![TestVal::Str(String::new()); clones])
  );

  // Same when nested inside an input object variable default.
  let doc_box_src = std::format!(
    "query ($v: Box = {{ s: \"\"\"{spaces}\"\"\", id: \"\"\"{spaces}\"\"\" }}) {{ f(bs: [{refs}]) }}"
  );
  let doc_box = parse_doc(&doc_box_src);
  let op_box = get_operation(&doc_box, None).unwrap();
  let vars_box = coerce_variable_values(&schema, op_box, &empty_json.root(), &mut build).unwrap();
  let Selection::Field(fbox) = &op_box.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let coerced_box = coerce_literal_with_budget(
    &schema,
    bs_arg.ty(),
    fbox.arguments().unwrap().arguments()[0].value(),
    &vars_box,
    &mut build,
    byte_budget(),
  )
  .expect("clones of input-object default with blank block strings must succeed");
  assert_eq!(
    coerced_box,
    TestVal::List(vec![
      TestVal::Obj(vec![
        ("s".into(), TestVal::Str(String::new())),
        ("id".into(), TestVal::Str(String::new())),
      ]);
      clones
    ])
  );

  // Contrast: a non-blank block string default retains its cooked bytes and still hits the byte
  // budget when cloned repeatedly.
  let big = "a".repeat(len);
  let doc_big_src =
    std::format!("query ($v: String = \"\"\"\n  {big}\n\"\"\") {{ f(xs: [{refs}]) }}");
  let doc_big = parse_doc(&doc_big_src);
  let op_big = get_operation(&doc_big, None).unwrap();
  let vars_big = coerce_variable_values(&schema, op_big, &empty_json.root(), &mut build).unwrap();
  let Selection::Field(fbig) = &op_big.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let err_big = coerce_literal_with_budget(
    &schema,
    xs_arg.ty(),
    fbig.arguments().unwrap().arguments()[0].value(),
    &vars_big,
    &mut build,
    byte_budget(),
  )
  .expect_err("repeated clones of non-blank block-string default must hit byte budget");
  assert!(
    err_big.message().contains("byte budget"),
    "unexpected error: {err_big}"
  );
}

#[test]
fn custom_scalar_literal_variables_are_budgeted() {
  let schema = build_schema(
    r#"
    scalar JSON
    input Deep { next: Deep leaf: Int }
    type Query {
      one(j: JSON): String
      many(j: [JSON]): String
    }
    "#,
  );
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let one_arg = schema
    .input(
      schema
        .field(query_id, schema.sym(b"one").unwrap())
        .unwrap()
        .args(),
      schema.sym(b"j").unwrap(),
    )
    .unwrap();
  let many_arg = schema
    .input(
      schema
        .field(query_id, schema.sym(b"many").unwrap())
        .unwrap()
        .args(),
      schema.sym(b"j").unwrap(),
    )
    .unwrap();

  struct CountingBuild<'a> {
    vars: &'a Coerced<TestVal>,
    custom_literal_calls: usize,
    resolved_refs: usize,
  }

  impl CountingBuild<'_> {
    fn walk(&mut self, literal: &impl Literal) {
      match literal.kind() {
        LiteralKind::Variable => {
          if let Some(name) = literal.as_variable()
            && self.vars.get(name).is_some()
          {
            self.resolved_refs += 1;
          }
        }
        LiteralKind::List => {
          if let Some(elements) = literal.elements() {
            for elem in elements {
              self.walk(&elem);
            }
          }
        }
        LiteralKind::Object => {
          if let Some(fields) = literal.fields() {
            for (_, val) in fields {
              self.walk(&val);
            }
          }
        }
        _ => {}
      }
    }
  }

  impl Build for CountingBuild<'_> {
    type Value = TestVal;
    fn null(&mut self) -> TestVal {
      TestVal::Null
    }
    fn int(&mut self, v: i32) -> TestVal {
      TestVal::Int(v)
    }
    fn float(&mut self, v: f64) -> TestVal {
      TestVal::Float(v)
    }
    fn string(&mut self, v: &str) -> TestVal {
      TestVal::Str(v.to_string())
    }
    fn boolean(&mut self, v: bool) -> TestVal {
      TestVal::Bool(v)
    }
    fn enum_value(&mut self, name: &str) -> TestVal {
      TestVal::Enum(name.to_string())
    }
    fn list(&mut self, items: Vec<TestVal>) -> TestVal {
      TestVal::List(items)
    }
    fn object(&mut self, fields: Vec<(&str, TestVal)>) -> TestVal {
      TestVal::Obj(
        fields
          .into_iter()
          .map(|(k, v)| (k.to_string(), v))
          .collect(),
      )
    }
    fn custom_scalar(&mut self, name: &str, _: &impl Input) -> Result<TestVal, Refusal> {
      Ok(TestVal::Custom(name.to_string()))
    }
    fn custom_scalar_literal(
      &mut self,
      name: &str,
      literal: &impl Literal,
    ) -> Result<TestVal, Refusal> {
      self.custom_literal_calls += 1;
      self.walk(literal);
      Ok(TestVal::Custom(name.to_string()))
    }
  }

  // A quarter-budget `$b: JSON` variable referenced 3 times passes at both `[JSON]` and `JSON`,
  // and 4 or more references are refused by the byte budget before invoking the builder.
  let quarter_len = TEST_BYTE_BUDGET / 4;
  let mut vars_json = String::from(r#"{"b":""#);
  vars_json.extend(core::iter::repeat_n('x', quarter_len));
  vars_json.push_str(r#""}"#);
  let tape = read_json(&vars_json, DEFAULT_MAX_DEPTH).unwrap();

  let ref_counts: &[usize] = if cfg!(miri) {
    &[3, 4]
  } else {
    &[3, 4, 5, 1_000]
  };
  for &refs in ref_counts {
    let list = vec!["$b"; refs].join(", ");
    for (field, arg_ty) in [("many", many_arg.ty()), ("one", one_arg.ty())] {
      let src = std::format!("query ($b: JSON) {{ {field}(j: [{list}]) }}");
      let doc = parse_doc(&src);
      let op = get_operation(&doc, None).unwrap();
      let mut plain = TestBuild::new();
      let vars = coerce_variable_values(&schema, op, &tape.root(), &mut plain).unwrap();
      let Selection::Field(f) = &op.unwrap_named_ref().selection_set().selections()[0] else {
        unreachable!();
      };
      let lit = f.arguments().unwrap().arguments()[0].value();

      let mut build = CountingBuild {
        vars: &vars,
        custom_literal_calls: 0,
        resolved_refs: 0,
      };
      let result =
        coerce_literal_with_budget(&schema, arg_ty, lit, &vars, &mut build, byte_budget());
      if refs == 3 {
        assert!(
          result.is_ok(),
          "{field} with 3 refs must succeed: {result:?}"
        );
        if field == "one" {
          assert_eq!(build.custom_literal_calls, 1);
          assert_eq!(build.resolved_refs, 3);
        }
      } else {
        let err =
          result.expect_err("4+ references to a quarter-budget variable must exceed byte budget");
        assert!(
          err.message().contains("byte budget"),
          "{field} refs={refs} unexpected error: {err}"
        );
        assert_eq!(
          build.custom_literal_calls, 0,
          "builder must not run after budget failure"
        );
      }
    }
  }

  // Variables nested inside an object literal for a custom scalar (and non-JSON typed variables
  // referenced inside a custom scalar literal) are charged identically.
  let obj_src = "query ($s: String) { one(j: { a: [$s, $s], b: { c: $s, d: $s } }) }";
  let obj_doc = parse_doc(obj_src);
  let obj_op = get_operation(&obj_doc, None).unwrap();
  let mut s_json = String::from(r#"{"s":""#);
  s_json.extend(core::iter::repeat_n('y', quarter_len));
  s_json.push_str(r#""}"#);
  let s_tape = read_json(&s_json, DEFAULT_MAX_DEPTH).unwrap();
  let mut plain = TestBuild::new();
  let s_vars = coerce_variable_values(&schema, obj_op, &s_tape.root(), &mut plain).unwrap();
  let Selection::Field(obj_f) = &obj_op.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let mut obj_build = CountingBuild {
    vars: &s_vars,
    custom_literal_calls: 0,
    resolved_refs: 0,
  };
  let obj_err = coerce_literal_with_budget(
    &schema,
    one_arg.ty(),
    obj_f.arguments().unwrap().arguments()[0].value(),
    &s_vars,
    &mut obj_build,
    byte_budget(),
  )
  .expect_err(
    "4 nested String variable references inside a JSON object literal must exceed byte budget",
  );
  assert!(obj_err.message().contains("byte budget"), "{obj_err}");
  assert_eq!(obj_build.custom_literal_calls, 0);

  // Work budget: a high-work variable referenced inside a custom scalar literal charges its work.
  let null_count = if cfg!(miri) { 64 } else { 4_096 };
  let work_refs = if cfg!(miri) { 40 } else { 260 };
  let nulls = vec!["null"; null_count].join(", ");
  let refs_work = vec!["$h"; work_refs].join(", ");
  let work_src = std::format!("query ($h: JSON) {{ one(j: [{refs_work}]) }}");
  let work_doc = parse_doc(&work_src);
  let work_op = get_operation(&work_doc, None).unwrap();
  let work_json = std::format!(r#"{{"h":[{nulls}]}}"#);
  let work_tape = read_json(&work_json, DEFAULT_MAX_DEPTH).unwrap();
  let work_vars = coerce_variable_values(&schema, work_op, &work_tape.root(), &mut plain).unwrap();
  let Selection::Field(work_f) = &work_op.unwrap_named_ref().selection_set().selections()[0] else {
    unreachable!();
  };
  let mut work_build = CountingBuild {
    vars: &work_vars,
    custom_literal_calls: 0,
    resolved_refs: 0,
  };
  let work_err = coerce_literal_with_budget(
    &schema,
    one_arg.ty(),
    work_f.arguments().unwrap().arguments()[0].value(),
    &work_vars,
    &mut work_build,
    work_budget(),
  )
  .expect_err(
    "repeated references to a large JSON variable inside JSON literal must hit work budget",
  );
  assert!(work_err.message().contains("work budget"), "{work_err}");
  assert_eq!(work_build.custom_literal_calls, 0);

  // Combined depth: a nested variable referenced inside outer lists of a custom scalar literal
  // succeeds at combined depth `TEST_DEPTH_LIMIT` and fails at `TEST_DEPTH_LIMIT + 1`.
  let (var_depth, ok_outer, over_outer) = if cfg!(miri) {
    (5usize, 3usize, 4usize)
  } else {
    (100, 28, 29)
  };
  let mut deep_json = String::from(r#"{"d":"#);
  for _ in 1..var_depth {
    deep_json.push_str(r#"{"next":"#);
  }
  deep_json.push_str(r#"{"leaf":1}"#);
  for _ in 1..var_depth {
    deep_json.push('}');
  }
  deep_json.push('}');
  let deep_tape = read_json(&deep_json, 256).unwrap();

  for (outer_lists, expect_ok) in [(ok_outer, true), (over_outer, false)] {
    let open = "[".repeat(outer_lists);
    let close = "]".repeat(outer_lists);
    let deep_src = std::format!("query ($d: Deep) {{ one(j: {open}$d{close}) }}");
    let deep_doc = parse_doc_with_depth(&deep_src, 64);
    let deep_op = get_operation(&deep_doc, None).unwrap();
    let deep_vars = coerce_variable_values_with_budget(
      &schema,
      deep_op,
      &deep_tape.root(),
      &mut plain,
      depth_budget(),
    )
    .unwrap();
    let Selection::Field(deep_f) = &deep_op.unwrap_named_ref().selection_set().selections()[0]
    else {
      unreachable!();
    };
    let mut deep_build = CountingBuild {
      vars: &deep_vars,
      custom_literal_calls: 0,
      resolved_refs: 0,
    };
    let res = coerce_literal_with_budget(
      &schema,
      one_arg.ty(),
      deep_f.arguments().unwrap().arguments()[0].value(),
      &deep_vars,
      &mut deep_build,
      depth_budget(),
    );
    if expect_ok {
      assert!(
        res.is_ok(),
        "combined depth at limit must succeed inside custom scalar literal: {res:?}"
      );
      assert_eq!(deep_build.custom_literal_calls, 1);
      assert_eq!(deep_build.resolved_refs, 1);
    } else {
      let err = res.expect_err("combined depth past limit inside custom scalar literal must fail");
      assert!(err.message().contains("depth"), "{err}");
      assert_eq!(deep_build.custom_literal_calls, 0);
    }
  }

  // Absent variable inside a custom scalar literal is passed to the builder without false refusal.
  let absent_doc = parse_doc("query ($missing: JSON) { one(j: [$missing, $missing]) }");
  let absent_op = get_operation(&absent_doc, None).unwrap();
  let empty = Coerced::<TestVal>::new();
  let Selection::Field(absent_f) = &absent_op.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let mut absent_build = CountingBuild {
    vars: &empty,
    custom_literal_calls: 0,
    resolved_refs: 0,
  };
  coerce_literal(
    &schema,
    one_arg.ty(),
    absent_f.arguments().unwrap().arguments()[0].value(),
    &empty,
    &mut absent_build,
  )
  .expect("absent variable inside custom scalar literal passes through to builder");
  assert_eq!(absent_build.custom_literal_calls, 1);
  assert_eq!(absent_build.resolved_refs, 0);
}

#[test]
fn public_coercion_limits_and_1mib_body_inputs() {
  assert_eq!(MAX_COERCION_DEPTH, 128);
  assert_eq!(MAX_COERCION_WORK, 1_048_576);
  assert_eq!(MAX_COERCION_BYTES, 4 * 1024 * 1024);

  if cfg!(miri) {
    return;
  }

  let schema = build_schema(
    r#"
    input Row { a: Int b: Int c: Int }
    type Query { a: String }
    "#,
  );

  // 65,534 and 100,000 integers in a list succeed under MAX_COERCION_WORK.
  let doc_ids = parse_doc("query ($ids: [Int!]) { a }");
  let op_ids = get_operation(&doc_ids, None).unwrap();
  for n in [65_534usize, 100_000] {
    let mut vars = String::with_capacity(n * 2 + 16);
    vars.push_str(r#"{"ids":["#);
    for i in 0..n {
      if i > 0 {
        vars.push(',');
      }
      vars.push('0');
    }
    vars.push_str("]}");
    let tape = read_json(&vars, DEFAULT_MAX_DEPTH).unwrap();
    let mut build = UnitBuild;
    coerce_variable_values(&schema, op_ids, &tape.root(), &mut build)
      .unwrap_or_else(|e| panic!("flat int list of {n} items must succeed: {e}"));
  }

  // 9,362 and 10,000 rows of {a:1,b:2,c:3} succeed under MAX_COERCION_WORK.
  let doc_rows = parse_doc("query ($rows: [Row!]) { a }");
  let op_rows = get_operation(&doc_rows, None).unwrap();
  for n in [9_362usize, 10_000] {
    let mut vars = String::with_capacity(n * 20 + 16);
    vars.push_str(r#"{"rows":["#);
    for i in 0..n {
      if i > 0 {
        vars.push(',');
      }
      vars.push_str(r#"{"a":1,"b":2,"c":3}"#);
    }
    vars.push_str("]}");
    let tape = read_json(&vars, DEFAULT_MAX_DEPTH).unwrap();
    let mut build = UnitBuild;
    coerce_variable_values(&schema, op_rows, &tape.root(), &mut build)
      .unwrap_or_else(|e| panic!("bulk input of {n} rows must succeed: {e}"));
  }

  // 3 MiB string succeeds; 4 MiB string exceeds MAX_COERCION_BYTES.
  let doc_str = parse_doc("query ($s: String) { a }");
  let op_str = get_operation(&doc_str, None).unwrap();
  for (mib, expect_ok) in [(3usize, true), (4usize, false)] {
    let mut vars = String::with_capacity(mib * 1024 * 1024 + 16);
    vars.push_str(r#"{"s":""#);
    vars.extend(core::iter::repeat_n('a', mib * 1024 * 1024));
    vars.push_str(r#""}"#);
    let tape = read_json(&vars, DEFAULT_MAX_DEPTH).unwrap();
    let mut build = UnitBuild;
    let res = coerce_variable_values(&schema, op_str, &tape.root(), &mut build);
    if expect_ok {
      assert!(res.is_ok(), "{mib} MiB string must succeed");
    } else {
      let err = res.expect_err("4 MiB string must exceed MAX_COERCION_BYTES");
      assert!(
        err.errors()[0].message().contains("byte budget"),
        "unexpected error: {}",
        err.errors()[0]
      );
    }
  }
}

#[test]
fn id_coerces_any_integer_and_refuses_floats() {
  let schema = build_schema(
    r#"
    input IdBox { id: ID = 3000000000 }
    type Query {
      f(id: ID, ids: [ID], box: IdBox): String
    }
    "#,
  );
  let query_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let f_def = schema.field(query_id, schema.sym(b"f").unwrap()).unwrap();
  let id_arg = schema
    .input(f_def.args(), schema.sym(b"id").unwrap())
    .unwrap();
  let ids_arg = schema
    .input(f_def.args(), schema.sym(b"ids").unwrap())
    .unwrap();
  let box_arg = schema
    .input(f_def.args(), schema.sym(b"box").unwrap())
    .unwrap();

  let accepted: &[(&str, &str)] = &[
    ("0", "0"),
    ("-0", "0"),
    ("42", "42"),
    ("-42", "-42"),
    ("2147483647", "2147483647"),
    ("-2147483648", "-2147483648"),
    ("2147483648", "2147483648"),
    ("-2147483649", "-2147483649"),
    ("3000000000", "3000000000"),
    (
      "999999999999999999999999999999",
      "999999999999999999999999999999",
    ),
    (
      "-999999999999999999999999999999",
      "-999999999999999999999999999999",
    ),
  ];
  // Draft §3.5 classifies JSON numbers with an empty fractional part as integer inputs, so
  // integral decimal/exponent JSON numbers coerce to canonical base-10 `ID` strings, while
  // GraphQL float literals (even `4.0` or `1e2`) remain floats and are refused.
  let json_integral: &[(&str, &str)] = &[
    ("4.0", "4"),
    ("1e2", "100"),
    ("1E2", "100"),
    ("-0.0", "0"),
    ("0e0", "0"),
    ("1e0", "1"),
    ("1.0", "1"),
  ];
  let json_non_integral: &[&str] = &["1.5", "4.5", "1e-1"];
  let refused_float_literals: &[&str] = &["4.0", "1e2", "1E2", "1.5", "-0.0", "0e0", "1e0", "1.0"];

  // JSON variable path.
  let var_doc = parse_doc("query ($id: ID) { f(id: $id) }");
  let var_op = get_operation(&var_doc, None).unwrap();
  for &(spelling, expected) in accepted.iter().chain(json_integral.iter()) {
    let vars_json = std::format!(r#"{{"id":{spelling}}}"#);
    let tape = read_json(&vars_json, DEFAULT_MAX_DEPTH).unwrap();
    let mut build = TestBuild::new();
    let coerced = coerce_variable_values(&schema, var_op, &tape.root(), &mut build)
      .unwrap_or_else(|e| panic!("JSON ID {spelling} must succeed: {e}"));
    assert_eq!(
      coerced.get("id"),
      Some(&TestVal::Str(expected.to_string())),
      "JSON ID {spelling}"
    );
  }
  for &spelling in json_non_integral {
    let vars_json = std::format!(r#"{{"id":{spelling}}}"#);
    let tape = read_json(&vars_json, DEFAULT_MAX_DEPTH).unwrap();
    let mut build = TestBuild::new();
    assert!(
      coerce_variable_values(&schema, var_op, &tape.root(), &mut build).is_err(),
      "non-integral JSON number {spelling} must be refused for ID"
    );
  }

  // GraphQL literal path and variable default path.
  let empty = Coerced::<TestVal>::new();
  let empty_json = read_json("{}", DEFAULT_MAX_DEPTH).unwrap();
  for &(spelling, expected) in accepted {
    let lit_src = std::format!("{{ f(id: {spelling}) }}");
    let lit_doc = parse_doc(&lit_src);
    let lit_op = get_operation(&lit_doc, None).unwrap();
    let Selection::Field(f) = &lit_op.unwrap_shorthand_ref().selections()[0] else {
      unreachable!();
    };
    let mut build = TestBuild::new();
    let val = coerce_literal(
      &schema,
      id_arg.ty(),
      f.arguments().unwrap().arguments()[0].value(),
      &empty,
      &mut build,
    )
    .unwrap_or_else(|e| panic!("literal ID {spelling} must succeed: {e}"));
    assert_eq!(val, TestVal::Str(expected.to_string()));

    let def_src = std::format!("query ($id: ID = {spelling}) {{ f(id: $id) }}");
    let def_doc = parse_doc(&def_src);
    let def_op = get_operation(&def_doc, None).unwrap();
    let def_coerced =
      coerce_variable_values(&schema, def_op, &empty_json.root(), &mut build).unwrap();
    assert_eq!(
      def_coerced.get("id"),
      Some(&TestVal::Str(expected.to_string()))
    );
  }
  for &spelling in refused_float_literals {
    let lit_src = std::format!("{{ f(id: {spelling}) }}");
    let lit_doc = parse_doc(&lit_src);
    let lit_op = get_operation(&lit_doc, None).unwrap();
    let Selection::Field(f) = &lit_op.unwrap_shorthand_ref().selections()[0] else {
      unreachable!();
    };
    let mut build = TestBuild::new();
    assert!(
      coerce_literal(
        &schema,
        id_arg.ty(),
        f.arguments().unwrap().arguments()[0].value(),
        &empty,
        &mut build,
      )
      .is_err(),
      "literal float spelling {spelling} must be refused for ID"
    );
  }

  // Schema default with an integer > i32::MAX expands cleanly in both JSON and literal paths.
  let box_doc = parse_doc("query ($b: IdBox) { f(box: $b) }");
  let box_op = get_operation(&box_doc, None).unwrap();
  let box_tape = read_json(r#"{"b":{}}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut build = TestBuild::new();
  let box_vars = coerce_variable_values(&schema, box_op, &box_tape.root(), &mut build).unwrap();
  assert_eq!(
    box_vars.get("b"),
    Some(&TestVal::Obj(vec![(
      "id".into(),
      TestVal::Str("3000000000".into())
    )]))
  );
  let box_lit_doc = parse_doc("{ f(box: {}) }");
  let box_lit_op = get_operation(&box_lit_doc, None).unwrap();
  let Selection::Field(box_f) = &box_lit_op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let box_lit_val = coerce_literal(
    &schema,
    box_arg.ty(),
    box_f.arguments().unwrap().arguments()[0].value(),
    &empty,
    &mut build,
  )
  .unwrap();
  assert_eq!(
    box_lit_val,
    TestVal::Obj(vec![("id".into(), TestVal::Str("3000000000".into()))])
  );

  // Retained byte accounting for large integer IDs: cloning a large integer ID repeatedly hits the
  // byte budget from both JSON input and variable default paths.
  let digit_len = if cfg!(miri) { 256 } else { 65_536 };
  let clones = if cfg!(miri) { 20 } else { 100 };
  let big_digits = "9".repeat(digit_len);
  let refs = vec!["$id"; clones].join(", ");
  let clone_src = std::format!("query ($id: ID) {{ f(ids: [{refs}]) }}");
  let clone_doc = parse_doc(&clone_src);
  let clone_op = get_operation(&clone_doc, None).unwrap();
  let clone_json = std::format!(r#"{{"id":{big_digits}}}"#);
  let clone_tape = read_json(&clone_json, DEFAULT_MAX_DEPTH).unwrap();
  let clone_vars =
    coerce_variable_values(&schema, clone_op, &clone_tape.root(), &mut build).unwrap();
  let Selection::Field(clone_f) = &clone_op.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let clone_err = coerce_literal_with_budget(
    &schema,
    ids_arg.ty(),
    clone_f.arguments().unwrap().arguments()[0].value(),
    &clone_vars,
    &mut build,
    byte_budget(),
  )
  .expect_err("cloning a large integer ID past the byte budget must fail");
  assert!(clone_err.message().contains("byte budget"), "{clone_err}");

  let def_clone_src = std::format!("query ($id: ID = {big_digits}) {{ f(ids: [{refs}]) }}");
  let def_clone_doc = parse_doc(&def_clone_src);
  let def_clone_op = get_operation(&def_clone_doc, None).unwrap();
  let def_clone_vars =
    coerce_variable_values(&schema, def_clone_op, &empty_json.root(), &mut build).unwrap();
  let Selection::Field(def_clone_f) =
    &def_clone_op.unwrap_named_ref().selection_set().selections()[0]
  else {
    unreachable!();
  };
  let def_clone_err = coerce_literal_with_budget(
    &schema,
    ids_arg.ty(),
    def_clone_f.arguments().unwrap().arguments()[0].value(),
    &def_clone_vars,
    &mut build,
    byte_budget(),
  )
  .expect_err("cloning a large integer ID default past the byte budget must fail");
  assert!(
    def_clone_err.message().contains("byte budget"),
    "{def_clone_err}"
  );

  // Malformed custom `InputKind::Number` spellings are refused for ID.
  #[derive(Clone)]
  enum BadNum<'a> {
    Root(&'a str),
    Num(&'a str),
  }
  impl Input for BadNum<'_> {
    fn kind(&self) -> InputKind {
      match self {
        Self::Root(_) => InputKind::Object,
        Self::Num(_) => InputKind::Number,
      }
    }
    fn as_bool(&self) -> Option<bool> {
      None
    }
    fn as_number(&self) -> Option<&str> {
      match self {
        Self::Num(s) => Some(s),
        Self::Root(_) => None,
      }
    }
    fn as_str(&self) -> Option<&str> {
      None
    }
    fn elements(&self) -> Option<impl Iterator<Item = Self> + '_> {
      None::<core::iter::Empty<Self>>
    }
    fn members(&self) -> Option<impl Iterator<Item = (&str, Self)> + '_> {
      match self {
        Self::Root(s) => Some(core::iter::once(("id", Self::Num(s)))),
        Self::Num(_) => None,
      }
    }
  }
  for bad in ["01", "-01", "+1", "", "-", "1.", ".5", "1e", "4.5", "NaN"] {
    assert!(
      coerce_variable_values(&schema, var_op, &BadNum::Root(bad), &mut build).is_err(),
      "malformed number spelling {bad:?} must be refused for ID"
    );
  }
}

#[test]
fn depth_exhaustion_stops_subsequent_variable_coercion_and_callbacks() {
  // With `input N { n: [[[N]]] }`, each nested `{"n": ...}` spends 4 coercion depth levels
  // (1 for the input object + 3 for implicit list wrapping).
  // 31 nested wrappers around `{}` reaches depth 31 * 4 + 1 = 125 <= 128 (succeeds, invoking
  // `$b`'s custom scalar default callback).
  // 32 nested wrappers around `{}` reaches depth 32 * 4 + 1 = 129 > 128 (stays well inside JSON
  // reader's default depth 128, fails on coercion depth, and must stop before `$b: JSON = 1`).
  let schema = build_schema(
    r#"
    scalar JSON
    input N { n: [[[N]]] }
    type Query { a: String }
    "#,
  );
  let doc = parse_doc("query ($a: N, $b: JSON = 1) { a }");
  let op = get_operation(&doc, None).unwrap();

  let build_nested = |wrappers: usize| {
    let mut s = String::from(r#"{"a":"#);
    for _ in 0..wrappers {
      s.push_str(r#"{"n":"#);
    }
    s.push_str("{}");
    for _ in 0..wrappers {
      s.push('}');
    }
    s.push('}');
    s
  };

  let ok_wrappers = if cfg!(miri) { 1usize } else { 31usize };
  let over_wrappers = ok_wrappers + 1;
  let ok_json = build_nested(ok_wrappers);
  let ok_tape = read_json(&ok_json, DEFAULT_MAX_DEPTH).unwrap();
  let mut ok_build = TestBuild::new();
  coerce_variable_values_with_budget(&schema, op, &ok_tape.root(), &mut ok_build, depth_budget())
    .expect("nesting within depth limit must succeed");
  assert_eq!(ok_build.custom_literal_calls.len(), 1);

  let over_json = build_nested(over_wrappers);
  let over_tape = read_json(&over_json, DEFAULT_MAX_DEPTH).unwrap();
  let mut over_build = TestBuild::new();
  let err = coerce_variable_values_with_budget(
    &schema,
    op,
    &over_tape.root(),
    &mut over_build,
    depth_budget(),
  )
  .expect_err("nesting past depth limit must be refused");
  assert_eq!(err.errors().len(), 1);
  assert!(
    err.errors()[0].message().contains("depth"),
    "unexpected error: {}",
    err.errors()[0]
  );
  assert!(
    over_build.custom_literal_calls.is_empty(),
    "subsequent variable custom_scalar_literal callback must not run after depth exhaustion"
  );

  // Depth exhaustion inside a variable default literal must also stop before later variables.
  let def_depth = TEST_DEPTH_LIMIT;
  let mut def_sdl = String::from("scalar JSON\ntype Query { a: String }\n");
  for i in 0..def_depth {
    def_sdl.push_str(&std::format!("input D{i} {{ next: D{} = {{}} }}\n", i + 1));
  }
  def_sdl.push_str(&std::format!("input D{def_depth} {{ leaf: Int = 1 }}\n"));
  let def_schema = build_schema(&def_sdl);
  let def_doc = parse_doc("query ($a: D0 = {}, $b: JSON = 1) { a }");
  let def_op = get_operation(&def_doc, None).unwrap();
  let empty_tape = read_json("{}", DEFAULT_MAX_DEPTH).unwrap();
  let mut def_build = TestBuild::new();
  let def_err = coerce_variable_values_with_budget(
    &def_schema,
    def_op,
    &empty_tape.root(),
    &mut def_build,
    depth_budget(),
  )
  .expect_err("default chain past depth limit must be refused");
  assert_eq!(def_err.errors().len(), 1);
  assert!(
    def_err.errors()[0].message().contains("depth"),
    "unexpected error: {}",
    def_err.errors()[0]
  );
  assert!(
    def_build.custom_literal_calls.is_empty(),
    "subsequent variable callback must not run after default depth exhaustion"
  );
}

#[test]
fn bounded_vec_growth_accepts_last_representable_element_and_refuses_next() {
  #[derive(Clone, Debug, PartialEq, Eq)]
  struct WideVal {
    tag: u64,
    _pad: [u8; 4088],
  }

  impl WideVal {
    const fn new(tag: u64) -> Self {
      Self {
        tag,
        _pad: [0u8; 4088],
      }
    }
  }

  struct WideBuild {
    custom_literal_calls: usize,
    last_list_cap: usize,
    last_obj_cap: usize,
  }

  impl WideBuild {
    const fn new() -> Self {
      Self {
        custom_literal_calls: 0,
        last_list_cap: 0,
        last_obj_cap: 0,
      }
    }
  }

  impl Build for WideBuild {
    type Value = WideVal;

    fn null(&mut self) -> Self::Value {
      WideVal::new(0)
    }
    fn boolean(&mut self, value: bool) -> Self::Value {
      WideVal::new(u64::from(value))
    }
    fn int(&mut self, value: i32) -> Self::Value {
      WideVal::new(value as u64)
    }
    fn float(&mut self, _value: f64) -> Self::Value {
      WideVal::new(0)
    }
    fn string(&mut self, value: &str) -> Self::Value {
      WideVal::new(value.len() as u64)
    }
    fn enum_value(&mut self, value: &str) -> Self::Value {
      WideVal::new(value.len() as u64)
    }
    fn list(&mut self, items: Vec<Self::Value>) -> Self::Value {
      self.last_list_cap = items.capacity();
      WideVal::new(items.len() as u64)
    }
    fn object(&mut self, fields: Vec<(&str, Self::Value)>) -> Self::Value {
      self.last_obj_cap = fields.capacity();
      WideVal::new(fields.len() as u64)
    }
    fn custom_scalar(&mut self, _ty: &str, _value: &impl Input) -> Result<Self::Value, Refusal> {
      Ok(WideVal::new(1))
    }
    fn custom_scalar_literal(
      &mut self,
      _ty: &str,
      _value: &impl Literal,
    ) -> Result<Self::Value, Refusal> {
      self.custom_literal_calls += 1;
      Ok(WideVal::new(1))
    }
  }

  let schema = build_schema(
    r#"
    scalar Custom
    input Six { f0: Int, f1: Int, f2: Int, f3: Int, f4: Int, f5: Int }
    type Query { ok(xs: [Int], obj: Six, j: Custom): Int }
    "#,
  );
  let (query_id, _) = schema.type_by_name(b"Query").unwrap();
  let ok_def = schema.field(query_id, schema.sym(b"ok").unwrap()).unwrap();
  let xs_ty = schema
    .input(ok_def.args(), schema.sym(b"xs").unwrap())
    .unwrap()
    .ty();
  let obj_ty = schema
    .input(ok_def.args(), schema.sym(b"obj").unwrap())
    .unwrap()
    .ty();
  let empty_wide = Coerced::<WideVal>::new();

  // 1. JSON variable list: cap at 5 `WideVal` elements (non-power-of-two so the 5th element tests
  // capping geometric growth from 8 down to 5 via `try_reserve_exact(1)`).
  let val_size = core::mem::size_of::<WideVal>();
  assert_eq!(val_size, 4096);
  let list_cap = 5 * val_size;
  let var_list_doc = parse_doc("query ($a: [Int], $b: Custom = 1) { ok(xs: $a) }");
  let var_list_op = get_operation(&var_list_doc, None).unwrap();

  let tape_5 = read_json(r#"{"a":[0,1,2,3,4]}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut build_ok = WideBuild::new();
  let coerced_5 = coerce_variable_values_with_budget(
    &schema,
    var_list_op,
    &tape_5.root(),
    &mut build_ok,
    CoercionBudget::with_alloc_limit(list_cap),
  )
  .expect("5th representable element must succeed");
  assert_eq!(coerced_5.get("a"), Some(&WideVal::new(5)));
  assert_eq!(build_ok.last_list_cap, 5);
  assert_eq!(build_ok.custom_literal_calls, 1);

  let tape_6 = read_json(r#"{"a":[0,1,2,3,4,5]}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut build_over = WideBuild::new();
  let err_6 = coerce_variable_values_with_budget(
    &schema,
    var_list_op,
    &tape_6.root(),
    &mut build_over,
    CoercionBudget::with_alloc_limit(list_cap),
  )
  .expect_err("6th element past allocation cap must refuse");
  assert_eq!(err_6.errors().len(), 1);
  assert!(
    err_6.errors()[0].message().contains("allocation limit"),
    "unexpected error: {}",
    err_6.errors()[0]
  );
  assert_eq!(
    build_over.custom_literal_calls, 0,
    "allocation exhaustion must stop subsequent variables"
  );

  // 2. Explicit `[7]` and implicit `7` singleton lists with wide (> 1 KiB) values retain exact
  // capacity 1 (matching `RawVec::MIN_NON_ZERO_CAP`) and refuse below 1 * val_size.
  let tape_explicit_1 = read_json(r#"{"a":[7]}"#, DEFAULT_MAX_DEPTH).unwrap();
  let tape_single = read_json(r#"{"a":7}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut b_single = WideBuild::new();
  assert_eq!(
    coerce_variable_values_with_budget(
      &schema,
      var_list_op,
      &tape_explicit_1.root(),
      &mut b_single,
      CoercionBudget::with_alloc_limit(list_cap),
    )
    .expect("explicit singleton list must succeed")
    .get("a"),
    Some(&WideVal::new(1))
  );
  assert_eq!(
    b_single.last_list_cap, 1,
    "explicit singleton list of >1 KiB values must keep capacity 1"
  );
  assert_eq!(
    coerce_variable_values_with_budget(
      &schema,
      var_list_op,
      &tape_single.root(),
      &mut b_single,
      CoercionBudget::with_alloc_limit(val_size),
    )
    .expect("single-value-to-list at exact 1-element cap must succeed")
    .get("a"),
    Some(&WideVal::new(1))
  );
  assert_eq!(b_single.last_list_cap, 1);
  let err_single = coerce_variable_values_with_budget(
    &schema,
    var_list_op,
    &tape_single.root(),
    &mut b_single,
    CoercionBudget::with_alloc_limit(val_size - 1),
  )
  .expect_err("single-value-to-list below 1-element cap must refuse");
  assert!(
    err_single.errors()[0]
      .message()
      .contains("allocation limit")
  );

  // 3. Literal list, explicit singleton literal list, and literal single-value-to-list coercion.
  let lit_5_doc = parse_doc("{ ok(xs: [0, 1, 2, 3, 4]) }");
  let Selection::Field(f5) = &get_operation(&lit_5_doc, None)
    .unwrap()
    .unwrap_shorthand_ref()
    .selections()[0]
  else {
    unreachable!();
  };
  let lit_6_doc = parse_doc("{ ok(xs: [0, 1, 2, 3, 4, 5]) }");
  let Selection::Field(f6) = &get_operation(&lit_6_doc, None)
    .unwrap()
    .unwrap_shorthand_ref()
    .selections()[0]
  else {
    unreachable!();
  };
  let lit_explicit_1_doc = parse_doc("{ ok(xs: [7]) }");
  let Selection::Field(fe1) = &get_operation(&lit_explicit_1_doc, None)
    .unwrap()
    .unwrap_shorthand_ref()
    .selections()[0]
  else {
    unreachable!();
  };
  let lit_1_doc = parse_doc("{ ok(xs: 7) }");
  let Selection::Field(f1) = &get_operation(&lit_1_doc, None)
    .unwrap()
    .unwrap_shorthand_ref()
    .selections()[0]
  else {
    unreachable!();
  };
  let mut b_lit = WideBuild::new();
  assert_eq!(
    coerce_literal_with_budget(
      &schema,
      xs_ty,
      f5.arguments().unwrap().arguments()[0].value(),
      &empty_wide,
      &mut b_lit,
      CoercionBudget::with_alloc_limit(list_cap),
    )
    .expect("5-element literal list at exact cap must succeed"),
    WideVal::new(5)
  );
  assert_eq!(b_lit.last_list_cap, 5);
  let err_lit_6 = coerce_literal_with_budget(
    &schema,
    xs_ty,
    f6.arguments().unwrap().arguments()[0].value(),
    &empty_wide,
    &mut b_lit,
    CoercionBudget::with_alloc_limit(list_cap),
  )
  .expect_err("6-element literal list past cap must refuse");
  assert!(err_lit_6.message().contains("allocation limit"));
  assert_eq!(
    coerce_literal_with_budget(
      &schema,
      xs_ty,
      fe1.arguments().unwrap().arguments()[0].value(),
      &empty_wide,
      &mut b_lit,
      CoercionBudget::with_alloc_limit(list_cap),
    )
    .expect("explicit singleton literal list must succeed"),
    WideVal::new(1)
  );
  assert_eq!(
    b_lit.last_list_cap, 1,
    "explicit singleton literal list of >1 KiB values must keep capacity 1"
  );
  assert_eq!(
    coerce_literal_with_budget(
      &schema,
      xs_ty,
      f1.arguments().unwrap().arguments()[0].value(),
      &empty_wide,
      &mut b_lit,
      CoercionBudget::with_alloc_limit(val_size),
    )
    .expect("literal single-value-to-list at exact 1-element cap must succeed"),
    WideVal::new(1)
  );
  assert_eq!(b_lit.last_list_cap, 1);
  let err_lit_1 = coerce_literal_with_budget(
    &schema,
    xs_ty,
    f1.arguments().unwrap().arguments()[0].value(),
    &empty_wide,
    &mut b_lit,
    CoercionBudget::with_alloc_limit(val_size - 1),
  )
  .expect_err("literal single-value-to-list below 1-element cap must refuse");
  assert!(err_lit_1.message().contains("allocation limit"));

  // 4. Input object output fields (JSON and literal): single-field wide object keeps capacity 1.
  let field_pair_size = core::mem::size_of::<(&str, WideVal)>();
  let obj_cap = 5 * field_pair_size;
  let var_obj_doc = parse_doc("query ($o: Six) { ok(obj: $o) }");
  let var_obj_op = get_operation(&var_obj_doc, None).unwrap();
  let obj_tape_1 = read_json(r#"{"o":{"f0":0}}"#, DEFAULT_MAX_DEPTH).unwrap();
  assert_eq!(
    coerce_variable_values_with_budget(
      &schema,
      var_obj_op,
      &obj_tape_1.root(),
      &mut b_lit,
      CoercionBudget::with_alloc_limit(obj_cap),
    )
    .expect("1-field JSON input object must succeed")
    .get("o"),
    Some(&WideVal::new(1))
  );
  assert_eq!(b_lit.last_obj_cap, 1);
  let obj_tape_5 = read_json(
    r#"{"o":{"f0":0,"f1":1,"f2":2,"f3":3,"f4":4}}"#,
    DEFAULT_MAX_DEPTH,
  )
  .unwrap();
  let obj_tape_6 = read_json(
    r#"{"o":{"f0":0,"f1":1,"f2":2,"f3":3,"f4":4,"f5":5}}"#,
    DEFAULT_MAX_DEPTH,
  )
  .unwrap();
  assert_eq!(
    coerce_variable_values_with_budget(
      &schema,
      var_obj_op,
      &obj_tape_5.root(),
      &mut b_lit,
      CoercionBudget::with_alloc_limit(obj_cap),
    )
    .expect("5-field JSON input object at exact cap must succeed")
    .get("o"),
    Some(&WideVal::new(5))
  );
  assert_eq!(b_lit.last_obj_cap, 5);
  let err_obj_6 = coerce_variable_values_with_budget(
    &schema,
    var_obj_op,
    &obj_tape_6.root(),
    &mut b_lit,
    CoercionBudget::with_alloc_limit(obj_cap),
  )
  .expect_err("6-field JSON input object past cap must refuse");
  assert!(err_obj_6.errors()[0].message().contains("allocation limit"));

  let lit_obj_1_doc = parse_doc("{ ok(obj: { f0: 0 }) }");
  let Selection::Field(fo1) = &get_operation(&lit_obj_1_doc, None)
    .unwrap()
    .unwrap_shorthand_ref()
    .selections()[0]
  else {
    unreachable!();
  };
  assert_eq!(
    coerce_literal_with_budget(
      &schema,
      obj_ty,
      fo1.arguments().unwrap().arguments()[0].value(),
      &empty_wide,
      &mut b_lit,
      CoercionBudget::with_alloc_limit(obj_cap),
    )
    .expect("1-field literal input object must succeed"),
    WideVal::new(1)
  );
  assert_eq!(b_lit.last_obj_cap, 1);

  let lit_obj_5_doc = parse_doc("{ ok(obj: { f0: 0, f1: 1, f2: 2, f3: 3, f4: 4 }) }");
  let Selection::Field(fo5) = &get_operation(&lit_obj_5_doc, None)
    .unwrap()
    .unwrap_shorthand_ref()
    .selections()[0]
  else {
    unreachable!();
  };
  let lit_obj_6_doc = parse_doc("{ ok(obj: { f0: 0, f1: 1, f2: 2, f3: 3, f4: 4, f5: 5 }) }");
  let Selection::Field(fo6) = &get_operation(&lit_obj_6_doc, None)
    .unwrap()
    .unwrap_shorthand_ref()
    .selections()[0]
  else {
    unreachable!();
  };
  assert_eq!(
    coerce_literal_with_budget(
      &schema,
      obj_ty,
      fo5.arguments().unwrap().arguments()[0].value(),
      &empty_wide,
      &mut b_lit,
      CoercionBudget::with_alloc_limit(obj_cap),
    )
    .expect("5-field literal input object at exact cap must succeed"),
    WideVal::new(5)
  );
  let err_lit_obj_6 = coerce_literal_with_budget(
    &schema,
    obj_ty,
    fo6.arguments().unwrap().arguments()[0].value(),
    &empty_wide,
    &mut b_lit,
    CoercionBudget::with_alloc_limit(obj_cap),
  )
  .expect_err("6-field literal input object past cap must refuse");
  assert!(err_lit_obj_6.message().contains("allocation limit"));

  // 5. Custom scalar input traversal stack (`scan_custom_scalar_input`).
  struct UnitCustomBuild {
    custom_calls: usize,
  }
  impl Build for UnitCustomBuild {
    type Value = ();
    fn null(&mut self) {}
    fn boolean(&mut self, _: bool) {}
    fn int(&mut self, _: i32) {}
    fn float(&mut self, _: f64) {}
    fn string(&mut self, _: &str) {}
    fn enum_value(&mut self, _: &str) {}
    fn list(&mut self, _: Vec<()>) {}
    fn object(&mut self, _: Vec<(&str, ())>) {}
    fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<(), Refusal> {
      self.custom_calls += 1;
      Ok(())
    }
    fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<(), Refusal> {
      Ok(())
    }
  }
  let stack_entry_size = core::mem::size_of::<(crate::json::Value<'_>, usize)>();
  let stack_cap = 5 * stack_entry_size;
  let custom_doc = parse_doc("query ($j: Custom) { ok(j: $j) }");
  let custom_op = get_operation(&custom_doc, None).unwrap();
  let custom_tape_5 = read_json(r#"{"j":[1,2,3,4,5]}"#, DEFAULT_MAX_DEPTH).unwrap();
  let custom_tape_6 = read_json(r#"{"j":[1,2,3,4,5,6]}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut unit_ok = UnitCustomBuild { custom_calls: 0 };
  coerce_variable_values_with_budget(
    &schema,
    custom_op,
    &custom_tape_5.root(),
    &mut unit_ok,
    CoercionBudget::with_alloc_limit(stack_cap),
  )
  .expect("5-element custom scalar input stack at exact cap must succeed");
  assert_eq!(unit_ok.custom_calls, 1);

  let mut unit_over = UnitCustomBuild { custom_calls: 0 };
  let err_stack_6 = coerce_variable_values_with_budget(
    &schema,
    custom_op,
    &custom_tape_6.root(),
    &mut unit_over,
    CoercionBudget::with_alloc_limit(stack_cap),
  )
  .expect_err("6-element custom scalar input stack past cap must refuse");
  assert!(
    err_stack_6.errors()[0]
      .message()
      .contains("allocation limit")
  );
  assert_eq!(
    unit_over.custom_calls, 0,
    "custom_scalar callback must not run after stack allocation refusal"
  );
}

#[test]
fn coerced_entry_int_distinguishes_absent_null_non_int_and_int() {
  let schema = build_schema("type Query { ok(a: Int, b: Int, c: String, d: Int): Int }");
  let doc =
    parse_doc("query ($a: Int, $b: Int, $c: String, $d: Int) { ok(a: $a, b: $b, c: $c, d: $d) }");
  let op = get_operation(&doc, None).unwrap();
  let tape = read_json(r#"{"a": 7, "b": null, "c": "hello"}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut build = TestBuild::new();
  let coerced = coerce_variable_values(&schema, op, &tape.root(), &mut build).unwrap();

  assert_eq!(coerced.entry_int("a"), Some(Some(7)));
  assert_eq!(coerced.entry_int("b"), Some(None));
  assert_eq!(coerced.entry_int("c"), Some(None));
  assert_eq!(coerced.entry_int("d"), None);
  assert_eq!(coerced.entry_int("missing"), None);
}

#[test]
fn json_integral_numbers_coerce_as_id_variables_while_float_literals_fail() {
  let schema = build_schema("type Query { item(id: ID!): String }");
  let doc = parse_doc("query Q($id: ID!) { item(id: $id) }");
  let op = get_operation(&doc, None).unwrap();

  for (json, expected) in [
    (r#"{"id": 4.0}"#, "4"),
    (r#"{"id": 4e0}"#, "4"),
    (r#"{"id": 1.5e1}"#, "15"),
    (r#"{"id": 1.5e3}"#, "1500"),
    (r#"{"id": -0.0}"#, "0"),
    (r#"{"id": -0e5}"#, "0"),
    (r#"{"id": -1.5e2}"#, "-150"),
    (r#"{"id": 0.005e3}"#, "5"),
    (r#"{"id": 100e-2}"#, "1"),
    (r#"{"id": 1000.00e-2}"#, "10"),
    (r#"{"id": 1050.00e-1}"#, "105"),
    (r#"{"id": 1.005e3}"#, "1005"),
    (r#"{"id": 1e20}"#, "100000000000000000000"),
    (r#"{"id": 9007199254740993.0}"#, "9007199254740993"),
  ] {
    let tape = read_json(json, DEFAULT_MAX_DEPTH).unwrap();
    let mut build = TestBuild::new();
    let coerced = coerce_variable_values(&schema, op, &tape.root(), &mut build)
      .unwrap_or_else(|e| panic!("expected {json} to coerce as ID, got: {e:?}"));
    assert_eq!(
      coerced.get("id"),
      Some(&TestVal::Str(expected.to_string())),
      "for JSON input {json}"
    );
  }

  for non_integral in [
    r#"{"id": 4.5}"#,
    r#"{"id": 1e-1}"#,
    r#"{"id": 1e-400}"#,
    r#"{"id": 105e-2}"#,
    r#"{"id": 2147483647.0000000000000001}"#,
  ] {
    let tape = read_json(non_integral, DEFAULT_MAX_DEPTH).unwrap();
    let mut build = TestBuild::new();
    let err = coerce_variable_values(&schema, op, &tape.root(), &mut build)
      .expect_err(&std::format!("expected {non_integral} to fail ID coercion"));
    assert!(
      err.errors()[0].message().contains("ID cannot represent"),
      "unexpected error for {non_integral}: {}",
      err.errors()[0].message()
    );
  }

  // Huge integral exponent must hit the coercion byte budget rather than allocating gigabytes.
  let huge_tape = read_json(r#"{"id": 1e999999999}"#, DEFAULT_MAX_DEPTH).unwrap();
  let mut build = TestBuild::new();
  let huge_err = coerce_variable_values(&schema, op, &huge_tape.root(), &mut build)
    .expect_err("huge integral exponent must be refused by byte budget");
  assert!(
    huge_err.errors()[0].message().contains("byte budget"),
    "expected byte budget refusal, got: {}",
    huge_err.errors()[0].message()
  );

  // GraphQL float literal `4.0` remains a float and must still be refused for `ID!`.
  let lit_doc = parse_doc("{ item(id: 4.0) }");
  let lit_op = get_operation(&lit_doc, None).unwrap();
  let Selection::Field(field) = &lit_op.unwrap_shorthand_ref().selections()[0] else {
    unreachable!();
  };
  let lit = field.arguments().unwrap().arguments()[0].value();
  let q_id = schema
    .root(morandi_compiler::schema::RootOperation::Query)
    .unwrap();
  let item_field = schema
    .fields_of(q_id)
    .iter()
    .find(|f| schema.name_bytes(f.name()) == b"item")
    .unwrap();
  let id_arg = &schema.inputs(item_field.args())[0];
  let empty = Coerced::<TestVal>::new();
  let mut build = TestBuild::new();
  let lit_err = coerce_literal(&schema, id_arg.ty(), lit, &empty, &mut build)
    .expect_err("GraphQL float literal 4.0 must remain refused for ID");
  assert!(
    lit_err.message().contains("ID cannot represent"),
    "unexpected literal error: {lit_err}"
  );
}
